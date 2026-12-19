mod agy_runner;
mod auth;
mod config;
mod media;
mod transcripts;
mod web;

use agy_runner::{AgyRunner, SendPromptRequest};
use auth::{AuthError, AuthManager};
use axum::extract::{ConnectInfo, Path as AxumPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use config::AppConfig;
use futures_util::stream;
use media::MediaTier;
use qrcode::{QrCode, render::unicode};
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use transcripts::TranscriptStore;

struct AppState {
    config: AppConfig,
    auth: AuthManager,
    store: TranscriptStore,
    runner: AgyRunner,
}

#[derive(Deserialize)]
struct LoginReq {
    pin: String,
}

#[derive(Deserialize)]
struct ConvListQuery {
    q: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct MessagesQuery {
    before: Option<i64>,
    after: Option<i64>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct MediaQuery {
    r#ref: String,
    tier: Option<String>,
    dl: Option<String>,
}

#[derive(Deserialize)]
struct ArtifactQuery {
    path: String,
}

fn json_err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn require_auth(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    if state.auth.is_authenticated(headers) {
        Ok(())
    } else {
        Err(json_err(StatusCode::UNAUTHORIZED, "กรุณาใส่รหัส PIN ก่อนใช้งาน"))
    }
}

async fn api_health(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let authed = state.auth.is_authenticated(&headers);
    Json(json!({
        "ok": true,
        "authenticated": authed,
        "agy_available": state.runner.is_available(),
        "default_workdir": if authed { Some(state.config.default_workdir.to_string_lossy().into_owned()) } else { None },
        "default_page_size": state.config.default_page_size,
        "version": env!("CARGO_PKG_VERSION"),
    }))
    .into_response()
}

async fn api_login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Response {
    let key = auth::client_key(&headers, &addr.ip().to_string());
    match state.auth.verify_pin(&key, &req.pin) {
        Ok(token) => {
            let cookie = state.auth.build_session_cookie(&token, &headers);
            let mut resp = (StatusCode::OK, Json(json!({ "ok": true, "token": token }))).into_response();
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                resp.headers_mut().append(header::SET_COOKIE, val);
            }
            resp
        }
        Err(AuthError::InvalidPin(rem)) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": format!("รหัส PIN ไม่ถูกต้อง (ลองได้อีก {rem} ครั้ง)"),
                "remaining_attempts": rem
            })),
        )
            .into_response(),
        Err(AuthError::RateLimited(wait_secs)) => (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": format!("ใส่ผิดเกินกำหนด กรุณารอ {wait_secs} วินาที"),
                "retry_after": wait_secs
            })),
        )
            .into_response(),
    }
}

async fn api_logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let cookie = state.auth.build_logout_cookie(&headers);
    let mut resp = (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(header::SET_COOKIE, val);
    }
    resp
}

async fn api_conversations(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ConvListQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let st = state.clone();
    let query_s = q.q.clone();
    let offset = q.offset.unwrap_or(0);
    let limit = q.limit.unwrap_or(30);
    let res = tokio::task::spawn_blocking(move || {
        st.store.list_conversations(query_s.as_deref(), offset, limit)
    })
    .await;
    match res {
        Ok(list) => Json(list).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("list failed: {e}")),
    }
}

async fn api_messages(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<MessagesQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let st = state.clone();
    let limit = q.limit.unwrap_or(state.config.default_page_size);
    let res = tokio::task::spawn_blocking(move || {
        st.store.get_messages(&id, q.before, q.after, limit)
    })
    .await;
    match res {
        Ok(Ok(page)) => Json(page).into_response(),
        Ok(Err(e)) => json_err(StatusCode::NOT_FOUND, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("load failed: {e}")),
    }
}

