use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use percent_encoding::percent_decode_str;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
pub struct ImageMeta {
    pub r#ref: String,
    pub name: String,
    pub alt: String,
    pub mime: String,
    pub exists: bool,
    pub orig_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub thumb_url: String,
    pub view_url: String,
    pub orig_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaTier {
    Thumb,
    View,
    Orig,
}

impl MediaTier {
    pub fn from_str(s: Option<&str>) -> Self {
        match s.unwrap_or("view").to_ascii_lowercase().as_str() {
            "thumb" | "thumbnail" => Self::Thumb,
            "orig" | "original" | "full" | "hd" => Self::Orig,
            _ => Self::View,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Thumb => "thumb",
            Self::View => "view",
            Self::Orig => "orig",
        }
    }
}

pub fn is_image_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "svg"
    )
}

pub fn mime_for_ext(path: &Path) -> &'static str {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return "application/octet-stream";
    };
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

pub fn encode_ref(raw_path: &str) -> String {
    URL_SAFE_NO_PAD.encode(raw_path.as_bytes())
}

pub fn decode_ref(ref_str: &str) -> Option<String> {
    let bytes = URL_SAFE_NO_PAD.decode(ref_str.trim()).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    if s.is_empty() || s.contains('\0') {
        return None;
    }
    Some(s)
}

/// Convert a file URI, percent-encoded URI, Windows path, or relative path into a local PathBuf.
pub fn parse_candidate_path(raw: &str, conv_dir: Option<&Path>) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>');
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    // Strip query/hash fragments if not part of local filename
    let no_frag = if let Some(rest) = trimmed
        .strip_prefix("file:///")
        .or_else(|| trimmed.strip_prefix("file://localhost/"))
    {
        let stripped = rest.split(['?', '#']).next().unwrap_or(rest);
        let decoded = percent_decode_str(stripped).decode_utf8_lossy().into_owned();
        if cfg!(windows) {
            decoded.replace('/', "\\")
        } else if decoded.starts_with('/') {
            decoded
        } else {
            format!("/{decoded}")
        }
    } else if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        let stripped = rest.split(['?', '#']).next().unwrap_or(rest);
        let decoded = percent_decode_str(stripped).decode_utf8_lossy().into_owned();
        if cfg!(windows) {
            decoded.trim_start_matches('/').replace('/', "\\")
        } else {
            decoded
        }
    } else {
        // Regular path (possibly with %20 encoding or forward slashes)
        let cleaned = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
        if cleaned.contains('%') {
            let decoded = percent_decode_str(cleaned).decode_utf8_lossy().into_owned();
            if Path::new(&decoded).exists() {
                decoded
            } else {
                cleaned.to_string()
            }
        } else {
            cleaned.to_string()
        }
    };

    let mut p = PathBuf::from(&no_frag);
    if cfg!(windows) {
        // Handle "/C:/Users/..." or "/d:/..."
        let s = p.to_string_lossy();
        if s.len() >= 3
            && (s.starts_with('/') || s.starts_with('\\'))
            && s.as_bytes()[1].is_ascii_alphabetic()
            && s.as_bytes()[2] == b':'
        {
            p = PathBuf::from(s[1..].replace('/', "\\"));
        }
    }

    if !p.is_absolute() {
        if let Some(base) = conv_dir {
            p = base.join(p);
        } else {
            return None;
        }
    }
    Some(p)
}

fn normalized_cmp(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

pub fn is_within_allowed_roots(canonical_file: &Path, allowed_roots: &[PathBuf]) -> bool {
    let file_s = normalized_cmp(canonical_file);
    for root in allowed_roots {
        let Ok(canon_root) = std::fs::canonicalize(root) else {
            continue;
        };
        let mut root_s = normalized_cmp(&canon_root);
        while root_s.ends_with('\\') && root_s.len() > 3 {
            root_s.pop();
        }
        if file_s == root_s {
            return true;
        }
        let prefix = if root_s.ends_with('\\') {
            root_s
        } else {
            format!("{root_s}\\")
        };
        if file_s.starts_with(&prefix) {
            return true;
        }
    }
    false
}

/// Strictly resolve an image path inside allowlisted roots.
pub fn resolve_allowed_image(
    raw: &str,
    conv_dir: Option<&Path>,
    allowed_roots: &[PathBuf],
) -> Option<PathBuf> {
    let candidate = parse_candidate_path(raw, conv_dir)?;
    if !is_image_ext(&candidate) {
        return None;
    }
    let canonical = std::fs::canonicalize(&candidate).ok()?;
    if !canonical.is_file() || !is_image_ext(&canonical) {
        return None;
    }
    if !is_within_allowed_roots(&canonical, allowed_roots) {
        return None;
    }
    Some(canonical)
}

pub fn build_image_meta(
    raw: &str,
    alt: &str,
    conv_dir: Option<&Path>,
    allowed_roots: &[PathBuf],
) -> Option<ImageMeta> {
    let canonical = resolve_allowed_image(raw, conv_dir, allowed_roots)?;
    let meta = std::fs::metadata(&canonical).ok()?;
    let orig_bytes = meta.len();
    let name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let mime = mime_for_ext(&canonical).to_string();
    let ref_id = encode_ref(&display_clean_path(&canonical));
    let (width, height) = read_dimensions_fast(&canonical);

    Some(ImageMeta {
        thumb_url: format!("/api/media?ref={ref_id}&tier=thumb"),
        view_url: format!("/api/media?ref={ref_id}&tier=view"),
        orig_url: format!("/api/media?ref={ref_id}&tier=orig"),
        r#ref: ref_id,
        name,
        alt: alt.to_string(),
        mime,
        exists: true,
        orig_bytes,
        width,
        height,
    })
}

pub fn display_clean_path(canonical: &Path) -> String {
    let s = canonical.to_string_lossy().into_owned();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        s
    }
}

