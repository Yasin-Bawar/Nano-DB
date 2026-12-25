//! Authentication and employee account management.

use nano_shared::permissions::effective_permissions;
use nano_shared::{Permission, Role};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{p, Api};
use crate::auth::{check_lockout, check_password_policy, clear_failures, hash_password, record_failure, verify_password};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::{audit_standalone, Writer};

const USER_COLUMNS: &str =
    "id, username, full_name, phone, role, permissions, active, must_change_password, created_at, updated_at, sync_state";

fn user_json(ctx: &Ctx, must_change: bool) -> Value {
    json!({
        "id": ctx.user_id,
        "username": ctx.username,
        "full_name": ctx.full_name,
        "role": ctx.role,
        "permissions": ctx.permissions.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "must_change_password": must_change,
    })
}

#[derive(Deserialize)]
struct LoginParams {
    username: String,
    password: String,
}

pub fn login(api: &Api, conn: &Connection, params: Value) -> ApiResult<Value> {
    let a: LoginParams = p(params)?;
    let username = a.username.trim().to_lowercase();
    check_lockout(conn, &username)?;
    // Every account with this name, not the first one found.
    //
    // A username is unique on any one computer -- `users.create` refuses a
    // repeat -- but it cannot be unique across computers that were set up
    // separately, and all three of them called their owner `admin`. Once they
    // are one shop, that single `SELECT` returned whichever of the three
    // SQLite happened to reach first, and the owner typing their own password
    // was told it was wrong, on their own machine, with no way to tell why.
    //
    // So every matching account is tried and the one whose password fits is
    // let in. Two people with the same login name is untidy and the shop
    // should rename one; it must not be the reason nobody can get in.
    let candidates = db::query_json(
        conn,
        "SELECT id, username, full_name, role, permissions, password_hash, active, must_change_password
         FROM users WHERE lower(username) = ?1 AND deleted = 0 ORDER BY created_at",
        &[username.clone().into()],
        None,
    )?;
    let fail_ctx = Ctx { user_id: "".into(), username: username.clone(), full_name: "".into(), role: "".into(), permissions: vec![], device_id: api.device_id.clone() };
    if candidates.is_empty() {
        // Spend comparable time to avoid revealing which usernames exist.
        let _ = hash_password(&a.password);
        record_failure(conn, &username)?;
        audit_standalone(conn, &fail_ctx, "auth.login_failed", json!({ "username": username, "reason": "unknown_user" }))?;
        return Err(ApiError::new("INVALID_CREDENTIALS", "نام کاربری یا رمز عبور نادرست است"));
    }
    let Some(u) = candidates
        .iter()
        .find(|c| verify_password(&a.password, c["password_hash"].as_str().unwrap_or_default()))
        .cloned()
    else {
        record_failure(conn, &username)?;
        let first = candidates[0]["id"].as_str().unwrap_or_default().to_string();
        let ctx = Ctx { user_id: first, ..fail_ctx };
        audit_standalone(conn, &ctx, "auth.login_failed", json!({ "username": username, "reason": "bad_password" }))?;
        return Err(ApiError::new("INVALID_CREDENTIALS", "نام کاربری یا رمز عبور نادرست است"));
    };
    if u["active"] != json!(true) {
        return Err(ApiError::new("ACCOUNT_DISABLED", "حساب کاربری شما غیرفعال شده است. با مدیر تماس بگیرید."));
    }
    clear_failures(conn, &username)?;
    let user_id = u["id"].as_str().unwrap_or_default().to_string();
    let token = api.sessions.create(&user_id);
    let ctx = api.context(conn, Some(&token), true)?;
    audit_standalone(conn, &ctx, "auth.login", json!({}))?;
    Ok(json!({
        "token": token,
        "user": user_json(&ctx, u["must_change_password"] == json!(true)),
        "idle_timeout_seconds": api.sessions.idle_timeout().as_secs(),
    }))
}

pub fn check(api: &Api, _ctx: &Ctx, token: &str) -> ApiResult<Value> {
    Ok(json!({ "remaining_seconds": api.sessions.remaining_idle(token).map(|d| d.as_secs()).unwrap_or(0) }))
}

pub fn me(ctx: &Ctx) -> ApiResult<Value> {
    Ok(user_json(ctx, false))
}