async fn api_conv_stream(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let initial = state.store.transcript_version(&id).unwrap_or_default();
    let st = state.clone();
    let stream = stream::unfold((st, id, initial), |(st, id, mut last)| async move {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let cur = st.store.transcript_version(&id).unwrap_or_default();
        if cur != last && !cur.is_empty() {
            last = cur.clone();
            let ev = Event::default()
                .event("updated")
                .data(json!({ "version": cur }).to_string());
            Some((Ok::<Event, Infallible>(ev), (st, id, last)))
        } else {
            let ev = Event::default().comment("ping");
            Some((Ok::<Event, Infallible>(ev), (st, id, last)))
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn api_artifacts(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let st = state.clone();
    let res = tokio::task::spawn_blocking(move || st.store.list_artifacts(&id)).await;
    match res {
        Ok(Ok(items)) => Json(json!({ "artifacts": items })).into_response(),
        Ok(Err(e)) => json_err(StatusCode::NOT_FOUND, e),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

async fn api_artifact_file(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<ArtifactQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let path = match state.store.resolve_artifact_file(&id, &q.path) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::FORBIDDEN, e),
    };
    if media::is_image_ext(&path) {
        let ref_id = media::encode_ref(&media::display_clean_path(&path));
        return Json(json!({
            "is_image": true,
            "thumb_url": format!("/api/media?ref={ref_id}&tier=thumb"),
            "view_url": format!("/api/media?ref={ref_id}&tier=view"),
            "orig_url": format!("/api/media?ref={ref_id}&tier=orig"),
        }))
        .into_response();
    }
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(e) => return json_err(StatusCode::NOT_FOUND, format!("read failed: {e}")),
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let is_text = matches!(
        ext.as_str(),
        "md" | "markdown" | "txt" | "json" | "jsonl" | "csv" | "log" | "yaml" | "yml" | "toml" | "xml" | "ini" | "rs" | "js" | "ts" | "py" | "css"
    );
    let content_type = if is_text {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    };
    let mut resp = (StatusCode::OK, bytes).into_response();
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

async fn api_media(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<MediaQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let Some(raw) = media::decode_ref(&q.r#ref) else {
        return json_err(StatusCode::BAD_REQUEST, "Invalid media reference");
    };
    let allowed = state.config.allowed_media_roots();
    let Some(canonical) = media::resolve_allowed_image(&raw, None, &allowed) else {
        return json_err(StatusCode::NOT_FOUND, "Image not found or outside allowed directories");
    };

    let tier = MediaTier::from_str(q.tier.as_deref());
    let cache_dir = state.config.cache_dir.clone();
    let prepared = match tokio::task::spawn_blocking(move || {
        media::load_or_render_media(&canonical, &cache_dir, tier)
    })
    .await
    {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => return json_err(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    };

    // Honor ETag for instant repeat loads on iOS!
    if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm.trim() == prepared.etag {
            let mut resp = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(v) = HeaderValue::from_str(&prepared.etag) {
                resp.headers_mut().insert(header::ETAG, v);
            }
            return resp;
        }
    }

    let mut resp = (StatusCode::OK, prepared.bytes).into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(prepared.content_type),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(v) = HeaderValue::from_str(&prepared.etag) {
        h.insert(header::ETAG, v);
    }
    if let Ok(v) = HeaderValue::from_str(&prepared.orig_bytes.to_string()) {
        h.insert("x-image-orig-bytes", v);
    }
    if let (Some(w), Some(ht)) = (prepared.orig_width, prepared.orig_height) {
        if let Ok(v) = HeaderValue::from_str(&format!("{w}x{ht}")) {
            h.insert("x-image-orig-dims", v);
        }
    }
    h.insert("x-image-tier", HeaderValue::from_static(prepared.tier_served));
    if prepared.is_svg {
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        );
    }
    if q.dl.as_deref() == Some("1") {
        let safe_name = prepared
            .filename
            .replace(['"', '\\', '\r', '\n'], "_");
        if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{safe_name}\"")) {
            h.insert(header::CONTENT_DISPOSITION, v);
        }
    }
    resp
}

async fn api_models(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let models = state.runner.list_models().await;
    Json(json!({ "models": models, "agy_available": state.runner.is_available() })).into_response()
}

async fn api_runs_list(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    Json(json!({ "runs": state.runner.active_runs() })).into_response()
}

async fn api_send_prompt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SendPromptRequest>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    match state.runner.start_run(req) {
        Ok(run_id) => (StatusCode::ACCEPTED, Json(json!({ "run_id": run_id }))).into_response(),
        Err(e) => json_err(StatusCode::CONFLICT, e),
    }
}

async fn api_stop_run(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(run_id): AxumPath<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let stopped = state.runner.stop_run(&run_id);
    Json(json!({ "ok": stopped })).into_response()
}

async fn api_run_stream_live(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(run_id): AxumPath<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers) {
        return r;
    }
    let Some((history, rx, status)) = state.runner.subscribe(&run_id) else {
        return json_err(StatusCode::NOT_FOUND, "Run not found");
    };
    let done_already = status != "running";
    let (out_tx, out_rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(64);
    tokio::spawn(async move {
        for ev in history {
            let msg = Event::default()
                .event(ev.event.clone())
                .data(serde_json::to_string(&ev).unwrap_or_default());
            if out_tx.send(Ok(msg)).await.is_err() {
                return;
            }
        }
        if done_already {
            return;
        }
        let mut rx = rx;
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let is_terminal = matches!(ev.event.as_str(), "done" | "error" | "stopped");
                    let msg = Event::default()
                        .event(ev.event.clone())
                        .data(serde_json::to_string(&ev).unwrap_or_default());
                    if out_tx.send(Ok(msg)).await.is_err() || is_terminal {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    let s = stream::unfold(out_rx, |mut r| async move {
        let item = r.recv().await?;
        Some((item, r))
    });
    Sse::new(s)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

fn local_ipv4_addresses() -> Vec<String> {
    let mut ips = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(out) = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceAlias -notmatch 'Loopback' -and $_.IPAddress -notmatch '^169\\.' } | ForEach-Object { $_.InterfaceAlias + '|' + $_.IPAddress }",
            ])
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let t = line.trim();
                if !t.is_empty() {
                    ips.push(t.to_string());
                }
            }
        }
    }
    ips
}

