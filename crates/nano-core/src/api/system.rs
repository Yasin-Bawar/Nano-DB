//! Device identity, first-run setup, registration with the online database
//! (Supabase) and synchronization control.

use nano_shared::sync::RegisterRequest;
use nano_shared::Permission;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{p, settings, Api};
use crate::auth::{check_password_policy, password_fields};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::keystore::DEVICE_TOKEN;
use crate::session::Ctx;
use crate::sync::{self, Endpoint};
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
            v
        })
        .unwrap_or(Value::Null))
}

fn users_exist(conn: &Connection) -> ApiResult<bool> {
    Ok(db::scalar_i64(conn, "SELECT count(*) FROM users WHERE deleted = 0", &[])? > 0)
}

pub fn app_status(_api: &Api, conn: &Connection) -> ApiResult<Value> {
    Ok(json!({
        "initialized": users_exist(conn)?,
        "device": device_info(conn)?,
        "store_name": settings::get_setting(conn, "store_name")?.unwrap_or_else(|| "NANO".into()),
        "version": env!("CARGO_PKG_VERSION"),
        "schema_version": db::schema_version(conn)?,
        "server": server_info(conn)?,
    }))
}

/// The online database this computer uses: its saved settings, otherwise the
/// one built into the application.
pub(crate) fn endpoint(conn: &Connection) -> ApiResult<Option<Endpoint>> {
    let url: Option<String> = conn.query_row("SELECT server_url FROM device", [], |r| r.get(0))?;
    let key = db::meta_get(conn, "api_key")?;
    Ok(match (url.filter(|u| !u.is_empty()), key.filter(|k| !k.is_empty())) {
        (Some(url), Some(api_key)) => Some(Endpoint { url, api_key }),
        _ => sync::builtin_endpoint(),
    })
}

fn server_info(conn: &Connection) -> ApiResult<Value> {
    let ep = endpoint(conn)?;
    Ok(json!({
        "configured": ep.is_some(),
        "builtin": sync::builtin_endpoint().is_some(),
        "url": ep.map(|e| e.url),
        "shop_id": db::meta_get(conn, "shop_id")?,
        "shop_name": db::meta_get(conn, "shop_name")?,
    }))
}

/// Online database settings typed in a form (advanced), else saved/built-in.
#[derive(Deserialize, Default)]
struct ServerParams {
    #[serde(default)]
    server_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

fn resolve_endpoint(api: &Api, sp: &ServerParams) -> ApiResult<Endpoint> {
    let url = sp.server_url.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let key = sp.api_key.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match (url, key) {
        (Some(u), Some(k)) => Endpoint::new(u, k),
        (Some(_), None) | (None, Some(_)) => Err(ApiError::validation("api_key", "آدرس پروژه و کلید عمومی هر دو لازم است")),
        (None, None) => {
            let conn = api.conn.lock().unwrap();
            endpoint(&conn)?.ok_or_else(|| {
                ApiError::new("SERVER_NOT_CONFIGURED", "آدرس پایگاه داده آنلاین تنظیم نشده است. در «تنظیمات سرور» آدرس پروژه Supabase و کلید عمومی آن را وارد کنید.")
            })
        }
    }
}

/// Shops in the online database that a new computer can join.
pub fn list_shops(api: &Api, params: Value) -> ApiResult<Value> {
    let sp: ServerParams = p(params)?;
    let ep = resolve_endpoint(api, &sp)?;
    let transport = (api.transport)(&ep, None)?;
    Ok(json!(transport.list_shops()?))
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
    /// Also register the shop in the online database right away.
    #[serde(default)]
    online: Option<CreateOnline>,
}

#[derive(Deserialize)]
struct CreateOnline {
    signup_code: String,
    #[serde(default)]
    city: Option<String>,
    #[serde(flatten)]
    server: ServerParams,
}

/// First run on the first computer: create the administrator and store
/// settings locally. The data is queued for upload once the computer is
/// connected to the online database (optionally right away).
pub fn create_store(api: &Api, params: Value) -> ApiResult<Value> {
    let a: CreateStore = p(params)?;
    {
        let conn = api.conn.lock().unwrap();
        create_store_local(api, &conn, &a)?;
    }
    let Some(online) = a.online else { return Ok(json!({ "ok": true })) };
    // The shop works offline either way; a failed online registration can be
    // repeated later from the synchronization page.
    let result = resolve_endpoint(api, &online.server).and_then(|ep| {
        let req = RegisterRequest {
            device_name: a.device_name.trim().into(),
            device_id: api.device_id.clone(),
            signup_code: Some(online.signup_code.trim().into()),
            shop_name: Some(a.store_name.trim().into()),
            city: online.city.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()),
            ..Default::default()
        };
        do_register(api, &ep, req)?;
        sync_now(api, None)
    });
    match result {
        Ok(report) => Ok(json!({ "ok": true, "online": true, "sync": report })),
        Err(e) => Ok(json!({ "ok": true, "online": false, "online_error": e.message, "online_error_code": e.code })),
    }
}

