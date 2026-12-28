//! Application API used by the user interface.
//!
//! The interface calls `Api::call(token, method, params)`. Every method other
//! than the few public ones requires a valid session, and every handler checks
//! the permission it needs, so authorization never depends on the UI hiding a
//! button.

mod accounting;
mod accounts;
mod attachments;
mod audit;
mod catalog;
mod expenses;
mod labels;
mod counts;
mod customers;
mod invoices;
mod repairs;
mod parts;
mod production;
mod purchasing;
mod parts_sales;
mod payments;
mod reports;
mod stock;
mod stock_reports;
mod transfers;
mod settings;
mod system;
mod users;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nano_shared::permissions::effective_permissions;
use nano_shared::Domain;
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
    /// Which application this core serves. Decides which half of the entity
    /// registry the local database materializes and synchronizes.
    pub domain: Domain,
    pub(crate) sync_lock: Mutex<()>,
    pub(crate) status: Mutex<SyncStatus>,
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
    ///
    /// `domain` names the application being served — `Domain::Sales` for NANO
    /// Sales, `Domain::Stock` for NANO Parts Manager. The two keep separate
    /// data directories and separate databases.
    pub fn open(data_dir: &Path, secrets: Arc<dyn SecretStore>, transport: TransportFactory, domain: Domain) -> ApiResult<Api> {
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
        let conn = db::open(&paths.db_path, &key, domain)?;
        Self::from_connection(conn, secrets, transport, Some(paths), domain)
    }

    /// In-memory instance for tests.
    pub fn open_memory(secrets: Arc<dyn SecretStore>, transport: TransportFactory, domain: Domain) -> ApiResult<Api> {
        let conn = db::open_memory(domain)?;
        Self::from_connection(conn, secrets, transport, None, domain)
    }

    fn from_connection(
        conn: Connection,
        secrets: Arc<dyn SecretStore>,
        transport: TransportFactory,
        paths: Option<AppPaths>,
        domain: Domain,
    ) -> ApiResult<Api> {
        let device_id = system::ensure_device(&conn)?;
        let api = Api {
            conn: Mutex::new(conn),
            sessions: SessionManager::default(),
            secrets,
            paths,
            transport,
            device_id,
            domain,
            sync_lock: Mutex::new(()),
            status: Mutex::new(SyncStatus::default()),
        };
        api.reload_session_timeout()?;
        // A shop that set NANO up before this build served the warehouse has
        // no storage locations, and every stock movement is refused until it
        // does. Set-up cannot fix that -- it already ran, years of invoices
        // ago -- so the places are put back here, on a database that has a
        // store. A database with no users yet is left alone: set-up writes
        // them, and a computer joining an existing shop receives them.
        let set_up = { system::users_exist(&api.conn.lock().unwrap())? };
        if api.domain.has(Domain::Stock) && set_up {
            let conn = api.conn.lock().unwrap();
            match catalog::repair_locations(&conn, &api.device_id) {
                Ok(0) => {}
                Ok(n) => log::info!("restored {n} missing storage location(s)"),
                // Worth reporting, never worth refusing to start: the shop can
                // still write invoices, and the places can be added by hand.
                Err(e) => log::warn!("could not restore the storage locations: {e}"),
            }
        }
        Ok(api)
    }

    /// Background synchronization (called by the desktop shell on a timer).
    /// Does nothing when this computer is not connected to a server yet.
    pub fn background_sync(&self) -> ApiResult<Option<Value>> {
        let registered = {
            let conn = self.conn.lock().unwrap();
            db::scalar_i64(&conn, "SELECT registered FROM device", &[])? == 1
        };
        if !registered {
            // The address is compiled into a release build and the first
            // computer on an empty database needs no password, so there is
            // nothing to ask and nobody to ask it of. Connect, then sync in
            // the same tick rather than making the shop wait for the next.
            //
            // Here and not in `open`, because this reaches across the network:
            // on a bad line a connection attempt can take half a minute, and
            // the window must not be held shut while it does.
            match system::auto_register(self) {
                Ok(false) => return Ok(None),
                Ok(true) => log::info!("connected to the online database"),
                Err(e) => {
                    // Recorded where the synchronization page shows it, not
                    // raised: a shop with no internet must keep writing
                    // invoices, and the next tick tries again.
                    self.note_sync_error(&e);
                    log::warn!("could not connect to the online database: {e}");
                    return Ok(None);
                }
            }
        }
        system::sync_now(self, None).map(Some)
    }

    /// Connect this computer to a named online database without asking
    /// anyone, on the same terms as the automatic path: only when the shop is
    /// set up here, this computer is not registered, and the database is
    /// still empty.
    ///
    /// A release build resolves the address for itself and never needs this.
    /// It is for the builds that have nothing compiled in -- the development
    /// bridge, and the tests, which is where the rule is checked.
    pub fn connect_online(&self, url: &str) -> ApiResult<bool> {
        system::auto_register_to(self, url)
    }

    /// Record a failure where `sync.status` reports it.
    fn note_sync_error(&self, e: &ApiError) {
        let mut st = self.status.lock().unwrap();
        st.online = Some(false);
        st.last_attempt_at = Some(crate::util::now_ts());
        st.last_error = Some(e.message.clone());
        st.last_error_code = Some(e.code.to_string());
    }

    /// Current synchronization status (same shape as `sync.status`).
    pub fn sync_status(&self) -> ApiResult<Value> {
        let conn = self.conn.lock().unwrap();
        system::sync_status(self, &conn)
    }

    /// The one secret the transport is handed.
    ///
    /// A backend that needs a public API key as well as this computer's device
    /// token gets them together as `key|token`; `SupabaseTransport` splits
    /// them. With no API key stored — which is every NANO Sales install — the
    /// device token travels alone and the behaviour is unchanged.
    pub(crate) fn transport_secret(&self, device_token: Option<&str>) -> ApiResult<Option<String>> {
        match self.secrets.get(crate::keystore::API_KEY)?.filter(|k| !k.is_empty()) {
            Some(key) => Ok(Some(format!("{key}|{}", device_token.unwrap_or_default()))),
            None => Ok(device_token.map(str::to_string)),
        }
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
        // A method belonging to the other application does not exist here. The
        // dispatch table below holds both applications' methods, but the
        // tables they read are only created for one, so without this guard a
        // sales method reached from the warehouse would fail deep in SQLite
        // with an opaque internal error instead of a clean "no such method".
        if !method_domain(method).belongs_to(self.domain) {
            return Err(ApiError::not_found(format!("عملیات ناشناخته: {method}")));
        }

        // Methods that perform network I/O manage the database lock themselves.
        match method {
            "setup.join_store" => return system::join_store(self, params),
            // Here with the other network calls, and before authentication:
            // nobody is logged in yet, and the credentials in the call are
            // themselves what the online database checks.
            "setup.join_with_login" => return system::join_with_login(self, params),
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
            "setup.create_store" => return system::create_store(self, &conn, params),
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
            "permissions.catalog" => users::catalog(self.domain),

            // Card readers. Reading a card needs no permission -- it is the
            // same act as typing a number a customer handed over, and the
            // counter clerk who may look an invoice up may scan for it.
            "nfc.readers" => crate::nfc::readers().map(|r| {
                let chosen: Option<String> = conn.query_row("SELECT nfc_reader FROM device", [], |r| r.get(0)).unwrap_or(None);
                json!({ "readers": r, "chosen": chosen.unwrap_or_default() })
            }),
            "nfc.read" => {
                ctx.require(nano_shared::Permission::SalesView)?;
                let chosen: Option<String> = conn.query_row("SELECT nfc_reader FROM device", [], |r| r.get(0))?;
                crate::nfc::read(chosen.as_deref().filter(|s| !s.trim().is_empty()))
                    .map(|uid| json!({ "uid": uid }))
            }
            // On the device row, never in settings: which reader is plugged
            // into this computer is a fact about this computer. A shop's
            // settings are one shop-wide set that every computer shares, so a
            // reader kept there would be overwritten by whichever counter
            // chose last, and the two would fight forever.
            "nfc.choose" => {
                ctx.require(nano_shared::Permission::SettingsManage)?;
                let name = params.get("reader").and_then(Value::as_str).unwrap_or("").trim().to_string();
                conn.execute("UPDATE device SET nfc_reader = ?1", [&name])?;
                Ok(json!({ "ok": true }))
            }
            "settings.get" => settings::get_all(conn, self.domain),
            "settings.save" => settings::save(self, conn, &ctx, params),

            "customers.list" => customers::list(conn, &ctx, self.domain, params),
            "customers.get" => customers::get(conn, &ctx, self.domain, params),
            "customers.save" => customers::save(conn, &ctx, params),
            "customers.delete" => customers::delete(conn, &ctx, self.domain, params),

            // One invoice is one sale: the motorcycle, its battery, the money
            // taken, and the warranty and free tune-up windows.
            "invoices.list" => invoices::list(conn, &ctx, params),
            "invoices.get" => invoices::get(conn, &ctx, params),
            "invoices.lookup" => invoices::lookup(conn, &ctx, params),
            "invoices.create" => invoices::create(conn, &ctx, params),
            "invoices.update" => invoices::update(conn, &ctx, params),
            "invoices.void" => invoices::void(conn, &ctx, params),
            "invoices.transfer" => invoices::transfer(conn, &ctx, params),
            "invoices.add_visit" => invoices::add_visit(conn, &ctx, params),
            "invoices.update_visit" => invoices::update_visit(conn, &ctx, params),
            "invoices.delete_visit" => invoices::delete_visit(conn, &ctx, params),

            // Machines left at the shop to be mended, battery or motorcycle.
            "repairs.list" => repairs::list(conn, &ctx, params),
            "repairs.get" => repairs::get(conn, &ctx, params),
            "repairs.save" => repairs::save(conn, &ctx, params),
            "repairs.delete" => repairs::delete(conn, &ctx, params),
            "repairs.add_problem" => repairs::add_problem(conn, &ctx, params),
            "repairs.delete_problem" => repairs::delete_problem(conn, &ctx, params),
            "repairs.set_problem_fixed" => repairs::set_problem_fixed(conn, &ctx, params),
            "repairs.set_status" => repairs::set_status(conn, &ctx, params),

            "attachments.put" => attachments::put(conn, &ctx, params),
            "attachments.list" => attachments::list(conn, &ctx, params),
            "attachments.get" => attachments::get(conn, &ctx, params),
            "attachments.delete" => attachments::delete(conn, &ctx, params),

            "reports.dashboard" => reports::dashboard(self, conn, &ctx),
            "reports.invoices" => reports::invoices(conn, &ctx, params),
            "reports.windows" => reports::windows(conn, &ctx, params),

            // ------------------------------------- NANO Parts Manager
            "parts.list" => parts::list(conn, &ctx, params),
            "parts.get" => parts::get(conn, &ctx, params),
            "parts.lookup" => parts::lookup(conn, &ctx, params),
            "parts.models" => parts::models(conn, &ctx, params),
            "parts.labels" => labels::labels(conn, &ctx, params),
            "parts.save" => parts::save(conn, &ctx, params),
            "parts.delete" => parts::delete(conn, &ctx, params),
            "parts.save_barcode" => parts::save_barcode(conn, &ctx, params),
            "parts.delete_barcode" => parts::delete_barcode(conn, &ctx, params),

            "categories.list" => catalog::categories(conn, &ctx),
            "categories.save" => catalog::save_category(conn, &ctx, params),
            "categories.delete" => catalog::delete_category(conn, &ctx, params),
            "brands.list" => catalog::brands(conn, &ctx),
            "brands.save" => catalog::save_brand(conn, &ctx, params),
            "brands.delete" => catalog::delete_brand(conn, &ctx, params),
            "locations.list" => catalog::locations(conn, &ctx),
            "locations.save" => catalog::save_location(conn, &ctx, params),

            "stock.balances" => stock::balances(conn, &ctx, params),
            "stock.movements" => stock::movements(conn, &ctx, params),
            "stock.docs" => stock::docs(conn, &ctx, params),
            "stock.doc" => stock::doc(conn, &ctx, params),
            "stock.workers" => stock::workers(conn, &ctx),
            "stock.receive" => stock::receive(conn, &ctx, params),
            "stock.dispatch" => stock::dispatch(conn, &ctx, params),
            "stock.return" => stock::return_to_warehouse(conn, &ctx, params),
            "stock.adjust" => stock::adjust(conn, &ctx, params),

            "suppliers.list" => purchasing::suppliers(conn, &ctx, params),
            "suppliers.save" => purchasing::save_supplier(conn, &ctx, params),
            "suppliers.delete" => purchasing::delete_supplier(conn, &ctx, params),

            "purchases.list" => purchasing::purchases(conn, &ctx, params),
            "purchases.get" => purchasing::purchase(conn, &ctx, params),
            "purchases.save" => purchasing::save_purchase(conn, &ctx, params),
            "purchases.receive" => purchasing::receive_purchase(conn, &ctx, params),
            "purchases.return" => purchasing::return_purchase(conn, &ctx, params),

            "counts.list" => counts::list(conn, &ctx, params),
            "counts.get" => counts::get(conn, &ctx, params),
            "counts.create" => counts::create(conn, &ctx, params),
            "counts.save_item" => counts::save_item(conn, &ctx, params),
            "counts.delete_item" => counts::delete_item(conn, &ctx, params),
            "counts.post" => counts::post(conn, &ctx, params),
            "counts.cancel" => counts::cancel(conn, &ctx, params),

            "production.record" => production::record(conn, &ctx, params),
            "production.today" => production::today(conn, &ctx),
            "production.list" => production::list(conn, &ctx, params),
            "production.consumption" => production::consumption(conn, &ctx, params),

            "transfers.list" => transfers::list(conn, &ctx, params),
            "transfers.get" => transfers::get(conn, &ctx, params),
            "transfers.create" => transfers::create(conn, &ctx, params),
            "transfers.approve" => transfers::approve(conn, &ctx, params),
            "transfers.reject" => transfers::reject(conn, &ctx, params),
            "transfers.cancel" => transfers::cancel(conn, &ctx, params),
            "transfers.post" => transfers::post(conn, &ctx, params),

            "parts_sales.list" => parts_sales::list(conn, &ctx, params),
            "parts_sales.get" => parts_sales::get(conn, &ctx, params),
            "parts_sales.create" => parts_sales::create(conn, &ctx, params),
            "parts_sales.report" => parts_sales::report(conn, &ctx, params),

            "expenses.list" | "expenses.save" | "expenses.delete" | "expenses.monthly" => {
                expenses::dispatch(conn, &ctx, method, params)
            }
            "payments.create" | "payments.reverse" | "payments.list" | "payments.get" => {
                payments::dispatch(conn, &ctx, method, params)
            }
            "accounts.customer" | "accounts.supplier" | "accounts.receivables" | "accounts.payables"
            | "accounts.owing" => accounts::dispatch(conn, &ctx, method, params),
            "accounting.profit" | "accounting.daily" | "accounting.monthly" => {
                accounting::dispatch(conn, &ctx, method, params)
            }

            "stock_reports.dashboard" => stock_reports::dashboard(conn, &ctx),
            "stock_reports.valuation" => stock_reports::valuation(conn, &ctx, params),
            "stock_reports.by_worker" => stock_reports::by_worker(conn, &ctx, params),
            "stock_reports.movements" => stock_reports::movement_summary(conn, &ctx, params),

            "audit.list" => audit::list(conn, &ctx, params),

            "sync.status" => system::sync_status(self, conn),
            "sync.queue" => system::sync_queue(conn, &ctx),
            "sync.conflicts" => system::conflicts(conn, &ctx, params),
            "sync.resolve" => system::resolve(conn, &ctx, params),
            "sync.resolve_all" => system::resolve_all(conn, &ctx, params),

            "backup.create" => crate::backup::create(self, conn, &ctx, params),
            "backup.list" => crate::backup::list(self, &ctx),
            "backup.info" => crate::backup::info(self, conn, &ctx),

            _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
        }
    }
}

