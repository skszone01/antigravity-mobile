use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub pin: String,
    pub session_secret: String,
    pub brain_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub agy_path: PathBuf,
    pub default_workdir: PathBuf,
    pub extra_media_roots: Vec<PathBuf>,
    pub max_conversations_index: usize,
    pub default_page_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedConfig {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub pin: String,
    pub session_secret: String,
    pub brain_dir: Option<String>,
    pub cache_dir: Option<String>,
    pub agy_path: Option<String>,
    pub default_workdir: Option<String>,
    pub extra_media_roots: Option<Vec<String>>,
    pub max_conversations_index: Option<usize>,
    pub default_page_size: Option<usize>,
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn random_digits(len: usize) -> String {
    let mut bytes = vec![0u8; len * 2];
    getrandom::fill(&mut bytes).expect("OS CSPRNG failed");
    let mut out = String::with_capacity(len);
    for b in bytes {
        if out.len() >= len {
            break;
        }
        // Rejection sampling to avoid modulo bias (0..250 maps evenly to 0..10)
        if b < 250 {
            out.push((b'0' + (b % 10)) as char);
        }
    }
    while out.len() < len {
        let mut one = [0u8; 1];
        getrandom::fill(&mut one).expect("OS CSPRNG failed");
        if one[0] < 250 {
            out.push((b'0' + (one[0] % 10)) as char);
        }
    }
    out
}

fn random_hex(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    getrandom::fill(&mut bytes).expect("OS CSPRNG failed");
    hex::encode(bytes)
}

pub fn config_file_path() -> PathBuf {
    if let Ok(p) = std::env::var("AG_MOBILE_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    home_dir()
        .join(".gemini")
        .join("antigravity-mobile")
        .join("config.json")
}

pub fn parse_cli_overrides() -> (Option<String>, Option<u16>, Option<String>, bool, bool) {
    let mut host = None;
    let mut port = None;
    let mut pin = None;
    let mut regen_pin = false;
    let mut show_help = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => host = args.next(),
            "--port" => port = args.next().and_then(|s| s.parse::<u16>().ok()),
            "--pin" => pin = args.next(),
            "--regen-pin" => regen_pin = true,
            "-h" | "--help" => show_help = true,
            _ => {}
        }
    }
    (host, port, pin, regen_pin, show_help)
}

pub fn load_or_create() -> Result<(AppConfig, PathBuf, bool), String> {
    let (cli_host, cli_port, cli_pin, regen_pin, _) = parse_cli_overrides();
    let cfg_path = config_file_path();
    if let Some(parent) = cfg_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let home = home_dir();
    let default_brain = home.join(".gemini").join("antigravity").join("brain");
    let default_cache = home
        .join(".gemini")
        .join("antigravity-mobile")
        .join("media-cache");
    let default_agy = home.join(".gemini").join("bin").join(if cfg!(windows) {
        "agy.exe"
    } else {
        "agy"
    });
    let default_workdir = if Path::new(r"D:\DEV").is_dir() {
        PathBuf::from(r"D:\DEV")
    } else {
        std::env::current_dir().unwrap_or_else(|_| home.clone())
    };

    let mut created = false;
    let mut persisted = if cfg_path.is_file() {
        let raw = fs::read_to_string(&cfg_path)
            .map_err(|e| format!("Failed reading config {}: {e}", cfg_path.display()))?;
        serde_json::from_str::<PersistedConfig>(&raw)
            .map_err(|e| format!("Invalid config JSON {}: {e}", cfg_path.display()))?
    } else {
        created = true;
        PersistedConfig {
            host: Some("0.0.0.0".to_string()),
            port: Some(8787),
            pin: random_digits(6),
            session_secret: random_hex(32),
            brain_dir: Some(default_brain.to_string_lossy().into_owned()),
            cache_dir: Some(default_cache.to_string_lossy().into_owned()),
            agy_path: Some(default_agy.to_string_lossy().into_owned()),
            default_workdir: Some(default_workdir.to_string_lossy().into_owned()),
            extra_media_roots: Some(vec![default_workdir.to_string_lossy().into_owned()]),
            max_conversations_index: Some(1500),
            default_page_size: Some(25),
        }
    };

    let mut dirty = created;
    if regen_pin {
        persisted.pin = random_digits(6);
        dirty = true;
    }
    if persisted.session_secret.len() < 32 {
        persisted.session_secret = random_hex(32);
        dirty = true;
    }

    if dirty {
        let json = serde_json::to_string_pretty(&persisted)
            .map_err(|e| format!("Serialize config failed: {e}"))?;
        fs::write(&cfg_path, json)
            .map_err(|e| format!("Failed writing config {}: {e}", cfg_path.display()))?;
    }

    let host = cli_host
        .or_else(|| std::env::var("AG_MOBILE_HOST").ok().filter(|s| !s.is_empty()))
        .or(persisted.host)
        .unwrap_or_else(|| "0.0.0.0".to_string());

    let port = cli_port
        .or_else(|| std::env::var("AG_MOBILE_PORT").ok().and_then(|s| s.parse().ok()))
        .or(persisted.port)
        .unwrap_or(8787);

    let pin = cli_pin
        .or_else(|| std::env::var("AG_MOBILE_PIN").ok().filter(|s| !s.is_empty()))
        .unwrap_or(persisted.pin);

    let brain_dir = std::env::var("AG_MOBILE_BRAIN_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| persisted.brain_dir.map(PathBuf::from))
        .unwrap_or(default_brain);

    let cache_dir = persisted
        .cache_dir
        .map(PathBuf::from)
        .unwrap_or(default_cache);
    let _ = fs::create_dir_all(&cache_dir);

    let agy_path = std::env::var("AG_MOBILE_AGY_PATH")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| persisted.agy_path.map(PathBuf::from))
        .unwrap_or(default_agy);

    let workdir = persisted
        .default_workdir
        .map(PathBuf::from)
        .unwrap_or_else(|| default_workdir.clone());

    let extra_media_roots = persisted
        .extra_media_roots
        .unwrap_or_else(|| vec![default_workdir.to_string_lossy().into_owned()])
        .into_iter()
        .map(PathBuf::from)
        .collect();

    Ok((
        AppConfig {
            host,
            port,
            pin,
            session_secret: persisted.session_secret,
            brain_dir,
            cache_dir,
            agy_path,
            default_workdir: workdir,
            extra_media_roots,
            max_conversations_index: persisted.max_conversations_index.unwrap_or(1500),
            default_page_size: persisted.default_page_size.unwrap_or(25).clamp(5, 100),
        },
        cfg_path,
        created,
    ))
}

impl AppConfig {
    pub fn allowed_media_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::with_capacity(self.extra_media_roots.len() + 2);
        roots.push(self.brain_dir.clone());
        if let Some(parent) = self.brain_dir.parent() {
            // Also allow ~/.gemini/antigravity/html_artifacts or temp images if created under parent
            let temp_media = parent.join("tempmediaStorage");
            if temp_media.exists() {
                roots.push(temp_media);
            }
            let html_art = parent.join("html_artifacts");
            if html_art.exists() {
                roots.push(html_art);
            }
        }
        for r in &self.extra_media_roots {
            roots.push(r.clone());
        }
        roots
    }
}
