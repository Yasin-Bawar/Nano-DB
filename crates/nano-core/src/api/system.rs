//! Device identity, first-run setup, registration with the cloud server and
//! synchronization control.

use nano_shared::sync::RegisterRequest;
use nano_shared::Permission;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{p, settings, Api};
use crate::auth::{check_password_policy, hash_password};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::keystore::{API_KEY, DEVICE_TOKEN};
use crate::session::Ctx;
use crate::sync::{self, normalize_server_url};
use crate::util::{new_id, now_ts};
use crate::writer::Writer;

#[derive(Debug, Default, Clone, Serialize)]
pub struct SyncStatus {
    pub online: Option<bool>,
    pub running: bool,
    pub last_attempt_at: Option<String>,
    pub last_error: Option<String>,
    pub last_error_code: Option<String>,
}

pub fn ensure_device(conn: &Connection) -> ApiResult<String> {
    let id: Option<String> = conn.query_row("SELECT id FROM device WHERE singleton = 1", [], |r| r.get(0)).optional()?;
    if let Some(id) = id {
        return Ok(id);
    }
    let id = new_id();
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "NANO-PC".into());
    conn.execute(
        "INSERT INTO device(singleton, id, name, code, registered, created_at) VALUES (1, ?1, ?2, 'D01', 0, ?3)",
        params![id, name, now_ts()],
    )?;
    Ok(id)
}

pub fn device_info(conn: &Connection) -> ApiResult<Value> {
    Ok(db::query_one(conn, "SELECT id, name, code, registered, server_url, created_at FROM device", &[], None)?
        .map(|mut v| {
            v["registered"] = json!(v["registered"] == json!(1));
            // Whether the online database is compiled in. The synchronization
            // page uses this to stop asking for an address: in a release build
            // there is nothing for the shop to decide, and a field that cannot
            // change anything is worse than no field.
            v["server_built_in"] = json!(crate::pg::builtin_database_url().is_some());
            v
        })
        .unwrap_or(Value::Null))
}

pub(super) fn users_exist(conn: &Connection) -> ApiResult<bool> {
    Ok(db::scalar_i64(conn, "SELECT count(*) FROM users WHERE deleted = 0", &[])? > 0)
}

pub fn app_status(_api: &Api, conn: &Connection) -> ApiResult<Value> {
    Ok(json!({
        "initialized": users_exist(conn)?,
        // Whether this build knows where the one shop is. A release carries
        // the address; a development build does not, and still asks for one.
        "online_built_in": crate::pg::builtin_database_url().is_some(),
        "device": device_info(conn)?,
        "store_name": settings::get_setting(conn, "store_name")?.unwrap_or_else(|| "NANO".into()),
        "version": env!("CARGO_PKG_VERSION"),
        "schema_version": db::schema_version(conn)?,
    }))
}

#[derive(Deserialize)]
struct CreateStore {
    store_name: String,
    #[serde(default)]
    store_phone: String,
    #[serde(default)]
    store_address: String,
    device_name: String,
    admin_username: String,
    admin_full_name: String,
    admin_password: String,
}

/// First run on the first computer: create the administrator and store
/// settings locally. The data is queued for upload once the computer is
/// connected to the cloud server.
pub fn create_store(api: &Api, conn: &Connection, params: Value) -> ApiResult<Value> {
    let a: CreateStore = p(params)?;
    if users_exist(conn)? {
        return Err(ApiError::business("فروشگاه قبلاً راه‌اندازی شده است"));
    }
    check_password_policy(&a.admin_password)?;
    let ctx = Ctx::system(&api.device_id);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, &ctx);
    let mut user = Map::new();
    user.insert("username".into(), json!(a.admin_username.trim().to_lowercase()));
    user.insert("full_name".into(), json!(a.admin_full_name.trim()));
    user.insert("role".into(), json!("admin"));
    user.insert("password_hash".into(), json!(hash_password(&a.admin_password)?));
    user.insert("active".into(), json!(true));
    user.insert("must_change_password".into(), json!(false));
    let user = w.create("users", user)?;
    settings::write_defaults(&w, api.domain)?;
    // The warehouse cannot record a movement before it has somewhere to move
    // stock from and to, so the store house and the shop exist from the start.
    //
    // `has`, not `==`: a build serving everything keeps the store house too.
    // With the equality test a merged install came up with no locations at
    // all, and every stock movement -- receiving, dispatching, production --
    // was refused on a shop that had never done anything wrong.
    if api.domain.has(nano_shared::Domain::Stock) {
        super::catalog::write_default_locations(&w)?;
    }
    settings::put(&w, "store_name", a.store_name.trim())?;
    settings::put(&w, "store_phone", a.store_phone.trim())?;
    settings::put(&w, "store_address", a.store_address.trim())?;
    let device_name = a.device_name.trim();
    if !device_name.is_empty() {
        tx.execute("UPDATE device SET name = ?1", [device_name])?;
    }
    w.audit("setup.store_created", "users", user["id"].as_str().unwrap_or_default(), json!({ "store": a.store_name }))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct JoinStore {
    server_url: String,
    device_name: String,
    admin_username: String,
    admin_password: String,
    /// The backend's publishable key, when it needs one. Supabase does; the
    /// NANO Sales server does not, and leaves this empty.
    #[serde(default)]
    api_key: Option<String>,
}