fn print_banner(cfg: &AppConfig, cfg_path: &std::path::Path, created: bool) {
    println!("============================================================");
    println!("  Antigravity Mobile (Rust v{})", env!("CARGO_PKG_VERSION"));
    println!("============================================================");
    println!("  Config : {}", cfg_path.display());
    println!("  Brain  : {}", cfg.brain_dir.display());
    println!("  agy    : {}", cfg.agy_path.display());
    println!(
        "  PIN    : {} {}",
        cfg.pin,
        if created { "(newly generated!)" } else { "" }
    );
    println!("  Listen : http://{}:{}", cfg.host, cfg.port);
    println!("------------------------------------------------------------");
    let mut qr_url = format!("http://127.0.0.1:{}", cfg.port);
    let ips = local_ipv4_addresses();
    for entry in &ips {
        let mut parts = entry.splitn(2, '|');
        let iface = parts.next().unwrap_or("");
        let ip = parts.next().unwrap_or("");
        if !ip.is_empty() {
            let url = format!("http://{ip}:{}", cfg.port);
            println!("  [{iface}] {url}");
            if qr_url.contains("127.0.0.1") && (ip.starts_with("192.168.") || ip.starts_with("10.")) {
                qr_url = url;
            }
        }
    }
    println!("------------------------------------------------------------");
    println!("  Scan QR on iPhone (Safari -> Share -> Add to Home Screen):");
    println!("  URL: {qr_url}");
    if let Ok(code) = QrCode::new(qr_url.as_bytes()) {
        let s = code
            .render::<unicode::Dense1x2>()
            .dark_color(unicode::Dense1x2::Light)
            .light_color(unicode::Dense1x2::Dark)
            .quiet_zone(true)
            .build();
        println!("{s}");
    }
    println!("  Press Ctrl+C to stop.");
    println!("============================================================");
}

#[tokio::main]
async fn main() {
    let (_, _, _, _, show_help) = config::parse_cli_overrides();
    if show_help {
        println!(
            "antigravity-mobile [options]\n  --host <ip>     Bind address (default: 0.0.0.0)\n  --port <port>   Listen port (default: 8787)\n  --pin <pin>     Override PIN for this run\n  --regen-pin     Generate a new random 6-digit PIN and save to config\n  -h, --help      Show help"
        );
        return;
    }

    let (cfg, cfg_path, created) = match config::load_or_create() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Config error: {e}");
            std::process::exit(1);
        }
    };

    let allowed_roots = cfg.allowed_media_roots();
    let store = TranscriptStore::new(
        cfg.brain_dir.clone(),
        allowed_roots,
        cfg.max_conversations_index,
    );
    let auth = AuthManager::new(cfg.pin.clone(), cfg.session_secret.clone());
    let runner = AgyRunner::new(cfg.agy_path.clone(), cfg.default_workdir.clone());

    let state = Arc::new(AppState {
        config: cfg.clone(),
        auth,
        store,
        runner,
    });

    let app = Router::new()
        // Embedded iOS PWA shell
        .route("/", get(web::serve_index))
        .route("/index.html", get(web::serve_index))
        .route("/styles.css", get(web::serve_styles))
        .route("/app.js", get(web::serve_app_js))
        .route("/viewer.js", get(web::serve_viewer_js))
        .route("/markdown.js", get(web::serve_markdown_js))
        .route("/manifest.webmanifest", get(web::serve_manifest))
        .route("/sw.js", get(web::serve_sw))
        .route("/icon.svg", get(web::serve_icon_svg))
        .route("/apple-touch-icon.png", get(web::serve_apple_icon))
        .route("/icon-192.png", get(web::serve_icon_192))
        .route("/icon-512.png", get(web::serve_icon_512))
        // API
        .route("/api/health", get(api_health))
        .route("/api/auth/login", post(api_login))
        .route("/api/auth/logout", post(api_logout))
        .route("/api/conversations", get(api_conversations))
        .route("/api/conversations/{id}/messages", get(api_messages))
        .route("/api/conversations/{id}/stream", get(api_conv_stream))
        .route("/api/conversations/{id}/artifacts", get(api_artifacts))
        .route("/api/conversations/{id}/artifact", get(api_artifact_file))
        .route("/api/media", get(api_media))
        .route("/api/models", get(api_models))
        .route("/api/runs", get(api_runs_list))
        .route("/api/prompt", post(api_send_prompt))
        .route("/api/runs/{run_id}/stop", post(api_stop_run))
        .route("/api/runs/{run_id}/stream", get(api_run_stream_live))
        .layer(CompressionLayer::new())
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port)
        .parse()
        .unwrap_or_else(|e| {
            eprintln!("Invalid listen address {}:{}: {e}", cfg.host, cfg.port);
            std::process::exit(1);
        });

    print_banner(&cfg, &cfg_path, created);

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind {addr}: {e}");
            std::process::exit(1);
        }
    };

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    .unwrap_or_else(|e| {
        eprintln!("Server error: {e}");
        std::process::exit(1);
    });
}
