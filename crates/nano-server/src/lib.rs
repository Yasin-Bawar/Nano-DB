//! NANO central server.
//!
//! A small REST API in front of PostgreSQL:
//!
//! * `GET  /api/v1/health`             – connectivity check (public)
//! * `POST /api/v1/devices/register`   – register a computer (bootstrap token or admin credentials)
//! * `POST /api/v1/sync/push`          – upload change groups (device token)
//! * `GET  /api/v1/sync/pull`          – download changes after a cursor (device token)
//! * `GET  /api/v1/admin/devices`      – list devices (admin, HTTP Basic)
//! * `POST /api/v1/admin/devices/{id}/revoke` – revoke a device (admin, HTTP Basic)
//!
//! Deploy behind an HTTPS reverse proxy (see docs). Passwords are verified
//! with Argon2id; device tokens are stored as SHA-256 hashes only.

pub mod apply;
pub mod auth;
pub mod db;
pub mod error;
pub mod routes;

use std::sync::Arc;

pub use routes::router;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    /// One-time token that allows the very first computer to register while
    /// the server has no users yet.
    pub bootstrap_token: Option<String>,
}

/// Read `KEY=value` lines from a file into the process environment.
///
/// Only keys that are not already set are filled in, so a real environment
/// variable — the way a service manager or a container passes secrets — always
/// beats the file. Returns the path if one was read.
///
/// Deliberately small: no interpolation, no `export` prefixes, no multi-line
/// values. A database URL and a token do not need them, and a half-understood
/// dotenv dialect is worse than an obvious one.
pub fn load_env_file() -> Option<String> {
    let path = std::env::var("NANO_ENV_FILE").unwrap_or_else(|_| ".env".into());
    let text = std::fs::read_to_string(&path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().trim_start_matches("export ").trim();
        if key.is_empty() {
            continue;
        }
        // Strip one layer of matching quotes, so a password with a `#` in it
        // can be written plainly.
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
        }
    }
    Some(path)
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required".to_string())?;
        let bootstrap_token = std::env::var("NANO_BOOTSTRAP_TOKEN").ok().filter(|s| s.len() >= 16);
        Ok(Self {
            database_url,
            bind: std::env::var("NANO_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into()),
            bootstrap_token,
        })
    }
}

pub struct AppState {
    pub pool: deadpool_postgres::Pool,
    pub config: Config,
    pub limiter: auth::RateLimiter,
}

pub type SharedState = Arc<AppState>;

pub async fn build_state(config: Config) -> Result<SharedState, String> {
    let pool = db::pool(&config.database_url)?;
    db::migrate(&pool).await.map_err(|e| format!("migration failed: {e}"))?;
    Ok(Arc::new(AppState { pool, config, limiter: auth::RateLimiter::default() }))
}