/// First run on an additional computer: register with the server using an
/// administrator's credentials and download all store data.
pub fn join_store(api: &Api, params: Value) -> ApiResult<Value> {
    let a: JoinStore = p(params)?;
    {
        let conn = api.conn.lock().unwrap();
        if users_exist(&conn)? {
            return Err(ApiError::business("این کمپیوتر قبلاً راه‌اندازی شده است"));
        }
        let name = a.device_name.trim();
        if !name.is_empty() {
            conn.execute("UPDATE device SET name = ?1", [name])?;
        }
    }
    let req = RegisterRequest {
        device_name: a.device_name.trim().into(),
        device_id: api.device_id.clone(),
        bootstrap_token: None,
        admin_username: Some(a.admin_username.trim().to_lowercase()),
        admin_password: Some(a.admin_password),
        requested_code: None,
    };
    store_api_key(api, a.api_key.as_deref())?;
    do_register(api, &a.server_url, req)?;
    let report = sync_now(api, None)?;
    let conn = api.conn.lock().unwrap();
    if !users_exist(&conn)? {
        return Err(ApiError::business("اطلاعات کاربران از سرور دریافت نشد. لطفاً دوباره همگام‌سازی کنید."));
    }
    Ok(json!({ "ok": true, "sync": report }))
}

#[derive(Deserialize)]
struct RegisterParams {
    // Optional, because a build with the shop's database compiled into it has
    // no address to ask for: the form that used to collect one is not shown.
    #[serde(default)]
    server_url: Option<String>,
    #[serde(default)]
    bootstrap_token: Option<String>,
    #[serde(default)]
    admin_username: Option<String>,
    #[serde(default)]
    admin_password: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

/// Connect an already configured computer to the cloud server.
pub fn register_device(api: &Api, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SettingsManage)?;
    let a: RegisterParams = p(params)?;
    let (name, code, has_documents) = {
        let conn = api.conn.lock().unwrap();
        let (name, code): (String, String) = conn.query_row("SELECT name, code FROM device", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let docs = db::scalar_i64(&conn, "SELECT count(*) FROM counters", &[])? > 0;
        (name, code, docs)
    };
    let req = RegisterRequest {
        device_name: name,
        device_id: api.device_id.clone(),
        bootstrap_token: a.bootstrap_token.filter(|s| !s.trim().is_empty()),
        admin_username: a.admin_username.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()),
        admin_password: a.admin_password.filter(|s| !s.is_empty()),
        requested_code: has_documents.then_some(code),
    };
    // No address is an address: `do_register` already prefers the compiled-in
    // one and validates any that is actually supplied. Resolving it here as
    // well would hand it back its own answer and skip that check, so a shop
    // running its own server could type a bad address and never be told.
    let supplied = a.server_url.as_deref().unwrap_or("").trim().to_string();
    store_api_key(api, a.api_key.as_deref())?;
    do_register(api, &supplied, req)?;
    {
        let conn = api.conn.lock().unwrap();
        crate::writer::audit_standalone(&conn, ctx, "device.registered", json!({ "server": supplied }))?;
    }
    let report = sync_now(api, Some(ctx));
    Ok(json!({ "ok": true, "sync": report.ok() }))
}

