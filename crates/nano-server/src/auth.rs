//! Device and administrator authentication.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::{PasswordHash, PasswordVerifier};
use argon2::Argon2;
use axum::http::HeaderMap;
use base64::Engine;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio_postgres::GenericClient;
use uuid::Uuid;

use crate::error::{AppError, AppResult};

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn new_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

pub fn constant_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

#[derive(Debug, Clone)]
pub struct Device {
    pub id: Uuid,
    pub code: String,
    pub bootstrap: bool,
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")
}

pub async fn authenticate_device(client: &impl GenericClient, headers: &HeaderMap) -> AppResult<Device> {
    let token = bearer(headers).ok_or_else(|| AppError::unauthorized("کلید دستگاه ارسال نشده است"))?;
    let row = client
        .query_opt(
            "UPDATE devices SET last_seen_at = now() WHERE token_hash = $1 AND revoked_at IS NULL RETURNING id, code, bootstrap",
            &[&hash_token(token)],
        )
        .await?;
    match row {
        Some(r) => Ok(Device { id: r.get(0), code: r.get(1), bootstrap: r.get(2) }),
        None => Err(AppError::unauthorized("این دستگاه ثبت نشده یا مسدود شده است. با مدیر تماس بگیرید.")),
    }
}

/// Verify an administrator's username and password against the central users table.
pub async fn verify_admin(client: &impl GenericClient, username: &str, password: &str) -> AppResult<Uuid> {
    let row = client
        .query_opt(
            "SELECT id, password_hash FROM users WHERE lower(username) = lower($1) AND role = 'admin' AND active AND NOT deleted",
            &[&username],
        )
        .await?;
    match row {
        Some(r) if verify_password(password, r.get::<_, &str>(1)) => Ok(r.get(0)),
        Some(_) => Err(AppError::unauthorized("نام کاربری یا رمز عبور مدیر نادرست است")),
        None => {
            // Equalise timing for unknown users.
            let _ = verify_password(password, "$argon2id$v=19$m=19456,t=2,p=1$YWFhYWFhYWFhYWFhYWFhYQ$Q2D0Rr0X1d0g6q2lB3Q0y8l9N8y4sF5kZ3cJ6hX5h2Q");
            Err(AppError::unauthorized("نام کاربری یا رمز عبور مدیر نادرست است"))
        }
    }
}

pub fn basic_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let v = headers.get("authorization")?.to_str().ok()?.strip_prefix("Basic ")?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(v).ok()?;
    let s = String::from_utf8(decoded).ok()?;
    let (u, p) = s.split_once(':')?;
    Some((u.to_string(), p.to_string()))
}

/// Simple fixed-window limiter for credential checks.
pub struct RateLimiter {
    hits: Mutex<HashMap<String, (u32, Instant)>>,
    pub max: u32,
    pub window: Duration,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self { hits: Mutex::new(HashMap::new()), max: 10, window: Duration::from_secs(300) }
    }
}

impl RateLimiter {
    pub fn check(&self, key: &str) -> AppResult<()> {
        let mut hits = self.hits.lock().unwrap();
        let now = Instant::now();
        hits.retain(|_, (_, t)| now.duration_since(*t) < self.window);
        let entry = hits.entry(key.to_string()).or_insert((0, now));
        entry.0 += 1;
        if entry.0 > self.max {
            return Err(AppError::too_many());
        }
        Ok(())
    }

    pub fn reset(&self, key: &str) {
        self.hits.lock().unwrap().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_blocks_after_max() {
        let l = RateLimiter { max: 2, ..Default::default() };
        assert!(l.check("a").is_ok());
        assert!(l.check("a").is_ok());
        assert!(l.check("a").is_err());
        assert!(l.check("b").is_ok());
        l.reset("a");
        assert!(l.check("a").is_ok());
    }

    #[test]
    fn token_hash_is_stable() {
        assert_eq!(hash_token("abc"), hash_token("abc"));
        assert_ne!(hash_token("abc"), hash_token("abd"));
        assert_eq!(new_token().len(), 64);
    }

    #[test]
    fn basic_auth_parsing() {
        let mut h = HeaderMap::new();
        h.insert("authorization", "Basic YWRtaW46c2VjcmV0OjE=".parse().unwrap());
        assert_eq!(basic_credentials(&h), Some(("admin".into(), "secret:1".into())));
    }
}