pub fn logout(api: &Api, conn: &Connection, ctx: &Ctx, token: &str) -> ApiResult<Value> {
    api.sessions.revoke(token);
    audit_standalone(conn, ctx, "auth.logout", json!({}))?;
    Ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct ChangePassword {
    old_password: String,
    new_password: String,
}

pub fn change_password(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    let a: ChangePassword = p(params)?;
    let row = db::get_row(conn, "users", &ctx.user_id)?.ok_or_else(ApiError::unauthenticated)?;
    if !verify_password(&a.old_password, row["password_hash"].as_str().unwrap_or_default()) {
        return Err(ApiError::validation("old_password", "رمز عبور فعلی نادرست است"));
    }
    if a.old_password == a.new_password {
        return Err(ApiError::validation("new_password", "رمز عبور جدید باید با رمز فعلی متفاوت باشد"));
    }
    check_password_policy(&a.new_password)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("password_hash".into(), json!(hash_password(&a.new_password)?));
    m.insert("must_change_password".into(), json!(false));
    w.update("users", &ctx.user_id, m)?;
    w.audit("auth.password_changed", "users", &ctx.user_id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

pub fn list(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::UsersManage)?;
    let mut rows = db::query_json(
        conn,
        &format!("SELECT {USER_COLUMNS} FROM users WHERE deleted = 0 ORDER BY active DESC, full_name"),
        &[],
        nano_shared::entity("users"),
    )?;
    for r in rows.iter_mut() {
        let perms = effective_permissions(r["role"].as_str().unwrap_or_default(), r["permissions"].as_str());
        r["effective_permissions"] = json!(perms.iter().map(|p| p.as_str()).collect::<Vec<_>>());
        r["custom_permissions"] = json!(r["permissions"].as_str().is_some_and(|s| !s.is_empty()));
    }
    Ok(json!(rows))
}

#[derive(Deserialize)]
struct SaveUser {
    #[serde(default)]
    id: Option<String>,
    username: String,
    full_name: String,
    #[serde(default)]
    phone: Option<String>,
    role: String,
    /// `None` means "use the role defaults".
    #[serde(default)]
    permissions: Option<Vec<String>>,
    #[serde(default = "yes")]
    active: bool,
    #[serde(default)]
    password: Option<String>,
}

fn yes() -> bool {
    true
}

fn other_active_admins(conn: &Connection, except_id: &str) -> ApiResult<i64> {
    db::scalar_i64(
        conn,
        "SELECT count(*) FROM users WHERE role = 'admin' AND active = 1 AND deleted = 0 AND id <> ?1",
        &[except_id.to_string().into()],
    )
}

pub fn save(api: &Api, conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::UsersManage)?;
    let a: SaveUser = p(params)?;
    let username = a.username.trim().to_lowercase();
    Role::parse(&a.role).ok_or_else(|| ApiError::validation("role", "نقش معتبر نیست"))?;
    let perms_json = match &a.permissions {
        Some(list) => {
            for s in list {
                Permission::parse(s).ok_or_else(|| ApiError::validation("permissions", format!("صلاحیت ناشناخته: {s}")))?;
            }
            Some(serde_json::to_string(list)?)
        }
        None => None,
    };
    let dup = db::scalar_i64(
        conn,
        "SELECT count(*) FROM users WHERE lower(username) = ?1 AND deleted = 0 AND id <> ?2",
        &[username.clone().into(), a.id.clone().unwrap_or_default().into()],
    )?;
    if dup > 0 {
        return Err(ApiError::validation("username", "این نام کاربری قبلاً استفاده شده است"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("username".into(), json!(username));
    m.insert("full_name".into(), json!(a.full_name.trim()));
    m.insert("phone".into(), json!(a.phone.as_deref().map(str::trim).filter(|s| !s.is_empty())));
    m.insert("role".into(), json!(a.role));
    m.insert("permissions".into(), json!(perms_json));
    m.insert("active".into(), json!(a.active));

    let saved = match &a.id {
        Some(id) => {
            let existing = db::get_row(&tx, "users", id)?.ok_or_else(|| ApiError::not_found("کارمند پیدا نشد"))?;
            let was_admin = existing["role"] == json!("admin") && existing["active"] == json!(true);
            if was_admin && (a.role != "admin" || !a.active) && other_active_admins(&tx, id)? == 0 {
                return Err(ApiError::business("حداقل یک مدیر فعال باید در سیستم باقی بماند"));
            }
            if id == &ctx.user_id && !a.active {
                return Err(ApiError::business("نمی‌توانید حساب خودتان را غیرفعال کنید"));
            }
            if let Some(pw) = a.password.as_deref().filter(|s| !s.is_empty()) {
                check_password_policy(pw)?;
                m.insert("password_hash".into(), json!(hash_password(pw)?));
                m.insert("must_change_password".into(), json!(true));
            }
            let row = w.update("users", id, m)?;
            w.audit("users.updated", "users", id, json!({ "username": username, "role": a.role, "active": a.active }))?;
            if existing["role"] != row["role"] || existing["permissions"] != row["permissions"] || !a.active {
                api.sessions.revoke_user(id);
            }
            row
        }
        None => {
            let pw = a.password.as_deref().ok_or_else(|| ApiError::validation("password", "رمز عبور الزامی است"))?;
            check_password_policy(pw)?;
            m.insert("password_hash".into(), json!(hash_password(pw)?));
            m.insert("must_change_password".into(), json!(true));
            let row = w.create("users", m)?;
            w.audit("users.created", "users", row["id"].as_str().unwrap_or_default(), json!({ "username": username, "role": a.role }))?;
            row
        }
    };
    tx.commit()?;
    let id = saved["id"].as_str().unwrap_or_default().to_string();
    Ok(db::query_one(conn, &format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?1"), &[id.into()], nano_shared::entity("users"))?
        .unwrap_or(Value::Null))
}

#[derive(Deserialize)]
struct ResetPassword {
    id: String,
    new_password: String,
}

pub fn reset_password(api: &Api, conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::UsersManage)?;
    let a: ResetPassword = p(params)?;
    check_password_policy(&a.new_password)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("password_hash".into(), json!(hash_password(&a.new_password)?));
    m.insert("must_change_password".into(), json!(true));
    w.update("users", &a.id, m)?;
    w.audit("users.password_reset", "users", &a.id, json!({}))?;
    tx.commit()?;
    api.sessions.revoke_user(&a.id);
    Ok(json!({ "ok": true }))
}

/// The roles and permissions this application can grant. Scoped to the
/// application's own domain so the sales employee editor never offers warehouse
/// permissions, and the other way round.
pub fn catalog(domain: nano_shared::Domain) -> ApiResult<Value> {
    let roles: Vec<Value> = Role::for_domain(domain)
        .iter()
        .map(|r| {
            let perms: Vec<&str> = r
                .default_permissions()
                .iter()
                .filter(|p| p.domain().belongs_to(domain))
                .map(|p| p.as_str())
                .collect();
            json!({ "role": r.as_str(), "permissions": perms })
        })
        .collect();
    Ok(json!({
        "permissions": Permission::for_domain(domain).iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "roles": roles,
    }))
}
