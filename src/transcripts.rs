use crate::media::{self, ImageMeta};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub updated_ms: u64,
    pub updated_iso: String,
    pub transcript_size: u64,
    pub image_count: usize,
    pub artifact_count: usize,
    pub has_transcript: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversationListResponse {
    pub conversations: Vec<ConversationSummary>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolCallSummary {
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub seq: i64,
    pub step_index: i64,
    pub role: String, // "user" | "assistant" | "system" | "tool_media"
    pub created_at: String,
    pub model: Option<String>,
    pub status: Option<String>,
    pub text: String,
    pub thinking: Option<String>,
    pub tool_calls: Vec<ToolCallSummary>,
    pub images: Vec<ImageMeta>,
    pub missing_images: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessagesPage {
    pub conversation_id: String,
    pub title: String,
    pub messages: Vec<ChatMessage>,
    pub total_count: usize,
    pub remaining_count: usize,
    pub oldest_step_index: Option<i64>,
    pub latest_step_index: Option<i64>,
    pub has_more: bool,
    pub version: String,
    pub artifact_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArtifactEntry {
    pub rel_path: String,
    pub name: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub is_image: bool,
    pub is_markdown: bool,
    pub view_url: String,
    pub thumb_url: Option<String>,
    pub orig_url: Option<String>,
}

#[derive(Clone)]
struct CachedSummary {
    transcript_size: u64,
    transcript_mtime_ms: u64,
    dir_mtime_ms: u64,
    summary: ConversationSummary,
}

pub struct TranscriptStore {
    brain_dir: PathBuf,
    allowed_roots: Vec<PathBuf>,
    max_index: usize,
    cache: Mutex<HashMap<String, CachedSummary>>,
}

static RE_MD_IMG: OnceLock<Regex> = OnceLock::new();
static RE_HTML_IMG: OnceLock<Regex> = OnceLock::new();
static RE_FILE_URI_IMG: OnceLock<Regex> = OnceLock::new();
static RE_WIN_PATH_IMG: OnceLock<Regex> = OnceLock::new();
static RE_USER_REQ: OnceLock<Regex> = OnceLock::new();
static RE_ADD_META: OnceLock<Regex> = OnceLock::new();
static RE_SETTINGS_CHG: OnceLock<Regex> = OnceLock::new();

fn re_md_img() -> &'static Regex {
    RE_MD_IMG.get_or_init(|| Regex::new(r"!\[([^\]]*)\]\(([^)\n]+)\)").unwrap())
}
fn re_html_img() -> &'static Regex {
    RE_HTML_IMG.get_or_init(|| {
        Regex::new(r#"(?i)<img\s+[^>]*src=["']([^"']+)["'][^>]*>"#).unwrap()
    })
}
fn re_file_uri_img() -> &'static Regex {
    RE_FILE_URI_IMG.get_or_init(|| {
        Regex::new(r#"(?i)file:///[^\s"'`<>()\[\]]+\.(?:png|jpe?g|webp|gif|bmp|tiff?|svg)"#)
            .unwrap()
    })
}
fn re_win_path_img() -> &'static Regex {
    RE_WIN_PATH_IMG.get_or_init(|| {
        Regex::new(r#"(?i)[a-zA-Z]:[/\\][^\s"'`<>()\[\]]+\.(?:png|jpe?g|webp|gif|bmp|tiff?|svg)"#)
            .unwrap()
    })
}
fn re_user_req() -> &'static Regex {
    RE_USER_REQ.get_or_init(|| Regex::new(r"(?s)<USER_REQUEST>\s*(.*?)\s*</USER_REQUEST>").unwrap())
}
fn re_add_meta() -> &'static Regex {
    RE_ADD_META.get_or_init(|| {
        Regex::new(r"(?s)<ADDITIONAL_METADATA>.*?</ADDITIONAL_METADATA>").unwrap()
    })
}
fn re_settings_chg() -> &'static Regex {
    RE_SETTINGS_CHG.get_or_init(|| {
        Regex::new(r"(?s)<USER_SETTINGS_CHANGE>.*?</USER_SETTINGS_CHANGE>").unwrap()
    })
}

