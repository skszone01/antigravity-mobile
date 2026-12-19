use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{broadcast, oneshot};

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendPromptRequest {
    pub conversation_id: Option<String>,
    pub prompt: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>, // "" | "plan" | "accept-edits"
    pub workdir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunEvent {
    pub run_id: String,
    pub event: String,
    pub conversation_id: Option<String>,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunStatus {
    pub run_id: String,
    pub conversation_id: Option<String>,
    pub status: String, // "running" | "done" | "error" | "stopped"
}

struct ActiveRun {
    conversation_id: Option<String>,
    status: String,
    tx: broadcast::Sender<RunEvent>,
    cancel_tx: Option<oneshot::Sender<()>>,
    history: Vec<RunEvent>,
}

pub struct AgyRunner {
    agy_path: PathBuf,
    default_workdir: PathBuf,
    models_cache: Mutex<Vec<ModelInfo>>,
    runs: Arc<Mutex<HashMap<String, ActiveRun>>>,
}

impl AgyRunner {
    pub fn new(agy_path: PathBuf, default_workdir: PathBuf) -> Self {
        Self {
            agy_path,
            default_workdir,
            models_cache: Mutex::new(Vec::new()),
            runs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn is_available(&self) -> bool {
        self.agy_path.is_file()
    }

    pub async fn list_models(&self) -> Vec<ModelInfo> {
        {
            let guard = self.models_cache.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.is_empty() {
                return guard.clone();
            }
        }
        if !self.is_available() {
            return vec![];
        }
        let output = Command::new(&self.agy_path)
            .arg("models")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await;

        let mut models = Vec::new();
        if let Ok(out) = output {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with("Fetching") {
                    continue;
                }
                let mut parts = line.splitn(2, '\t');
                let id = parts.next().unwrap_or("").trim();
                let label = parts.next().unwrap_or(id).trim();
                if !id.is_empty() && !id.contains(' ') {
                    models.push(ModelInfo {
                        id: id.to_string(),
                        label: label.to_string(),
                    });
                }
            }
        }
        if !models.is_empty() {
            let mut guard = self.models_cache.lock().unwrap_or_else(|e| e.into_inner());
            *guard = models.clone();
        }
        models
    }

    pub fn start_run(&self, req: SendPromptRequest) -> Result<String, String> {
        if !self.is_available() {
            return Err(format!("agy binary not found at {}", self.agy_path.display()));
        }
        let prompt = req.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty".to_string());
        }

        // Prevent launching duplicate concurrent runs on the same conversation ID
        if let Some(ref cid) = req.conversation_id {
            let guard = self.runs.lock().unwrap_or_else(|e| e.into_inner());
            for r in guard.values() {
                if r.status == "running" && r.conversation_id.as_deref() == Some(cid.as_str()) {
                    return Err("กำลังทำงานอยู่บนแชทนี้แล้ว กรุณารอหรือกดหยุดก่อน".to_string());
                }
            }
        }

        let mut rand_bytes = [0u8; 8];
        getrandom::fill(&mut rand_bytes).map_err(|e| format!("rng error: {e}"))?;
        let run_id = hex::encode(rand_bytes);
        let (tx, _) = broadcast::channel::<RunEvent>(128);
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

        {
            let mut guard = self.runs.lock().unwrap_or_else(|e| e.into_inner());
            // Keep memory bounded
            if guard.len() > 20 {
                let done_keys: Vec<String> = guard
                    .iter()
                    .filter(|(_, v)| v.status != "running")
                    .map(|(k, _)| k.clone())
                    .collect();
                for k in done_keys {
                    guard.remove(&k);
                }
            }
            guard.insert(
                run_id.clone(),
                ActiveRun {
                    conversation_id: req.conversation_id.clone(),
                    status: "running".to_string(),
                    tx: tx.clone(),
                    cancel_tx: Some(cancel_tx),
                    history: Vec::new(),
                },
            );
        }

        let agy_path = self.agy_path.clone();
        let workdir = req
            .workdir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| self.default_workdir.clone());
        let runs_arc = self.runs.clone();
        let run_id_clone = run_id.clone();

        tokio::spawn(async move {
            let mut cmd = Command::new(&agy_path);
            cmd.current_dir(&workdir);
            // Official headless bidirectional NDJSON mode: avoids Win32 32KB argv limit & shell quoting!
            cmd.args(["--input-format", "stream-json", "--output-format", "stream-json"]);
            cmd.args(["--add-dir", &workdir.to_string_lossy()]);

            if let Some(ref cid) = req.conversation_id {
                if !cid.trim().is_empty() {
                    cmd.args(["--conversation", cid.trim()]);
                }
            }
            if let Some(ref m) = req.model {
                if !m.trim().is_empty() {
                    cmd.args(["--model", m.trim()]);
                }
            }
            if let Some(ref eff) = req.effort {
                if matches!(eff.as_str(), "low" | "medium" | "high" | "xhigh" | "max") {
                    cmd.args(["--effort", eff]);
                }
            }
            if let Some(ref mode) = req.mode {
                if matches!(mode.as_str(), "plan" | "accept-edits") {
                    cmd.args(["--mode", mode]);
                }
            }

            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    push_event(
                        &runs_arc,
                        &run_id_clone,
                        "error",
                        req.conversation_id.clone(),
                        json!({ "message": format!("Failed launching agy: {e}") }),
                        Some("error"),
                    );
                    return;
                }
            };

            // Send the user prompt as NDJSON over stdin and close stdin so agy runs one clean turn
            if let Some(mut stdin) = child.stdin.take() {
                let payload = json!({
                    "event": "user",
                    "message": { "content": prompt }
                });
                let line = format!("{payload}\n");
                let _ = stdin.write_all(line.as_bytes()).await;
                let _ = stdin.flush().await;
                drop(stdin);
            }

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let mut out_lines = stdout.map(|s| BufReader::new(s).lines());
            let mut err_lines = stderr.map(|s| BufReader::new(s).lines());
            let mut last_conv_id = req.conversation_id.clone();
            let mut saw_result = false;
            let mut stderr_tail = String::new();

            loop {
                tokio::select! {
                    _ = &mut cancel_rx => {
                        let _ = child.kill().await;
                        push_event(
                            &runs_arc,
                            &run_id_clone,
                            "stopped",
                            last_conv_id.clone(),
                            json!({ "message": "Stopped by user" }),
                            Some("stopped"),
                        );
                        return;
                    }
                    line_res = async {
                        match out_lines.as_mut() {
                            Some(r) => r.next_line().await,
                            None => Ok(None),
                        }
                    } => {
                        match line_res {
                            Ok(Some(line)) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() { continue; }
                                match serde_json::from_str::<Value>(trimmed) {
                                    Ok(val) => {
                                        let ev_name = val.get("event").and_then(|v| v.as_str()).unwrap_or("raw").to_string();
                                        if let Some(cid) = val.get("conversation_id").and_then(|v| v.as_str()) {
                                            last_conv_id = Some(cid.to_string());
                                        }
                                        if let Some(cid) = val.get("step_update").and_then(|s| s.get("conversation_id")).and_then(|v| v.as_str()) {
                                            last_conv_id = Some(cid.to_string());
                                        }
                                        if let Some(cid) = val.get("result").and_then(|s| s.get("conversation_id")).and_then(|v| v.as_str()) {
                                            last_conv_id = Some(cid.to_string());
                                        }
                                        if ev_name == "result" {
                                            saw_result = true;
                                        }
                                        push_event(
                                            &runs_arc,
                                            &run_id_clone,
                                            &ev_name,
                                            last_conv_id.clone(),
                                            val,
                                            None,
                                        );
                                    }
                                    Err(_) => {
                                        push_event(
                                            &runs_arc,
                                            &run_id_clone,
                                            "log",
                                            last_conv_id.clone(),
                                            json!({ "line": trimmed }),
                                            None,
                                        );
                                    }
                                }
                            }
                            Ok(None) => break,
                            Err(_) => break,
                        }
                    }
                    err_res = async {
                        match err_lines.as_mut() {
                            Some(r) => r.next_line().await,
                            None => std::future::pending().await,
                        }
                    } => {
                        if let Ok(Some(line)) = err_res {
                            if !stderr_tail.is_empty() { stderr_tail.push('\n'); }
                            stderr_tail.push_str(&line);
                            if stderr_tail.len() > 1500 {
                                let start = stderr_tail.len() - 1500;
                                stderr_tail = stderr_tail[start..].to_string();
                            }
                            push_event(
                                &runs_arc,
                                &run_id_clone,
                                "stderr",
                                last_conv_id.clone(),
                                json!({ "line": line }),
                                None,
                            );
                        }
                    }
                }
            }

            let exit = child.wait().await;
            let ok = exit.map(|s| s.success()).unwrap_or(false);
            if !ok && !saw_result {
                push_event(
                    &runs_arc,
                    &run_id_clone,
                    "error",
                    last_conv_id,
                    json!({ "message": if stderr_tail.is_empty() { "agy exited with error".to_string() } else { stderr_tail } }),
                    Some("error"),
                );
            } else {
                push_event(
                    &runs_arc,
                    &run_id_clone,
                    "done",
                    last_conv_id,
                    json!({ "ok": ok }),
                    Some("done"),
                );
            }
        });

        Ok(run_id)
    }

    pub fn stop_run(&self, run_id: &str) -> bool {
        let mut guard = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(run) = guard.get_mut(run_id) {
            if let Some(tx) = run.cancel_tx.take() {
                let _ = tx.send(());
                return true;
            }
        }
        false
    }

    pub fn subscribe(&self, run_id: &str) -> Option<(Vec<RunEvent>, broadcast::Receiver<RunEvent>, String)> {
        let guard = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        let run = guard.get(run_id)?;
        Some((run.history.clone(), run.tx.subscribe(), run.status.clone()))
    }

    pub fn active_runs(&self) -> Vec<RunStatus> {
        let guard = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .filter(|(_, v)| v.status == "running")
            .map(|(k, v)| RunStatus {
                run_id: k.clone(),
                conversation_id: v.conversation_id.clone(),
                status: v.status.clone(),
            })
            .collect()
    }
}

fn push_event(
    runs: &Arc<Mutex<HashMap<String, ActiveRun>>>,
    run_id: &str,
    event: &str,
    conversation_id: Option<String>,
    data: Value,
    new_status: Option<&str>,
) {
    let ev = RunEvent {
        run_id: run_id.to_string(),
        event: event.to_string(),
        conversation_id: conversation_id.clone(),
        data,
    };
    let mut guard = runs.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(run) = guard.get_mut(run_id) {
        if conversation_id.is_some() {
            run.conversation_id = conversation_id;
        }
        if let Some(st) = new_status {
            run.status = st.to_string();
        }
        if run.history.len() < 300 {
            run.history.push(ev.clone());
        }
        let _ = run.tx.send(ev);
    }
}
