//! Application API used by the user interface.
//!
//! The interface calls `Api::call(token, method, params)`. Every method other
//! than the few public ones requires a valid session, and every handler checks
//! the permission it needs, so authorization never depends on the UI hiding a
//! button.

mod audit;
mod customers;
mod inventory;
mod payments;
mod reports;
mod sales;
mod service;
mod settings;
mod system;
mod users;
mod warranties;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use nano_shared::permissions::effective_permissions;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::keystore::{SecretStore, DB_KEY};
use crate::session::{Ctx, SessionManager};
use crate::sync::TransportFactory;

pub use system::SyncStatus;

pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub backups_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            db_path: data_dir.join("nano.db"),
            backups_dir: data_dir.join("backups"),
        }
    }
}

pub struct Api {
    pub conn: Mutex<Connection>,
    pub sessions: SessionManager,
    pub secrets: Arc<dyn SecretStore>,
    pub paths: Option<AppPaths>,
    pub transport: TransportFactory,
    pub device_id: String,
    pub(crate) sync_lock: Mutex<()>,
    pub(crate) status: Mutex<SyncStatus>,
    /// Set when local changes (or a realtime message) ask for a
    /// synchronization; the background worker waits on it.
    wake: (Mutex<bool>, Condvar),
    /// Connection state of the realtime listener, if one is running.
    realtime: Mutex<Option<Arc<AtomicBool>>>,
}

/// Deserialize method parameters.
pub(crate) fn p<T: DeserializeOwned>(params: Value) -> ApiResult<T> {
    let params = if params.is_null() { json!({}) } else { params };
    serde_json::from_value(params).map_err(|e| ApiError::bad_request(format!("پارامترهای نامعتبر: {e}")))
}

#[derive(serde::Deserialize)]
pub(crate) struct IdParam {
    pub id: String,
}

impl Api {
    /// Open the application database stored in `data_dir`.
    pub fn open(data_dir: &Path, secrets: Arc<dyn SecretStore>, transport: TransportFactory) -> ApiResult<Api> {
        let paths = AppPaths::new(data_dir);
        std::fs::create_dir_all(&paths.data_dir)?;
        std::fs::create_dir_all(&paths.backups_dir)?;
        let key = match secrets.get(DB_KEY)? {
            Some(k) => k,
            None if paths.db_path.exists() => {
                return Err(ApiError::new(
                    "DB_KEY_MISSING",
                    "کلید رمزگذاری پایگاه داده در این کمپیوتر پیدا نشد. از نسخه پشتیبان بازیابی کنید یا اطلاعات را از سرور دریافت کنید.",
                ))
            }
            None => {
                let k = crate::util::random_token(32);
                secrets.set(DB_KEY, &k)?;
                k
            }
        };
        let conn = db::open(&paths.db_path, &key)?;
        Self::from_connection(conn, secrets, transport, Some(paths))
    }

    /// In-memory instance for tests.
    pub fn open_memory(secrets: Arc<dyn SecretStore>, transport: TransportFactory) -> ApiResult<Api> {
        let conn = db::open_memory()?;
        Self::from_connection(conn, secrets, transport, None)
    }

    fn from_connection(conn: Connection, secrets: Arc<dyn SecretStore>, transport: TransportFactory, paths: Option<AppPaths>) -> ApiResult<Api> {
        let device_id = system::ensure_device(&conn)?;
        let api = Api {
            conn: Mutex::new(conn),
            sessions: SessionManager::default(),
            secrets,
            paths,
            transport,
            device_id,
            sync_lock: Mutex::new(()),
            status: Mutex::new(SyncStatus::default()),
            wake: (Mutex::new(false), Condvar::new()),
            realtime: Mutex::new(None),
        };
        api.reload_session_timeout()?;
        Ok(api)
    }

    /// Ask the background worker to synchronize soon.
    pub fn request_sync(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }

    /// Wait until a synchronization is requested or `timeout` passes.
    /// Returns whether one was requested (and clears the request).
    pub fn wait_for_sync_request(&self, timeout: Duration) -> bool {
        let guard = self.wake.0.lock().unwrap();
        let (mut guard, _) = self.wake.1.wait_timeout_while(guard, timeout, |requested| !*requested).unwrap();
        std::mem::replace(&mut *guard, false)
    }

    /// The realtime channel of this computer's shop, once it is connected to
    /// the online database and has downloaded the shop's details.
    pub fn realtime_target(&self) -> ApiResult<Option<crate::realtime::Target>> {
        let conn = self.conn.lock().unwrap();
        if db::scalar_i64(&conn, "SELECT registered FROM device", &[])? != 1 {
            return Ok(None);
        }
        let (Some(ep), Some(topic)) = (system::endpoint(&conn)?, db::meta_get(&conn, "realtime_topic")?) else {
            return Ok(None);
        };
        Ok(crate::realtime::Target::for_shop(&ep, &topic))
    }

    /// Report the realtime listener's connection flag in the status.
    pub fn set_realtime_flag(&self, flag: Option<Arc<AtomicBool>>) {
        *self.realtime.lock().unwrap() = flag;
    }

    pub(crate) fn realtime_connected(&self) -> Option<bool> {
        self.realtime.lock().unwrap().as_ref().map(|f| f.load(Ordering::SeqCst))
    }

    fn outbox_mark(&self) -> i64 {
        let conn = self.conn.lock().unwrap();
        db::scalar_i64(&conn, "SELECT coalesce(max(seq), 0) FROM sync_outbox", &[]).unwrap_or(0)
    }

    /// Background synchronization (called by the desktop shell on a timer).
    /// Does nothing when this computer is not connected to a server yet.
    pub fn background_sync(&self) -> ApiResult<Option<Value>> {
        let registered = {
            let conn = self.conn.lock().unwrap();
            db::scalar_i64(&conn, "SELECT registered FROM device", &[])? == 1
        };
        if !registered {
            return Ok(None);
        }
        system::sync_now(self, None).map(Some)
    }

    /// Current synchronization status (same shape as `sync.status`).
    pub fn sync_status(&self) -> ApiResult<Value> {
        let conn = self.conn.lock().unwrap();
        system::sync_status(self, &conn)
    }

    pub fn reload_session_timeout(&self) -> ApiResult<()> {
        let conn = self.conn.lock().unwrap();
        self.apply_session_timeout(&conn)
    }