pub fn is_valid_conv_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn modified_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn transcript_path(conv_dir: &Path) -> PathBuf {
    conv_dir
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

fn transcript_full_path(conv_dir: &Path) -> PathBuf {
    conv_dir
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl")
}

fn clean_user_content(raw: &str) -> String {
    let mut s = raw.to_string();
    if let Some(caps) = re_user_req().captures(&s) {
        s = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
    } else {
        s = re_add_meta().replace_all(&s, "").into_owned();
        s = re_settings_chg().replace_all(&s, "").into_owned();
    }
    s.trim().to_string()
}

fn summarize_title(text: &str, fallback: &str) -> String {
    let first_line = text
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or(fallback);
    let chars: Vec<char> = first_line.chars().collect();
    if chars.len() > 80 {
        format!("{}…", chars[..80].iter().collect::<String>())
    } else {
        first_line.to_string()
    }
}

fn summarize_preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() > 120 {
        format!("{}…", chars[..120].iter().collect::<String>())
    } else {
        flat
    }
}

impl TranscriptStore {
    pub fn new(brain_dir: PathBuf, allowed_roots: Vec<PathBuf>, max_index: usize) -> Self {
        Self {
            brain_dir,
            allowed_roots,
            max_index,
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn conv_dir(&self, id: &str) -> Option<PathBuf> {
        if !is_valid_conv_id(id) {
            return None;
        }
        let dir = self.brain_dir.join(id);
        if dir.is_dir() { Some(dir) } else { None }
    }

    pub fn transcript_version(&self, id: &str) -> Option<String> {
        let dir = self.conv_dir(id)?;
        let tf = transcript_path(&dir);
        let meta = fs::metadata(&tf).ok()?;
        Some(format!("{}:{}", meta.len(), modified_ms(&meta)))
    }

    pub fn list_conversations(
        &self,
        query: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> ConversationListResponse {
        let Ok(rd) = fs::read_dir(&self.brain_dir) else {
            return ConversationListResponse {
                conversations: vec![],
                total: 0,
                offset,
                limit,
                has_more: false,
            };
        };

        let mut dirs: Vec<(String, PathBuf, u64, u64, u64)> = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_valid_conv_id(&name) {
                continue;
            }
            let path = entry.path();
            let Ok(dir_meta) = entry.metadata() else {
                continue;
            };
            if !dir_meta.is_dir() {
                continue;
            }
            let dir_mtime = modified_ms(&dir_meta);
            let tf = transcript_path(&path);
            let (tf_size, tf_mtime) = fs::metadata(&tf)
                .map(|m| (m.len(), modified_ms(&m)))
                .unwrap_or((0, 0));
            if tf_size == 0 && dir_mtime == 0 {
                continue;
            }
            dirs.push((name, path, tf_size, tf_mtime, dir_mtime));
        }

        // Sort newest first by transcript mtime (fallback dir mtime) before inspecting top N
        dirs.sort_by(|a, b| b.3.max(b.4).cmp(&a.3.max(a.4)));
        if dirs.len() > self.max_index {
            dirs.truncate(self.max_index);
        }

        let mut summaries = Vec::with_capacity(dirs.len());
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        for (id, path, tf_size, tf_mtime, dir_mtime) in dirs {
            let summary = if let Some(cached) = cache.get(&id) {
                if cached.transcript_size == tf_size
                    && cached.transcript_mtime_ms == tf_mtime
                    && cached.dir_mtime_ms == dir_mtime
                {
                    cached.summary.clone()
                } else {
                    let s = Self::build_summary(&id, &path, tf_size, tf_mtime, dir_mtime);
                    cache.insert(
                        id,
                        CachedSummary {
                            transcript_size: tf_size,
                            transcript_mtime_ms: tf_mtime,
                            dir_mtime_ms: dir_mtime,
                            summary: s.clone(),
                        },
                    );
                    s
                }
            } else {
                let s = Self::build_summary(&id, &path, tf_size, tf_mtime, dir_mtime);
                cache.insert(
                    id,
                    CachedSummary {
                        transcript_size: tf_size,
                        transcript_mtime_ms: tf_mtime,
                        dir_mtime_ms: dir_mtime,
                        summary: s.clone(),
                    },
                );
                s
            };
            if summary.has_transcript || summary.artifact_count > 0 {
                summaries.push(summary);
            }
        }
        drop(cache);

        let q = query
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        if let Some(needle) = q {
            summaries.retain(|s| {
                s.title.to_lowercase().contains(&needle)
                    || s.preview.to_lowercase().contains(&needle)
                    || s.id.to_lowercase().contains(&needle)
            });
        }

        summaries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
        let total = summaries.len();
        let safe_limit = limit.clamp(1, 100);
        let safe_offset = offset.min(total);
        let end = (safe_offset + safe_limit).min(total);
        let page = summaries[safe_offset..end].to_vec();

        ConversationListResponse {
            conversations: page,
            total,
            offset: safe_offset,
            limit: safe_limit,
            has_more: end < total,
        }
    }

    fn build_summary(
        id: &str,
        dir: &Path,
        tf_size: u64,
        tf_mtime: u64,
        dir_mtime: u64,
    ) -> ConversationSummary {
        let mut title = format!("แชท {}", &id[..id.len().min(8)]);
        let mut preview = String::new();
        let mut updated_iso = String::new();
        let mut has_transcript = false;

        let tf = transcript_path(dir);
        if tf_size > 0 {
            if let Ok(file) = File::open(&tf) {
                has_transcript = true;
                let reader = BufReader::new(file);
                let mut got_title = false;
                for (idx, line_res) in reader.lines().enumerate() {
                    if idx > 80 && got_title {
                        break;
                    }
                    let Ok(line) = line_res else { break };
                    let Ok(val) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    if let Some(ts) = val.get("created_at").and_then(|v| v.as_str()) {
                        if !ts.is_empty() {
                            updated_iso = ts.to_string();
                        }
                    }
                    if !got_title && val.get("type").and_then(|v| v.as_str()) == Some("USER_INPUT") {
                        let content = val.get("content").and_then(|v| v.as_str()).unwrap_or("");
                        let cleaned = clean_user_content(content);
                        if !cleaned.is_empty() {
                            title = summarize_title(&cleaned, &title);
                            preview = summarize_preview(&cleaned);
                            got_title = true;
                        }
                    }
                }
            }
        }

        let (artifact_count, image_count) = count_dir_items(dir, 0);
        ConversationSummary {
            id: id.to_string(),
            title,
            preview,
            updated_ms: tf_mtime.max(dir_mtime),
            updated_iso,
            transcript_size: tf_size,
            image_count,
            artifact_count,
            has_transcript,
        }
    }

    pub fn get_messages(
        &self,
        id: &str,
        before_step: Option<i64>,
        after_step: Option<i64>,
        limit: usize,
    ) -> Result<MessagesPage, String> {
        let dir = self
            .conv_dir(id)
            .ok_or_else(|| "Conversation not found".to_string())?;
        let tf = transcript_path(&dir);
        let version = fs::metadata(&tf)
            .map(|m| format!("{}:{}", m.len(), modified_ms(&m)))
            .unwrap_or_else(|_| "0:0".to_string());

        let (artifact_count, _) = count_dir_items(&dir, 0);
        if !tf.is_file() {
            return Ok(MessagesPage {
                conversation_id: id.to_string(),
                title: format!("แชท {}", &id[..id.len().min(8)]),
                messages: vec![],
                total_count: 0,
                remaining_count: 0,
                oldest_step_index: None,
                latest_step_index: None,
                has_more: false,
                version,
                artifact_count,
            });
        }

        let file = File::open(&tf).map_err(|e| format!("Failed opening transcript: {e}"))?;
        let reader = BufReader::new(file);

        // First pass: parse compact transcript lines and record which ones need full-line hydration
        struct RawEntry {
            line_no: usize,
            seq: i64,
            step_index: i64,
            obj: Value,
        }
        let mut entries: Vec<RawEntry> = Vec::new();
        let mut title = format!("แชท {}", &id[..id.len().min(8)]);
        let mut got_title = false;

        for (line_no, line_res) in reader.lines().enumerate() {
            let Ok(line) = line_res else { continue };
            if line.trim().is_empty() {
                continue;
            }
            let Ok(obj) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let typ = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let step_index = obj
                .get("step_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(line_no as i64);

            if !got_title && typ == "USER_INPUT" {
                let raw = obj.get("content").and_then(|v| v.as_str()).unwrap_or("");
                let cleaned = clean_user_content(raw);
                if !cleaned.is_empty() {
                    title = summarize_title(&cleaned, &title);
                    got_title = true;
                }
            }

            // Decide if this step belongs in the visible chat timeline
            let include = match typ {
                "USER_INPUT" => true,
                "PLANNER_RESPONSE" => {
                    let has_text = obj
                        .get("content")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false);
                    let has_tools = obj
                        .get("tool_calls")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false);
                    let has_thinking = obj
                        .get("thinking")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false);
                    has_text || has_tools || has_thinking
                }
                "GENERIC" => {
                    // Preserve tool output entries that carry media images!
                    obj.get("media")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false)
                }
                "SYSTEM_MESSAGE" => obj
                    .get("content")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false),
                _ => false,
            };