/// Which application a method belongs to, from its prefix.
///
/// Anything not named here is `Shared` — accounts, settings, attachments, the
/// audit log, synchronization, backups and set-up all work the same in both
/// applications. A new method group must be added here, or it is reachable
/// from both applications and fails on a missing table in one of them;
/// `tests/stock.rs::neither_application_can_call_the_others_methods` is the
/// guard.
fn method_domain(method: &str) -> Domain {
    let group = method.split_once('.').map_or(method, |(g, _)| g);
    // A group named after an entity takes the entity's domain, so adding an
    // entity classifies its methods at the same time.
    if let Some(def) = nano_shared::entity(group) {
        return def.domain;
    }
    match group {
        // Sales reports; the warehouse has `stock_reports`.
        //
        // `repairs` is here because the entities are `repair_jobs` and
        // `repair_problems`, so the registry lookup above does not match the
        // method group's name. Without it the warehouse reached the repair
        // bench's code and failed deep in SQLite on a missing table.
        "reports" | "repairs" => Domain::Sales,
        // Groups that are not entity names: the stock ledger is written
        // through documents, and a count posts corrections.
        "stock" | "stock_reports" | "counts" | "production" | "transfers" | "parts_sales"
        // The money side of the parts business. `accounts` reads customers,
        // which is shared, but a customer statement is built from parts sales
        // the motorcycle application has no table for.
        | "accounts" | "accounting" => Domain::Stock,
        _ => Domain::Shared,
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
    /// What was actually typed or scanned, before it was turned into a LIKE
    /// pattern. A card number has to be stripped of its separators, which
    /// cannot be done once the wildcards are on.
    pub fn q_raw(&self) -> &str {
        self.q.as_deref().unwrap_or("")
    }
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(200).clamp(1, 2000)
    }
    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entity in the registry has a method group named after it, so the
    /// two classifications cannot drift apart: an entity the warehouse owns
    /// must not have methods the sales application can reach.
    #[test]
    fn every_entity_group_is_classified_like_the_entity() {
        for def in nano_shared::ENTITIES {
            let group = format!("{}.list", def.name);
            assert_eq!(
                method_domain(&group),
                def.domain,
                "`{group}` is classified as {:?} but the entity is {:?}",
                method_domain(&group),
                def.domain,
            );
        }
    }

    /// Method groups that are **not** named after an entity, which the lookup
    /// above therefore cannot classify.
    ///
    /// These are the dangerous ones: forget one and it silently falls through
    /// to `Shared`, so the other application reaches code for tables its
    /// database has never had and fails deep in SQLite with an opaque internal
    /// error instead of a plain "no such operation". `repairs` was exactly that
    /// — its entities are `repair_jobs` and `repair_problems`.
    #[test]
    fn every_group_that_is_not_an_entity_name_is_classified_by_hand() {
        for (group, domain) in [
            ("reports", Domain::Sales),
            ("repairs", Domain::Sales),
            ("stock", Domain::Stock),
            ("stock_reports", Domain::Stock),
            ("counts", Domain::Stock),
            ("production", Domain::Stock),
            ("transfers", Domain::Stock),
            ("parts_sales", Domain::Stock),
            ("accounts", Domain::Stock),
            ("accounting", Domain::Stock),
        ] {
            assert!(
                nano_shared::entity(group).is_none(),
                "`{group}` is an entity name now, so remove its hand-written arm"
            );
            assert_eq!(method_domain(&format!("{group}.list")), domain, "{group}");
        }
    }

    #[test]
    fn shared_methods_reach_both_applications() {
        for m in ["app.status", "auth.login", "settings.get", "sync.run", "backup.create", "audit.list", "users.list"] {
            assert_eq!(method_domain(m), Domain::Shared, "{m}");
            assert!(method_domain(m).belongs_to(Domain::Sales));
            assert!(method_domain(m).belongs_to(Domain::Stock));
        }
    }
}
