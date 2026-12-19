use axum::http::{HeaderMap, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "ag_mobile_session";
const SESSION_TTL_SECS: u64 = 30 * 24 * 60 * 60; // 30 days
const MAX_FAILED_ATTEMPTS: u32 = 5;
const LOCKOUT_WINDOW: Duration = Duration::from_secs(300);

pub struct AuthManager {
    pin: String,
    secret: Vec<u8>,
    attempts: Mutex<HashMap<String, (u32, Instant)>>,
}

impl AuthManager {
    pub fn new(pin: String, secret_hex: String) -> Self {
        let secret = hex::decode(secret_hex).unwrap_or_else(|_| vec![0u8; 32]);
        Self {
            pin,
            secret,
            attempts: Mutex::new(HashMap::new()),
        }
    }

    pub fn verify_pin(&self, client_key: &str, candidate: &str) -> Result<String, AuthError> {
        // Check brute-force rate limit per IP/client
        {
            let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            map.retain(|_, (_, ts)| now.duration_since(*ts) < LOCKOUT_WINDOW);
            if let Some((count, ts)) = map.get(client_key) {
                if *count >= MAX_FAILED_ATTEMPTS {
                    let wait = LOCKOUT_WINDOW
                        .checked_sub(now.duration_since(*ts))
                        .unwrap_or_default()
                        .as_secs();
                    return Err(AuthError::RateLimited(wait.max(1)));
                }
            }
        }

        let a = self.pin.trim().as_bytes();
        let b = candidate.trim().as_bytes();
        let ok = a.len() == b.len() && bool::from(a.ct_eq(b));

        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        if ok {
            map.remove(client_key);
            Ok(self.issue_token())
        } else {
            let entry = map
                .entry(client_key.to_string())
                .or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
            let remaining = MAX_FAILED_ATTEMPTS.saturating_sub(entry.0);
            Err(AuthError::InvalidPin(remaining))
        }
    }

    fn sign(&self, payload: &[u8]) -> Vec<u8> {
        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC key");
        mac.update(payload);
        mac.finalize().into_bytes().to_vec()
    }

    pub fn issue_token(&self) -> String {
        let now = unix_now();
        let exp = now + SESSION_TTL_SECS;
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).expect("OS CSPRNG failed");
        let payload = format!("{exp}.{}", URL_SAFE_NO_PAD.encode(nonce));
        let sig = self.sign(payload.as_bytes());
        format!("{payload}.{}", URL_SAFE_NO_PAD.encode(sig))
    }

    pub fn verify_token(&self, token: &str) -> bool {
        let mut parts = token.splitn(3, '.');
        let (Some(exp_s), Some(nonce_s), Some(sig_s)) = (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        let Ok(exp) = exp_s.parse::<u64>() else {
            return false;
        };
        if unix_now() > exp {
            return false;
        }
        let Ok(sig) = URL_SAFE_NO_PAD.decode(sig_s) else {
            return false;
        };
        let payload = format!("{exp_s}.{nonce_s}");
        let expected = self.sign(payload.as_bytes());
        expected.len() == sig.len() && bool::from(expected.ct_eq(&sig))
    }

    pub fn is_authenticated(&self, headers: &HeaderMap) -> bool {
        if let Some(auth_val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
            if let Some(bearer) = auth_val.strip_prefix("Bearer ") {
                if self.verify_token(bearer.trim()) {
                    return true;
                }
            }
        }
        if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for pair in cookie_hdr.split(';') {
                let mut kv = pair.trim().splitn(2, '=');
                if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
                    if k.trim() == SESSION_COOKIE_NAME && self.verify_token(v.trim()) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn build_session_cookie(&self, token: &str, headers: &HeaderMap) -> String {
        let is_https = headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.eq_ignore_ascii_case("https"))
            .unwrap_or(false);
        let secure = if is_https { "; Secure" } else { "" };
        format!(
            "{SESSION_COOKIE_NAME}={token}; Path=/; Max-Age={SESSION_TTL_SECS}; HttpOnly; SameSite=Lax{secure}"
        )
    }

    pub fn build_logout_cookie(&self, headers: &HeaderMap) -> String {
        let is_https = headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.eq_ignore_ascii_case("https"))
            .unwrap_or(false);
        let secure = if is_https { "; Secure" } else { "" };
        format!("{SESSION_COOKIE_NAME}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{secure}")
    }
}

pub enum AuthError {
    InvalidPin(u32),
    RateLimited(u64),
}

pub fn client_key(headers: &HeaderMap, fallback_ip: &str) -> String {
    if let Some(cf) = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()) {
        if !cf.trim().is_empty() {
            return cf.trim().to_string();
        }
    }
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff.split(',').next() {
            if !first.trim().is_empty() {
                return first.trim().to_string();
            }
        }
    }
    fallback_ip.to_string()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