            if include {
                entries.push(RawEntry {
                    line_no,
                    seq: line_no as i64,
                    step_index,
                    obj,
                });
            }
        }

        let total_count = entries.len();
        let safe_limit = limit.clamp(1, 100);

        let (slice_start, slice_end, has_more, remaining_count) = if let Some(after) = after_step {
            let start = entries
                .iter()
                .position(|e| e.seq > after)
                .unwrap_or(entries.len());
            let end = entries.len();
            (start, end, start > 0, start)
        } else if let Some(before) = before_step {
            let end = entries
                .iter()
                .rposition(|e| e.seq < before)
                .map(|i| i + 1)
                .unwrap_or(0);
            let start = end.saturating_sub(safe_limit);
            (start, end, start > 0, start)
        } else {
            let end = entries.len();
            let start = end.saturating_sub(safe_limit);
            (start, end, start > 0, start)
        };

        let selected = &entries[slice_start..slice_end];

        // Check if any selected entry has truncated_fields needing transcript_full.jsonl hydration
        let mut need_lines: HashSet<usize> = HashSet::new();
        for e in selected {
            if let Some(tf_arr) = e.obj.get("truncated_fields").and_then(|v| v.as_array()) {
                if !tf_arr.is_empty() {
                    need_lines.insert(e.line_no);
                }
            }
        }

        let mut hydrated: HashMap<usize, Value> = HashMap::new();
        if !need_lines.is_empty() {
            let full_tf = transcript_full_path(&dir);
            if full_tf.is_file() {
                if let Ok(fh) = File::open(&full_tf) {
                    let r = BufReader::new(fh);
                    let max_line = *need_lines.iter().max().unwrap_or(&0);
                    for (ln, line_res) in r.lines().enumerate() {
                        if ln > max_line {
                            break;
                        }
                        if need_lines.contains(&ln) {
                            if let Ok(line) = line_res {
                                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                                    hydrated.insert(ln, v);
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut messages = Vec::with_capacity(selected.len());
        for e in selected {
            let obj = hydrated.get(&e.line_no).unwrap_or(&e.obj);
            messages.push(self.build_chat_message(e.seq, e.step_index, obj, &dir));
        }

        // Use strictly unique monotonic line index `seq` as pagination cursor (never collides!)
        let oldest_step_index = messages.first().map(|m| m.seq);
        let latest_step_index = messages.last().map(|m| m.seq);

        Ok(MessagesPage {
            conversation_id: id.to_string(),
            title,
            messages,
            total_count,
            remaining_count,
            oldest_step_index,
            latest_step_index,
            has_more,
            version,
            artifact_count,
        })
    }

    fn build_chat_message(&self, seq: i64, step_index: i64, obj: &Value, conv_dir: &Path) -> ChatMessage {
        let typ = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let created_at = obj
            .get("created_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model = obj
            .get("model")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let status = obj
            .get("status")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let role = match typ {
            "USER_INPUT" => "user",
            "PLANNER_RESPONSE" => "assistant",
            "GENERIC" => "tool_media",
            _ => "system",
        }
        .to_string();

        let raw_content = obj.get("content").and_then(|v| v.as_str()).unwrap_or("");
        let text = if typ == "USER_INPUT" {
            clean_user_content(raw_content)
        } else if typ == "GENERIC" {
            // Keep brief label only for tool media steps
            String::new()
        } else {
            raw_content.trim().to_string()
        };

        let thinking = obj
            .get("thinking")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut tool_calls = Vec::new();
        if let Some(arr) = obj.get("tool_calls").and_then(|v| v.as_array()) {
            for tc in arr {
                let name = tc
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tool")
                    .to_string();
                let summary = summarize_tool_args(tc.get("args"));
                tool_calls.push(ToolCallSummary { name, summary });
            }
        }

        let mut images = Vec::new();
        let mut missing_images = Vec::new();
        let mut seen_refs = HashSet::new();

        // 1. Explicit `media` array (handles file:///C:/Users/SITT%20CHANEL/... & raw paths!)
        if let Some(media_arr) = obj.get("media").and_then(|v| v.as_array()) {
            for item in media_arr {
                let raw_uri = item
                    .get("uri")
                    .or_else(|| item.get("file_path"))
                    .or_else(|| item.get("path"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if raw_uri.is_empty() {
                    continue;
                }
                if let Some(im) =
                    media::build_image_meta(raw_uri, "", Some(conv_dir), &self.allowed_roots)
                {
                    if seen_refs.insert(im.r#ref.clone()) {
                        images.push(im);
                    }
                } else {
                    missing_images.push(raw_uri.to_string());
                }
            }
        }

        // 2. Markdown images `![alt](url)`
        for caps in re_md_img().captures_iter(&text) {
            let alt = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let url = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            if let Some(im) =
                media::build_image_meta(url, alt, Some(conv_dir), &self.allowed_roots)
            {
                if seen_refs.insert(im.r#ref.clone()) {
                    images.push(im);
                }
            }
        }

        // 3. HTML `<img src="...">`
        for caps in re_html_img().captures_iter(&text) {
            let url = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            if let Some(im) =
                media::build_image_meta(url, "", Some(conv_dir), &self.allowed_roots)
            {
                if seen_refs.insert(im.r#ref.clone()) {
                    images.push(im);
                }
            }
        }

        // 4. Raw `file:///.../*.png|jpg|webp|gif` links inside text (only add if file exists!)
        for m in re_file_uri_img().find_iter(&text) {
            let url = m.as_str();
            if let Some(im) =
                media::build_image_meta(url, "", Some(conv_dir), &self.allowed_roots)
            {
                if seen_refs.insert(im.r#ref.clone()) {
                    images.push(im);
                }
            }
        }

        // 5. Raw Windows absolute paths inside text (only add if file exists in allowed roots!)
        for m in re_win_path_img().find_iter(&text) {
            let raw = m.as_str();
            if let Some(im) =
                media::build_image_meta(raw, "", Some(conv_dir), &self.allowed_roots)
            {
                if seen_refs.insert(im.r#ref.clone()) {
                    images.push(im);
                }
            }
        }

        ChatMessage {
            seq,
            step_index,
            role,
            created_at,
            model,
            status,
            text,
            thinking,
            tool_calls,
            images,
            missing_images,
        }
    }

    pub fn list_artifacts(&self, id: &str) -> Result<Vec<ArtifactEntry>, String> {
        let dir = self
            .conv_dir(id)
            .ok_or_else(|| "Conversation not found".to_string())?;
        let mut out = Vec::new();
        collect_artifacts(&dir, &dir, 0, &mut out);
        out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
        Ok(out)
    }

    pub fn resolve_artifact_file(&self, id: &str, rel_path: &str) -> Result<PathBuf, String> {
        let dir = self
            .conv_dir(id)
            .ok_or_else(|| "Conversation not found".to_string())?;
        if rel_path.contains('\0')
            || rel_path.contains(".system_generated")
            || rel_path.contains("..")
        {
            return Err("Forbidden artifact path".to_string());
        }
        let cleaned = rel_path.trim_start_matches(['/', '\\']).replace('/', std::path::MAIN_SEPARATOR_STR);
        let candidate = dir.join(cleaned);
        let canon_dir = fs::canonicalize(&dir).map_err(|e| format!("dir error: {e}"))?;
        let canon_file = fs::canonicalize(&candidate).map_err(|_| "Artifact not found".to_string())?;
        if !canon_file.is_file() || !media::is_within_allowed_roots(&canon_file, &[canon_dir]) {
            return Err("Forbidden artifact path".to_string());
        }
        Ok(canon_file)
    }
}

fn summarize_tool_args(args: Option<&Value>) -> String {
    let Some(map) = args.and_then(|v| v.as_object()) else {
        return String::new();
    };
    for key in ["toolSummary", "focus", "Path", "CommandLine", "query", "Prompt", "Role"] {
        if let Some(val) = map.get(key) {
            let s = match val {
                Value::String(s) => s.trim_matches('"').to_string(),
                other => other.to_string(),
            };
            let trimmed = s.split_whitespace().collect::<Vec<_>>().join(" ");
            let chars: Vec<char> = trimmed.chars().collect();
            return if chars.len() > 72 {
                format!("{}…", chars[..72].iter().collect::<String>())
            } else {
                trimmed
            };
        }
    }
    String::new()
}

fn count_dir_items(dir: &Path, depth: usize) -> (usize, usize) {
    if depth > 1 {
        return (0, 0);
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut total = 0usize;
    let mut images = 0usize;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".system_generated" || name.starts_with('.') && name != ".user_uploaded" {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            let (sub_t, sub_i) = count_dir_items(&entry.path(), depth + 1);
            total += sub_t;
            images += sub_i;
        } else if meta.is_file() {
            total += 1;
            if media::is_image_ext(&entry.path()) {
                images += 1;
            }
        }
    }
    (total, images)
}

fn collect_artifacts(base: &Path, cur: &Path, depth: usize, out: &mut Vec<ArtifactEntry>) {
    if depth > 3 || out.len() >= 200 {
        return;
    }
    let Ok(rd) = fs::read_dir(cur) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".system_generated" {
            continue;
        }
        let p = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_artifacts(base, &p, depth + 1, out);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let Ok(rel) = p.strip_prefix(base) else {
            continue;
        };
        let rel_path = rel.to_string_lossy().replace('\\', "/");
        let is_image = media::is_image_ext(&p);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let is_markdown = matches!(ext.as_str(), "md" | "markdown");
        let (thumb_url, orig_url, view_url) = if is_image {
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            let ref_id = media::encode_ref(&media::display_clean_path(&canon));
            (
                Some(format!("/api/media?ref={ref_id}&tier=thumb")),
                Some(format!("/api/media?ref={ref_id}&tier=orig")),
                format!("/api/media?ref={ref_id}&tier=view"),
            )
        } else {
            let enc = percent_encoding::utf8_percent_encode(
                &rel_path,
                percent_encoding::NON_ALPHANUMERIC,
            )
            .to_string();
            let conv_id = base
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (
                None,
                None,
                format!("/api/conversations/{conv_id}/artifact?path={enc}"),
            )
        };
        out.push(ArtifactEntry {
            rel_path,
            name,
            size_bytes: meta.len(),
            modified_ms: modified_ms(&meta),
            is_image,
            is_markdown,
            view_url,
            thumb_url,
            orig_url,
        });
    }
}