    pub(crate) fn apply_session_timeout(&self, conn: &Connection) -> ApiResult<()> {
        let minutes = settings::get_setting(conn, "session_timeout_minutes")?
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|m| (1..=480).contains(m))
            .unwrap_or(crate::session::DEFAULT_IDLE_MINUTES);
        self.sessions.set_idle_timeout(Duration::from_secs(minutes * 60));
        Ok(())
    }

    /// Resolve a session token into a request context. The user row is read
    /// on every call so deactivation or permission changes (including those
    /// received from another computer) take effect immediately.
    pub fn context(&self, conn: &Connection, token: Option<&str>, touch: bool) -> ApiResult<Ctx> {
        let token = token.ok_or_else(ApiError::unauthenticated)?;
        let user_id = self.sessions.validate(token, touch)?;
        let user = db::query_one(
            conn,
            "SELECT id, username, full_name, role, permissions, active, deleted FROM users WHERE id = ?1",
            &[user_id.clone().into()],
            None,
        )?;
        let Some(u) = user else {
            self.sessions.revoke(token);
            return Err(ApiError::unauthenticated());
        };
        if u["active"] != json!(true) || u["deleted"] == json!(true) {
            self.sessions.revoke_user(&user_id);
            return Err(ApiError::new("ACCOUNT_DISABLED", "حساب کاربری شما غیرفعال شده است"));
        }
        let role = u["role"].as_str().unwrap_or_default().to_string();
        Ok(Ctx {
            user_id,
            username: u["username"].as_str().unwrap_or_default().into(),
            full_name: u["full_name"].as_str().unwrap_or_default().into(),
            permissions: effective_permissions(&role, u["permissions"].as_str()),
            role,
            device_id: self.device_id.clone(),
        })
    }

    /// Single entry point used by the user interface.
    pub fn call(&self, token: Option<&str>, method: &str, params: Value) -> ApiResult<Value> {
        let before = self.outbox_mark();
        let result = self.dispatch(token, method, params);
        // New local changes are uploaded right away when online.
        if self.outbox_mark() > before {
            self.request_sync();
        }
        result
    }

    fn dispatch(&self, token: Option<&str>, method: &str, params: Value) -> ApiResult<Value> {
        // Methods that perform network I/O manage the database lock themselves.
        match method {
            "setup.join_store" => return system::join_store(self, params),
            "setup.create_store" => return system::create_store(self, params),
            "setup.list_shops" => return system::list_shops(self, params),
            "device.register" => {
                let ctx = { let c = self.conn.lock().unwrap(); self.context(&c, token, true)? };
                return system::register_device(self, &ctx, params);
            }
            "sync.run" => {
                let ctx = { let c = self.conn.lock().unwrap(); self.context(&c, token, true)? };
                return system::sync_now(self, Some(&ctx));
            }
            "sync.recover_server_restore" => {
                let ctx = { let c = self.conn.lock().unwrap(); self.context(&c, token, true)? };
                return system::recover_server_restore(self, &ctx);
            }
            "backup.restore" => {
                let ctx = { let c = self.conn.lock().unwrap(); self.context(&c, token, true)? };
                return crate::backup::restore(self, &ctx, params);
            }
            _ => {}
        }

        let conn = self.conn.lock().unwrap();
        // Public methods.
        match method {
            "app.status" => return system::app_status(self, &conn),
            "auth.login" => return users::login(self, &conn, params),
            _ => {}
        }

        let touch = method != "auth.check";
        let ctx = self.context(&conn, token, touch)?;
        let conn: &Connection = &conn;
        match method {
            "auth.check" => users::check(self, &ctx, token.unwrap_or_default()),
            "auth.me" => users::me(&ctx),
            "auth.logout" => users::logout(self, conn, &ctx, token.unwrap_or_default()),
            "auth.change_password" => users::change_password(conn, &ctx, params),

            "users.list" => users::list(conn, &ctx),
            "users.save" => users::save(self, conn, &ctx, params),
            "users.reset_password" => users::reset_password(self, conn, &ctx, params),
            "permissions.catalog" => users::catalog(),

            "settings.get" => settings::get_all(conn),
            "settings.save" => settings::save(self, conn, &ctx, params),

            "customers.list" => customers::list(conn, &ctx, params),
            "customers.get" => customers::get(conn, &ctx, params),
            "customers.save" => customers::save(conn, &ctx, params),
            "customers.delete" => customers::delete(conn, &ctx, params),

            "bicycles.list" => inventory::bicycles_list(conn, &ctx, params),
            "bicycles.get" => inventory::bicycles_get(conn, &ctx, params),
            "bicycles.save" => inventory::bicycles_save(conn, &ctx, params),
            "batteries.list" => inventory::batteries_list(conn, &ctx, params),
            "batteries.get" => inventory::batteries_get(conn, &ctx, params),
            "batteries.save" => inventory::batteries_save(conn, &ctx, params),
            "products.list" => inventory::products_list(conn, &ctx, params),
            "products.save" => inventory::products_save(conn, &ctx, params),
            "products.adjust_stock" => inventory::adjust_stock(conn, &ctx, params),
            "products.movements" => inventory::movements(conn, &ctx, params),
            "items.search_sellable" => inventory::search_sellable(conn, &ctx, params),

            "sales.list" => sales::list(conn, &ctx, params),
            "sales.get" => sales::get(conn, &ctx, params),
            "sales.create" => sales::create(conn, &ctx, params),
            "sales.void" => sales::void(conn, &ctx, params),

            "payments.list" => payments::list(conn, &ctx, params),
            "payments.create" => payments::create(conn, &ctx, params),
            "payments.void" => payments::void(conn, &ctx, params),

            "warranties.list" => warranties::list(conn, &ctx, params),
            "warranties.get" => warranties::get(conn, &ctx, params),
            "warranties.lookup" => warranties::lookup(conn, &ctx, params),
            "warranties.void" => warranties::void(conn, &ctx, params),

            "service.list" => service::list(conn, &ctx, params),
            "service.get" => service::get(conn, &ctx, params),
            "service.save" => service::save(conn, &ctx, params),
            "service.technicians" => service::technicians(conn, &ctx),
            "service.customer_items" => service::customer_items(conn, &ctx, params),

            "reports.dashboard" => reports::dashboard(self, conn, &ctx),
            "reports.sales" => reports::sales(conn, &ctx, params),
            "reports.receivables" => reports::receivables(conn, &ctx),
            "reports.inventory" => reports::inventory(conn, &ctx),
            "reports.warranties" => reports::warranties(conn, &ctx, params),
            "reports.service" => reports::service(conn, &ctx, params),

            "audit.list" => audit::list(conn, &ctx, params),

            "sync.status" => system::sync_status(self, conn),
            "sync.queue" => system::sync_queue(conn, &ctx),
            "sync.conflicts" => system::conflicts(conn, &ctx, params),
            "sync.resolve" => system::resolve(conn, &ctx, params),

            "backup.create" => crate::backup::create(self, conn, &ctx, params),
            "backup.list" => crate::backup::list(self, &ctx),
            "backup.info" => crate::backup::info(self, conn, &ctx),

            _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
        }
    }
}