/// Bring this computer into the one shop, using the credentials typed on the
/// login page.
///
/// There is one shop. Every computer holds the same customers, the same
/// invoices and the same users, and a person who may log in at the counter may
/// log in at the desk behind it. Getting there from three computers that were
/// each set up on their own, each believing it was the whole shop, is this
/// function's job.
///
/// It is deliberately not a separate screen. A shop was being asked, on first
/// run, whether this was a new shop or another computer of an existing one --
/// a question with one right answer that only the person who installed the
/// program could get wrong, and getting it wrong produced a second shop that
/// had to be merged by hand. The login page asks for an administrator's name
/// and password, which is exactly what joining needs, so joining happens
/// there and the question is never put.
///
/// What it does, in one go:
///
/// * registers this computer against the online database with those
///   credentials, which is what proves it may have the shop's data;
/// * pushes everything this computer has written -- every invoice, customer
///   and user it holds, back to the first one, because nothing is ever
///   dropped from the outbox until the database has it;
/// * pulls everything the other computers have written.
///
/// Afterwards all three hold the same shop, and the user who typed the
/// password can log in on any of them.
pub fn join_with_login(api: &Api, params: Value) -> ApiResult<Value> {
    #[derive(Deserialize)]
    struct A {
        username: String,
        password: String,
        #[serde(default)]
        server_url: String,
    }
    let a: A = p(params)?;
    let Some(url) = online_url(Some(a.server_url.clone()).filter(|s| !s.trim().is_empty())) else {
        return Err(ApiError::validation("server_url", "آدرس پایگاه داده آنلاین معلوم نیست"));
    };

    let (registered, name, code, has_documents) = {
        let conn = api.conn.lock().unwrap();
        let (registered, name, code): (i64, String, String) =
            conn.query_row("SELECT registered, name, code FROM device", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        (registered == 1, name, code, db::scalar_i64(&conn, "SELECT count(*) FROM counters", &[])? > 0)
    };
    if !registered {
        do_register(
            api,
            &url,
            RegisterRequest {
                device_name: name,
                device_id: api.device_id.clone(),
                bootstrap_token: None,
                admin_username: Some(a.username.trim().to_lowercase()),
                admin_password: Some(a.password),
                // Keep this computer's own code if the shop has not given it
                // to another; otherwise the database hands out a free one and
                // the numbers issued from here stop colliding.
                requested_code: has_documents.then_some(code),
            },
        )?;
    }

    // Both directions, and this computer's own work goes first: a computer
    // that has been writing invoices on its own for weeks must not have them
    // buried under what it pulls down.
    let report = sync_now(api, None)?;
    let conn = api.conn.lock().unwrap();
    if !users_exist(&conn)? {
        return Err(ApiError::business("اطلاعات کاربران از سرور دریافت نشد. لطفاً دوباره تلاش کنید."));
    }
    Ok(json!({ "ok": true, "sync": report }))
}

/// Connect this computer to the online database without being asked to.
///
/// A release build carries the address, and the first computer on an empty
/// database needs no password -- so when both are true there is nothing for
/// anyone to decide, and nothing to type. Leaving the shop to find the
/// synchronization page and submit a form with no fields in it is not a
/// choice being offered, it is a step that can be forgotten; and when it is
/// forgotten the shop works away locally believing it is backed up.
///
/// Deliberately narrow. It does nothing when:
///
/// * the address is not compiled in -- a development build has no business
///   reaching for a database nobody named;
/// * this computer is already registered;
/// * the shop has not been set up here yet, because there is nothing to send
///   and the computer may be about to join an existing shop instead;
/// * the online database already holds a shop. Then registering really does
///   need an administrator's password, and the form on the synchronization
///   page is the right place to ask for it.
///
/// A failure is recorded and swallowed. This runs on the synchronization
/// timer, so the shop must keep working through a bad line, and the next tick
/// tries again.
pub fn auto_register(api: &Api) -> ApiResult<bool> {
    let Some(url) = online_url(None) else { return Ok(false) };
    auto_register_to(api, &url)
}

/// `auto_register` once the address is known.
///
/// Split out so the rule above can be exercised on a build with nothing
/// compiled into it, which is every build but a release one -- including the
/// one the tests run against.
pub(crate) fn auto_register_to(api: &Api, url: &str) -> ApiResult<bool> {
    let (registered, name, code, has_documents, set_up) = {
        let conn = api.conn.lock().unwrap();
        let (registered, name, code): (i64, String, String) =
            conn.query_row("SELECT registered, name, code FROM device", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        (
            registered == 1,
            name,
            code,
            db::scalar_i64(&conn, "SELECT count(*) FROM counters", &[])? > 0,
            users_exist(&conn)?,
        )
    };
    if registered || !set_up {
        return Ok(false);
    }

    // Ask the database itself whether it is empty rather than assuming:
    // between this check and the registration another computer may have got
    // there first, in which case `register` refuses for want of a password
    // and the error is reported like any other.
    let transport = (api.transport)(url, api.transport_secret(None)?)?;
    let resp = transport.register(&RegisterRequest {
        device_name: name,
        device_id: api.device_id.clone(),
        bootstrap_token: None,
        admin_username: None,
        admin_password: None,
        requested_code: has_documents.then_some(code),
    })?;
    if resp.device_id != api.device_id {
        return Err(ApiError::internal("server returned a different device id"));
    }
    api.secrets.set(DEVICE_TOKEN, &resp.device_token)?;
    let conn = api.conn.lock().unwrap();
    conn.execute("UPDATE device SET registered = 1, server_url = ?1, code = ?2", params![url, resp.device_code])?;
    let ctx = Ctx::system(&api.device_id);
    crate::writer::audit_standalone(&conn, &ctx, "device.registered", json!({ "automatic": true }))?;
    Ok(true)
}

/// Remember the backend's publishable key before registering, because the
/// registration call itself already needs it.
fn store_api_key(api: &Api, key: Option<&str>) -> ApiResult<()> {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => api.secrets.set(API_KEY, k),
        // Not sent: keep whatever is stored, so re-registering an already
        // configured computer does not require retyping it.
        None => Ok(()),
    }
}

/// Where the online database is.
///
/// A release build carries it (`NANO_DATABASE_URL`), so no shop ever types a
/// connection string and no synchronization page can point a computer
/// somewhere else. What a device row happens to hold is only used by a
/// development build, which has nothing compiled in.
fn online_url(stored: Option<String>) -> Option<String> {
    crate::pg::builtin_database_url().or(stored)
}

fn do_register(api: &Api, server_url: &str, req: RegisterRequest) -> ApiResult<()> {
    let supplied = server_url.trim();
    let url = match online_url(None) {
        // The address is compiled in, so nothing the caller passes can send
        // this computer somewhere else -- that is the point of compiling it in.
        // An address that is passed anyway is still checked, so that a
        // development build and a release build agree about what counts as a
        // valid one, and so a caller who passes a bad address is told rather
        // than having it silently dropped.
        Some(built_in) => {
            if !supplied.is_empty() {
                normalize_server_url(supplied)?;
            }
            built_in
        }
        None => normalize_server_url(supplied)?,
    };
    let transport = (api.transport)(&url, api.transport_secret(None)?)?;
    transport.health()?;
    let resp = transport.register(&req)?;
    if resp.device_id != api.device_id {
        return Err(ApiError::internal("server returned a different device id"));
    }
    api.secrets.set(DEVICE_TOKEN, &resp.device_token)?;
    let conn = api.conn.lock().unwrap();
    conn.execute(
        "UPDATE device SET registered = 1, server_url = ?1, code = ?2",
        params![url, resp.device_code],
    )?;
    Ok(())
}

/// Run a synchronization cycle now. Returns immediately if one is running.
pub fn sync_now(api: &Api, ctx: Option<&Ctx>) -> ApiResult<Value> {
    let _ = ctx;
    let Ok(_guard) = api.sync_lock.try_lock() else {
        return Ok(json!({ "running": true }));
    };
    let (registered, url): (bool, Option<String>) = {
        let conn = api.conn.lock().unwrap();
        conn.query_row("SELECT registered, server_url FROM device", [], |r| Ok((r.get::<_, i64>(0)? == 1, r.get(1)?)))?
    };
    let Some(url) = online_url(url).filter(|_| registered) else {
        return Err(ApiError::business("این کمپیوتر هنوز به سرور مرکزی وصل نشده است"));
    };
    let token = api.secrets.get(DEVICE_TOKEN)?.ok_or_else(|| {
        ApiError::new("DEVICE_UNAUTHORIZED", "کلید دستگاه پیدا نشد. لطفاً دستگاه را دوباره ثبت کنید.")
    })?;
    {
        let mut st = api.status.lock().unwrap();
        st.running = true;
        st.last_attempt_at = Some(now_ts());
    }
    let result = (api.transport)(&url, api.transport_secret(Some(&token))?)
        .and_then(|t| sync::run(&api.conn, t.as_ref(), &api.device_id));
    let mut st = api.status.lock().unwrap();
    st.running = false;
    match &result {
        Ok(_) => {
            st.online = Some(true);
            st.last_error = None;
            st.last_error_code = None;
            drop(st);
            api.reload_session_timeout()?;
        }
        Err(e) => {
            st.online = Some(e.code != "NETWORK");
            st.last_error = Some(e.message.clone());
            st.last_error_code = Some(e.code.to_string());
            drop(st);
            let conn = api.conn.lock().unwrap();
            db::meta_set(&conn, "last_sync_error", Some(&e.message))?;
        }
    }
    let report = result?;
    Ok(json!({ "report": report }))
}

/// After the server database was restored from an older backup: upload again
/// everything the server lost, then synchronize normally.
pub fn recover_server_restore(api: &Api, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::SyncManage)?;
    ctx.require(Permission::SettingsManage)?;
    let (url, token) = {
        let _guard = api.sync_lock.lock().unwrap();
        let conn = api.conn.lock().unwrap();
        let url: Option<String> = conn.query_row("SELECT server_url FROM device WHERE registered = 1", [], |r| r.get(0)).optional()?.flatten();
        (online_url(url).ok_or_else(|| ApiError::business("این کمپیوتر هنوز به سرور مرکزی وصل نشده است"))?, api.secrets.get(DEVICE_TOKEN)?)
    };
    let token = token.ok_or_else(|| ApiError::new("DEVICE_UNAUTHORIZED", "کلید دستگاه پیدا نشد. لطفاً دستگاه را دوباره ثبت کنید."))?;
    let queued = {
        let _guard = api.sync_lock.lock().unwrap();
        let transport = (api.transport)(&url, api.transport_secret(Some(&token))?)?;
        sync::recover_after_server_restore(&api.conn, transport.as_ref(), api.domain)?
    };
    {
        let conn = api.conn.lock().unwrap();
        crate::writer::audit_standalone(&conn, ctx, "sync.server_restore_recovered", json!({ "queued": queued }))?;
    }
    let report = sync_now(api, Some(ctx))?;
    Ok(json!({ "queued": queued, "sync": report }))
}