fn create_store_local(api: &Api, conn: &Connection, a: &CreateStore) -> ApiResult<()> {
    if users_exist(conn)? {
        return Err(ApiError::business("فروشگاه قبلاً راه‌اندازی شده است"));
    }
    check_password_policy(&a.admin_password)?;
    let ctx = Ctx::system(&api.device_id);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, &ctx);
    let (argon, bcrypt) = password_fields(&a.admin_password)?;
    let mut user = Map::new();
    user.insert("username".into(), json!(a.admin_username.trim().to_lowercase()));
    user.insert("full_name".into(), json!(a.admin_full_name.trim()));
    user.insert("role".into(), json!("admin"));
    user.insert("password_hash".into(), json!(argon));
    user.insert("password_bcrypt".into(), json!(bcrypt));
    user.insert("active".into(), json!(true));
    user.insert("must_change_password".into(), json!(false));
    let user = w.create("users", user)?;
    settings::write_defaults(&w)?;
    settings::put(&w, "store_name", a.store_name.trim())?;
    settings::put(&w, "store_phone", a.store_phone.trim())?;
    settings::put(&w, "store_address", a.store_address.trim())?;
    let device_name = a.device_name.trim();
    if !device_name.is_empty() {
        tx.execute("UPDATE device SET name = ?1", [device_name])?;
    }
    w.audit("setup.store_created", "users", user["id"].as_str().unwrap_or_default(), json!({ "store": a.store_name }))?;
    tx.commit()?;
    Ok(())
}

#[derive(Deserialize)]
struct JoinStore {
    shop_id: String,
    device_name: String,
    admin_username: String,
    admin_password: String,
    #[serde(flatten)]
    server: ServerParams,
}

/// First run on an additional computer: connect to a shop of the online
/// database with an administrator's credentials and download all its data.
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
    let ep = resolve_endpoint(api, &a.server)?;
    let req = RegisterRequest {
        device_name: a.device_name.trim().into(),
        device_id: api.device_id.clone(),
        shop_id: Some(a.shop_id.trim().into()),
        admin_username: Some(a.admin_username.trim().to_lowercase()),
        admin_password: Some(a.admin_password),
        ..Default::default()
    };
    do_register(api, &ep, req)?;
    let report = sync_now(api, None)?;
    let conn = api.conn.lock().unwrap();
    if !users_exist(&conn)? {
        return Err(ApiError::business("اطلاعات کاربران از سرور دریافت نشد. لطفاً دوباره همگام‌سازی کنید."));
    }
    Ok(json!({ "ok": true, "sync": report }))
}

#[derive(Deserialize)]
struct RegisterParams {
    /// Existing shop (with administrator credentials) ...
    #[serde(default)]
    shop_id: Option<String>,
    #[serde(default)]
    admin_username: Option<String>,
    #[serde(default)]
    admin_password: Option<String>,
    /// ... or register this computer's shop as a new online shop.
    #[serde(default)]
    signup_code: Option<String>,
    #[serde(default)]
    city: Option<String>,
    #[serde(flatten)]
    server: ServerParams,
}

