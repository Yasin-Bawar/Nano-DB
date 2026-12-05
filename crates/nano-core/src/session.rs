//! In-memory login sessions with idle and absolute expiry.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nano_shared::Permission;

use crate::error::{ApiError, ApiResult};

pub const DEFAULT_IDLE_MINUTES: u64 = 15;
pub const ABSOLUTE_HOURS: u64 = 12;

/// Authenticated request context.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub user_id: String,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub permissions: Vec<Permission>,
    pub device_id: String,
}

impl Ctx {
    pub fn can(&self, p: Permission) -> bool {
        p == Permission::None || self.permissions.contains(&p)
    }

    pub fn require(&self, p: Permission) -> ApiResult<()> {
        if self.can(p) {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }

    /// Context used for automatic system work (setup, synchronization).
    pub fn system(device_id: &str) -> Ctx {
        Ctx {
            user_id: "system".into(),
            username: "system".into(),
            full_name: "System".into(),
            role: "admin".into(),
            permissions: Permission::ALL.to_vec(),
            device_id: device_id.into(),
        }
    }
}

struct Session {
    user_id: String,
    created: Instant,
    last_activity: Instant,
}

pub struct SessionManager {
    sessions: Mutex<HashMap<String, Session>>,
    idle: Mutex<Duration>,
    absolute: Duration,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new(Duration::from_secs(DEFAULT_IDLE_MINUTES * 60), Duration::from_secs(ABSOLUTE_HOURS * 3600))
    }
}

impl SessionManager {
    pub fn new(idle: Duration, absolute: Duration) -> Self {
        Self { sessions: Mutex::new(HashMap::new()), idle: Mutex::new(idle), absolute }
    }

    pub fn set_idle_timeout(&self, idle: Duration) {
        *self.idle.lock().unwrap() = idle;
    }

    pub fn idle_timeout(&self) -> Duration {
        *self.idle.lock().unwrap()
    }

    pub fn create(&self, user_id: &str) -> String {
        let token = crate::util::random_token(32);
        let now = Instant::now();
        let mut s = self.sessions.lock().unwrap();
        s.retain(|_, v| now.duration_since(v.created) < self.absolute);
        s.insert(token.clone(), Session { user_id: user_id.into(), created: now, last_activity: now });
        token
    }

    /// Validate the token and return the user id. When `touch` is true the
    /// idle timer is reset (any real user action does this).
    pub fn validate(&self, token: &str, touch: bool) -> ApiResult<String> {
        let idle = self.idle_timeout();
        let mut s = self.sessions.lock().unwrap();
        let now = Instant::now();
        let Some(sess) = s.get_mut(token) else {
            return Err(ApiError::unauthenticated());
        };
        if now.duration_since(sess.last_activity) > idle || now.duration_since(sess.created) > self.absolute {
            s.remove(token);
            return Err(ApiError::session_expired());
        }
        if touch {
            sess.last_activity = now;
        }
        Ok(sess.user_id.clone())
    }

    pub fn remaining_idle(&self, token: &str) -> Option<Duration> {
        let idle = self.idle_timeout();
        let s = self.sessions.lock().unwrap();
        s.get(token).map(|sess| idle.saturating_sub(Instant::now().duration_since(sess.last_activity)))
    }

    pub fn revoke(&self, token: &str) {
        self.sessions.lock().unwrap().remove(token);
    }

    pub fn revoke_user(&self, user_id: &str) {
        self.sessions.lock().unwrap().retain(|_, v| v.user_id != user_id);
    }

    pub fn revoke_all(&self) {
        self.sessions.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_expiry() {
        let m = SessionManager::new(Duration::from_millis(30), Duration::from_secs(60));
        let t = m.create("u1");
        assert_eq!(m.validate(&t, true).unwrap(), "u1");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(m.validate(&t, true).unwrap_err().code, "SESSION_EXPIRED");
        // Removed after expiry.
        assert_eq!(m.validate(&t, true).unwrap_err().code, "UNAUTHENTICATED");
    }

    #[test]
    fn non_touch_does_not_extend() {
        let m = SessionManager::new(Duration::from_millis(60), Duration::from_secs(60));
        let t = m.create("u1");
        std::thread::sleep(Duration::from_millis(35));
        m.validate(&t, false).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        assert!(m.validate(&t, false).is_err());
    }

    #[test]
    fn revoke_user_sessions() {
        let m = SessionManager::default();
        let a = m.create("u1");
        let b = m.create("u2");
        m.revoke_user("u1");
        assert!(m.validate(&a, true).is_err());
        assert!(m.validate(&b, true).is_ok());
    }
}