pub fn sync_status(api: &Api, conn: &Connection) -> ApiResult<Value> {
    let st = api.status.lock().unwrap().clone();
    Ok(json!({
        "device": device_info(conn)?,
        "pending_groups": sync::pending_count(conn)?,
        "pending_rows": db::scalar_i64(conn, "SELECT count(DISTINCT entity || ':' || entity_id) FROM sync_outbox", &[])?,
        "conflicts": sync::open_conflicts(conn)?,
        "last_sync_at": db::meta_get(conn, "last_sync_at")?,
        "last_report": db::meta_get(conn, "last_report")?.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
        "online": st.online,
        "running": st.running,
        "last_attempt_at": st.last_attempt_at,
        "last_error": st.last_error.or(db::meta_get(conn, "last_sync_error")?),
        "last_error_code": st.last_error_code,
    }))
}

pub fn sync_queue(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::SyncManage)?;
    let rows = db::query_json(
        conn,
        "SELECT group_id, entity, entity_id, min(created_at) AS created_at, count(*) AS changes
         FROM sync_outbox GROUP BY group_id, entity, entity_id ORDER BY min(seq) LIMIT 500",
        &[],
        None,
    )?;
    Ok(json!(rows))
}

#[derive(Deserialize)]
struct ConflictsParams {
    #[serde(default)]
    include_resolved: bool,
}