/// Connect an already configured computer to the online database.
pub fn register_device(api: &Api, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SettingsManage)?;
    let a: RegisterParams = p(params)?;
    let ep = resolve_endpoint(api, &a.server)?;
    let (name, code, has_documents, store_name) = {
        let conn = api.conn.lock().unwrap();
        let (name, code): (String, String) = conn.query_row("SELECT name, code FROM device", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let docs = db::scalar_i64(&conn, "SELECT count(*) FROM counters", &[])? > 0;
        let store = settings::get_setting(&conn, "store_name")?.unwrap_or_else(|| "NANO".into());
        (name, code, docs, store)
    };
    let shop_id = a.shop_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let req = match shop_id {
        Some(shop_id) => RegisterRequest {
            device_name: name,
            device_id: api.device_id.clone(),
            shop_id: Some(shop_id),
            admin_username: a.admin_username.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()),
            admin_password: a.admin_password.filter(|s| !s.is_empty()),
            requested_code: has_documents.then_some(code),
            ..Default::default()
        },
        None => RegisterRequest {
            device_name: name,
            device_id: api.device_id.clone(),
            signup_code: Some(a.signup_code.unwrap_or_default().trim().to_string()).filter(|s| !s.is_empty()),
            shop_name: Some(store_name),
            city: a.city.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()),
            requested_code: has_documents.then_some(code),
            ..Default::default()
        },
    };
    if req.shop_id.is_none() && req.signup_code.is_none() {
        return Err(ApiError::validation("signup_code", "کد ثبت فروشگاه را وارد کنید"));
    }
    if req.shop_id.is_some() && (req.admin_username.is_none() || req.admin_password.is_none()) {
        return Err(ApiError::validation("admin_password", "نام کاربری و رمز عبور مدیر لازم است"));
    }
    do_register(api, &ep, req)?;
    {
        let conn = api.conn.lock().unwrap();
        crate::writer::audit_standalone(&conn, ctx, "device.registered", json!({ "server": ep.url }))?;
    }
    let report = sync_now(api, Some(ctx));
    Ok(json!({ "ok": true, "sync": report.ok() }))
}

fn do_register(api: &Api, ep: &Endpoint, req: RegisterRequest) -> ApiResult<()> {
    let transport = (api.transport)(ep, None)?;
    transport.health()?;
    let resp = transport.register(&req)?;
    if resp.device_id != api.device_id {
        return Err(ApiError::internal("server returned a different device id"));
    }
    api.secrets.set(DEVICE_TOKEN, &resp.device_token)?;
    let conn = api.conn.lock().unwrap();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE device SET registered = 1, server_url = ?1, code = ?2",
        params![ep.url, resp.device_code],
    )?;
    db::meta_set(&tx, "api_key", Some(&ep.api_key))?;
    if let Some(id) = &resp.shop_id {
        // A different shop than before: start downloading from the beginning.
        if db::meta_get(&tx, "shop_id")?.as_deref() != Some(id.as_str()) {
            for key in ["pull_cursor", "server_epoch", "realtime_topic"] {
                db::meta_set(&tx, key, None)?;
            }
        }
        db::meta_set(&tx, "shop_id", Some(id))?;
    }
    if let Some(name) = &resp.shop_name {
        db::meta_set(&tx, "shop_name", Some(name))?;
    }
    tx.commit()?;
    Ok(())
}

fn registered_endpoint(api: &Api) -> ApiResult<Endpoint> {
    let conn = api.conn.lock().unwrap();
    let registered = db::scalar_i64(&conn, "SELECT registered FROM device", &[])? == 1;
    match endpoint(&conn)? {
        Some(ep) if registered => Ok(ep),
        _ => Err(ApiError::business("این کمپیوتر هنوز به پایگاه داده آنلاین وصل نشده است")),
    }
}

/// Run a synchronization cycle now. Returns immediately if one is running.
pub fn sync_now(api: &Api, ctx: Option<&Ctx>) -> ApiResult<Value> {
    let _ = ctx;
    let Ok(_guard) = api.sync_lock.try_lock() else {
        return Ok(json!({ "running": true }));
    };
    let ep = registered_endpoint(api)?;
    let token = api.secrets.get(DEVICE_TOKEN)?.ok_or_else(|| {
        ApiError::new("DEVICE_UNAUTHORIZED", "کلید دستگاه پیدا نشد. لطفاً دستگاه را دوباره ثبت کنید.")
    })?;
    {
        let mut st = api.status.lock().unwrap();
        st.running = true;
        st.last_attempt_at = Some(now_ts());
    }
    let result = (api.transport)(&ep, Some(token)).and_then(|t| sync::run(&api.conn, t.as_ref(), &api.device_id));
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
    let (ep, token) = (registered_endpoint(api)?, api.secrets.get(DEVICE_TOKEN)?);
    let token = token.ok_or_else(|| ApiError::new("DEVICE_UNAUTHORIZED", "کلید دستگاه پیدا نشد. لطفاً دستگاه را دوباره ثبت کنید."))?;
    let queued = {
        let _guard = api.sync_lock.lock().unwrap();
        let transport = (api.transport)(&ep, Some(token))?;
        sync::recover_after_server_restore(&api.conn, transport.as_ref())?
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
        "shop_name": db::meta_get(conn, "shop_name")?,
        "server": server_info(conn)?,
        // null: no listener (not connected to the online database yet).
        "realtime": api.realtime_connected(),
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
