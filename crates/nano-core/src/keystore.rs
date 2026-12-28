//! Secure storage for secrets (database key, device token).
//!
//! On Windows secrets live in the Windows Credential Manager (protected by
//! DPAPI for the current Windows user), so they never touch the application
//! folder in plain text. Other platforms are only used for development and
//! fall back to a permission-restricted file.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(windows)]
use crate::error::ApiError;
use crate::error::ApiResult;

pub const SERVICE: &str = "NANO Desktop";
pub const DB_KEY: &str = "database-key";
pub const DEVICE_TOKEN: &str = "device-token";

/// The backend's public API key, when it needs one in addition to this
/// computer's device token.
///
/// NANO Sales talks to its own service and has none, so this is absent there
/// and nothing changes. NANO Parts Manager talks to Supabase, which wants the
/// project's publishable key on every request; it is not a secret in the way
/// the other two are — row-level security is what protects the data — but it
/// is kept here so it never lands in the application folder in plain text.
pub const API_KEY: &str = "api-key";

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> ApiResult<Option<String>>;
    fn set(&self, name: &str, value: &str) -> ApiResult<()>;
    fn delete(&self, name: &str) -> ApiResult<()>;
}

/// In-memory store used by tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> ApiResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, value: &str) -> ApiResult<()> {
        self.0.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> ApiResult<()> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

/// Windows Credential Manager store.
#[cfg(windows)]
pub struct OsStore {
    /// Namespacing so several NANO profiles on one PC never share secrets.
    pub profile: String,
}

#[cfg(windows)]
impl OsStore {
    fn entry(&self, name: &str) -> ApiResult<keyring::Entry> {
        keyring::Entry::new(SERVICE, &format!("{}:{}", self.profile, name))
            .map_err(|e| ApiError::internal(format!("credential manager: {e}")))
    }
}

#[cfg(windows)]
impl SecretStore for OsStore {
    fn get(&self, name: &str) -> ApiResult<Option<String>> {
        match self.entry(name)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ApiError::internal(format!("credential manager: {e}"))),
        }
    }
    fn set(&self, name: &str, value: &str) -> ApiResult<()> {
        self.entry(name)?
            .set_password(value)
            .map_err(|e| ApiError::internal(format!("credential manager: {e}")))
    }
    fn delete(&self, name: &str) -> ApiResult<()> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(ApiError::internal(format!("credential manager: {e}"))),
        }
    }
}

/// Development fallback for non-Windows systems: one file per secret,
/// readable only by the current user.
pub struct FileStore {
    pub dir: PathBuf,
}

impl FileStore {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.secret"))
    }
}

impl SecretStore for FileStore {
    fn get(&self, name: &str) -> ApiResult<Option<String>> {
        match std::fs::read_to_string(self.path(name)) {
            Ok(v) => Ok(Some(v.trim().to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn set(&self, name: &str, value: &str) -> ApiResult<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.path(name);
        std::fs::write(&path, value)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
    fn delete(&self, name: &str) -> ApiResult<()> {
        match std::fs::remove_file(self.path(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// The platform's preferred secret store.
pub fn platform_store(_app_dir: &std::path::Path, profile: &str) -> Box<dyn SecretStore> {
    #[cfg(windows)]
    {
        Box::new(OsStore { profile: profile.to_string() })
    }
    #[cfg(not(windows))]
    {
        let _ = profile;
        log::warn!("using file based secret store (development only)");
        Box::new(FileStore { dir: _app_dir.join("secrets") })
    }
}
