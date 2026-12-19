use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

pub const INDEX_HTML: &str = include_str!("../web/index.html");
pub const STYLES_CSS: &str = include_str!("../web/styles.css");
pub const APP_JS: &str = include_str!("../web/app.js");
pub const VIEWER_JS: &str = include_str!("../web/viewer.js");
pub const MARKDOWN_JS: &str = include_str!("../web/markdown.js");
pub const MANIFEST_JSON: &str = include_str!("../web/manifest.webmanifest");
pub const SW_JS: &str = include_str!("../web/sw.js");
pub const ICON_SVG: &str = include_str!("../web/icon.svg");
pub const APPLE_TOUCH_ICON_PNG: &[u8] = include_bytes!("../web/apple-touch-icon.png");
pub const ICON_192_PNG: &[u8] = include_bytes!("../web/icon-192.png");
pub const ICON_512_PNG: &[u8] = include_bytes!("../web/icon-512.png");

fn asset_response(content_type: &'static str, cache: &'static str, body: Vec<u8>) -> Response {
    let mut resp = (StatusCode::OK, body).into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    resp
}

pub async fn serve_index() -> Response {
    let mut resp = asset_response(
        "text/html; charset=utf-8",
        "no-cache",
        INDEX_HTML.as_bytes().to_vec(),
    );
    resp.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; font-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
    );
    resp
}

pub async fn serve_styles() -> Response {
    asset_response(
        "text/css; charset=utf-8",
        "no-cache",
        STYLES_CSS.as_bytes().to_vec(),
    )
}

pub async fn serve_app_js() -> Response {
    asset_response(
        "application/javascript; charset=utf-8",
        "no-cache",
        APP_JS.as_bytes().to_vec(),
    )
}

pub async fn serve_viewer_js() -> Response {
    asset_response(
        "application/javascript; charset=utf-8",
        "no-cache",
        VIEWER_JS.as_bytes().to_vec(),
    )
}

pub async fn serve_markdown_js() -> Response {
    asset_response(
        "application/javascript; charset=utf-8",
        "no-cache",
        MARKDOWN_JS.as_bytes().to_vec(),
    )
}

pub async fn serve_manifest() -> Response {
    asset_response(
        "application/manifest+json; charset=utf-8",
        "public, max-age=3600",
        MANIFEST_JSON.as_bytes().to_vec(),
    )
}

pub async fn serve_sw() -> Response {
    let mut resp = asset_response(
        "application/javascript; charset=utf-8",
        "no-cache, must-revalidate",
        SW_JS.as_bytes().to_vec(),
    );
    resp.headers_mut()
        .insert("service-worker-allowed", HeaderValue::from_static("/"));
    resp
}

pub async fn serve_icon_svg() -> Response {
    let mut resp = asset_response(
        "image/svg+xml",
        "public, max-age=86400",
        ICON_SVG.as_bytes().to_vec(),
    );
    resp.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    resp
}

pub async fn serve_apple_icon() -> Response {
    asset_response(
        "image/png",
        "public, max-age=86400",
        APPLE_TOUCH_ICON_PNG.to_vec(),
    )
}

pub async fn serve_icon_192() -> Response {
    asset_response(
        "image/png",
        "public, max-age=86400",
        ICON_192_PNG.to_vec(),
    )
}

pub async fn serve_icon_512() -> Response {
    asset_response(
        "image/png",
        "public, max-age=86400",
        ICON_512_PNG.to_vec(),
    )
}