pub fn conflicts(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SyncManage)?;
    let a: ConflictsParams = p(params)?;
    Ok(json!(sync::list_conflicts(conn, a.include_resolved)?))
}

#[derive(Deserialize)]
struct ResolveParams {
    id: String,
    resolution: String,
}

pub fn resolve(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SyncManage)?;
    let a: ResolveParams = p(params)?;
    sync::resolve_conflict(conn, ctx, &a.id, &a.resolution)?;
    Ok(json!({ "ok": true }))
}

/// Answer every waiting conflict the same way, in one go.
///
/// A computer that has been working on its own does not come back with one
/// disagreement, it comes back with a day of them -- and they are all the same
/// disagreement. Asking the shop to click through thirty-two identical cards is
/// not a question, it is a tax, and the card that is easiest to click is the one
/// that throws its work away.
pub fn resolve_all(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SyncManage)?;
    let resolution = params.get("resolution").and_then(Value::as_str).unwrap_or("mine").to_string();
    let ids = crate::db::query_json(
        conn,
        "SELECT id FROM sync_conflicts WHERE resolved_at IS NULL ORDER BY created_at",
        &[],
        None,
    )?;
    let mut done = 0;
    let mut failed = 0;
    for row in &ids {
        let Some(id) = row["id"].as_str() else { continue };
        // One that cannot be answered must not stop the rest: the shop asked for
        // the pile to be cleared, and a single stubborn row is not a reason to
        // leave the other thirty-one waiting.
        match sync::resolve_conflict(conn, ctx, id, &resolution) {
            Ok(()) => done += 1,
            Err(_) => failed += 1,
        }
    }
    Ok(json!({ "ok": true, "resolved": done, "failed": failed }))
}