/// Common list/search parameters.
#[derive(serde::Deserialize, Default)]
pub(crate) struct ListParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
}

impl ListParams {
    pub fn q(&self) -> String {
        crate::util::like_pattern(self.q.as_deref().unwrap_or(""))
    }
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(200).clamp(1, 2000)
    }
    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
    }
    pub fn status(&self) -> String {
        self.status.clone().unwrap_or_default()
    }
    pub fn from(&self) -> String {
        self.from.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "0000-01-01".into())
    }
    pub fn to(&self) -> String {
        self.to.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "9999-12-31".into())
    }
}

/// Next document number for this computer, e.g. `INV-D01-00042`.
pub(crate) fn next_doc_no(tx: &rusqlite::Transaction<'_>, prefix: &str) -> ApiResult<String> {
    let code: String = tx.query_row("SELECT code FROM device", [], |r| r.get(0))?;
    let n = db::next_counter(tx, prefix)?;
    Ok(format!("{prefix}-{code}-{n:05}"))
}

/// Normalise all string fields of a JSON object (Persian characters, digits, spaces).
pub(crate) fn normalize_fields(m: &mut serde_json::Map<String, Value>, skip: &[&str]) {
    for (k, v) in m.iter_mut() {
        if skip.contains(&k.as_str()) {
            continue;
        }
        if let Value::String(s) = v {
            let multiline = matches!(k.as_str(), "notes" | "address" | "problem" | "diagnosis" | "work_done" | "terms");
            let n = if multiline { crate::util::normalize_chars(s) } else { crate::util::normalize_text(s) };
            *v = if n.is_empty() { Value::Null } else { Value::String(n) };
        }
    }
}

/// Take an object parameter (`row`) from the request.
pub(crate) fn row_param(params: &Value) -> ApiResult<serde_json::Map<String, Value>> {
    params
        .get("row")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| ApiError::bad_request("row الزامی است"))
}

/// Keep only the listed keys.
pub(crate) fn pick(m: &serde_json::Map<String, Value>, keys: &[&str]) -> serde_json::Map<String, Value> {
    keys.iter().filter_map(|k| m.get(*k).map(|v| (k.to_string(), v.clone()))).collect()
}

pub(crate) fn p_pub<T: DeserializeOwned>(params: Value) -> ApiResult<T> {
    p(params)
}

pub(crate) fn ensure_device_pub(conn: &Connection) -> ApiResult<String> {
    system::ensure_device(conn)
}