fn read_dimensions_fast(path: &Path) -> (Option<u32>, Option<u32>) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "svg" {
        return (None, None);
    }
    match ImageReader::open(path).and_then(|r| Ok(r.with_guessed_format()?.into_dimensions())) {
        Ok(Ok((w, h))) => (Some(w), Some(h)),
        _ => (None, None),
    }
}

pub struct PreparedMedia {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub etag: String,
    pub orig_bytes: u64,
    pub orig_width: Option<u32>,
    pub orig_height: Option<u32>,
    pub filename: String,
    pub tier_served: &'static str,
    pub is_svg: bool,
}

pub fn load_or_render_media(
    canonical: &Path,
    cache_dir: &Path,
    tier: MediaTier,
) -> Result<PreparedMedia, String> {
    let meta = std::fs::metadata(canonical).map_err(|e| format!("stat failed: {e}"))?;
    let orig_bytes = meta.len();
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let filename = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let orig_mime = mime_for_ext(canonical);

    let mut hasher = Sha256::new();
    hasher.update(display_clean_path(canonical).as_bytes());
    hasher.update(b"|");
    hasher.update(orig_bytes.to_le_bytes());
    hasher.update(b"|");
    hasher.update(mtime_ms.to_le_bytes());
    hasher.update(b"|");
    hasher.update(tier.as_str().as_bytes());
    let hash_hex = hex::encode(hasher.finalize());
    let etag = format!("\"{}\"", &hash_hex[..24]);

    let (orig_w, orig_h) = read_dimensions_fast(canonical);

    // SVG: always stream directly (caller applies strict sandbox CSP header)
    if ext == "svg" {
        let bytes = std::fs::read(canonical).map_err(|e| format!("read svg failed: {e}"))?;
        return Ok(PreparedMedia {
            bytes,
            content_type: "image/svg+xml",
            etag,
            orig_bytes,
            orig_width: None,
            orig_height: None,
            filename,
            tier_served: "orig",
            is_svg: true,
        });
    }

    // Original explicitly requested by user
    if tier == MediaTier::Orig {
        let bytes = std::fs::read(canonical).map_err(|e| format!("read image failed: {e}"))?;
        return Ok(PreparedMedia {
            bytes,
            content_type: orig_mime,
            etag,
            orig_bytes,
            orig_width: orig_w,
            orig_height: orig_h,
            filename,
            tier_served: "orig",
            is_svg: false,
        });
    }

    let browser_safe = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif");
    let max_orig_edge = orig_w.unwrap_or(9999).max(orig_h.unwrap_or(9999));

    // Preserve animated GIFs when reasonable size
    if ext == "gif"
        && ((tier == MediaTier::View && orig_bytes <= 8 * 1024 * 1024)
            || (tier == MediaTier::Thumb && orig_bytes <= 2 * 1024 * 1024))
    {
        let bytes = std::fs::read(canonical).map_err(|e| format!("read gif failed: {e}"))?;
        return Ok(PreparedMedia {
            bytes,
            content_type: "image/gif",
            etag,
            orig_bytes,
            orig_width: orig_w,
            orig_height: orig_h,
            filename,
            tier_served: "orig",
            is_svg: false,
        });
    }

    // Fast passthrough when already small and browser-safe (zero quality loss, zero CPU)
    if browser_safe {
        let passthrough = match tier {
            MediaTier::Thumb => max_orig_edge <= 720 && orig_bytes <= 150 * 1024,
            MediaTier::View => max_orig_edge <= 1920 && orig_bytes <= 1_800_000,
            MediaTier::Orig => true,
        };
        if passthrough {
            let bytes = std::fs::read(canonical).map_err(|e| format!("read image failed: {e}"))?;
            return Ok(PreparedMedia {
                bytes,
                content_type: orig_mime,
                etag,
                orig_bytes,
                orig_width: orig_w,
                orig_height: orig_h,
                filename,
                tier_served: tier.as_str(),
                is_svg: false,
            });
        }
    }

    // Check disk cache
    let cache_jpg = cache_dir.join(format!("{hash_hex}.jpg"));
    let cache_png = cache_dir.join(format!("{hash_hex}.png"));
    if cache_jpg.is_file() {
        if let Ok(bytes) = std::fs::read(&cache_jpg) {
            return Ok(PreparedMedia {
                bytes,
                content_type: "image/jpeg",
                etag,
                orig_bytes,
                orig_width: orig_w,
                orig_height: orig_h,
                filename,
                tier_served: tier.as_str(),
                is_svg: false,
            });
        }
    }
    if cache_png.is_file() {
        if let Ok(bytes) = std::fs::read(&cache_png) {
            return Ok(PreparedMedia {
                bytes,
                content_type: "image/png",
                etag,
                orig_bytes,
                orig_width: orig_w,
                orig_height: orig_h,
                filename,
                tier_served: tier.as_str(),
                is_svg: false,
            });
        }
    }

    // Decode + apply EXIF orientation + resize safely for iOS WebKit memory limits
    let reader = ImageReader::open(canonical)
        .map_err(|e| format!("open image failed: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("format guess failed: {e}"))?;

    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("decoder init failed: {e}"))?;
    let orientation = decoder.orientation().ok();
    let true_w = decoder.dimensions().0;
    let true_h = decoder.dimensions().1;
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| format!("decode failed: {e}"))?;
    if let Some(orient) = orientation {
        img.apply_orientation(orient);
    }

    let (max_edge, filter, quality) = match tier {
        MediaTier::Thumb => (720u32, FilterType::Triangle, 80u8),
        MediaTier::View => (1800u32, FilterType::Lanczos3, 88u8),
        MediaTier::Orig => (u32::MAX, FilterType::Lanczos3, 95u8),
    };

    let (w, h) = (img.width(), img.height());
    if w > max_edge || h > max_edge {
        img = img.resize(max_edge, max_edge, filter);
    }

    let has_alpha = image_uses_transparency(&img);
    let (bytes, content_type, cache_file) = if has_alpha && tier == MediaTier::View {
        let mut buf = Vec::new();
        img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .map_err(|e| format!("encode png failed: {e}"))?;
        (buf, "image/png", cache_png)
    } else {
        let rgb = if has_alpha {
            // Composite over dark slate background matching app viewer for thumbnails
            let mut rgba = img.to_rgba8();
            for p in rgba.pixels_mut() {
                let a = p[3] as f32 / 255.0;
                p[0] = (p[0] as f32 * a + 16.0 * (1.0 - a)) as u8;
                p[1] = (p[1] as f32 * a + 20.0 * (1.0 - a)) as u8;
                p[2] = (p[2] as f32 * a + 26.0 * (1.0 - a)) as u8;
                p[3] = 255;
            }
            DynamicImage::ImageRgba8(rgba).to_rgb8()
        } else {
            img.to_rgb8()
        };
        let mut buf = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
        enc.encode_image(&rgb)
            .map_err(|e| format!("encode jpeg failed: {e}"))?;
        (buf, "image/jpeg", cache_jpg)
    };

    let _ = std::fs::create_dir_all(cache_dir);
    let _ = std::fs::write(&cache_file, &bytes);

    Ok(PreparedMedia {
        bytes,
        content_type,
        etag,
        orig_bytes,
        orig_width: Some(true_w),
        orig_height: Some(true_h),
        filename,
        tier_served: tier.as_str(),
        is_svg: false,
    })
}

fn image_uses_transparency(img: &DynamicImage) -> bool {
    match img.color() {
        ColorType::La8 | ColorType::Rgba8 | ColorType::La16 | ColorType::Rgba16 | ColorType::Rgba32F => {
            let rgba = img.to_rgba8();
            // Sample evenly so huge images stay instant
            let total = rgba.as_raw().len() / 4;
            let step = (total / 4096).max(1);
            let mut idx = 0usize;
            while idx < total {
                if rgba.as_raw()[idx * 4 + 3] < 250 {
                    return true;
                }
                idx += step;
            }
            false
        }
        _ => false,
    }
}
