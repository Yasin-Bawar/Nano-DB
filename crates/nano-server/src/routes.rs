use std::collections::HashMap;

use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use nano_shared::entity;
use nano_shared::sync::*;
use nano_shared::{entities_for, SYNC_PROTOCOL_VERSION};

/// The application this server is the backend for.
///
/// This server is NANO Sales' backend and nothing else: it holds the customer
/// and invoice tables and only ever serves `Domain::Sales` devices. NANO Parts
/// Manager has its own backend, so the registry's stock entities must stay out
/// of every query here — a `pull` over a table this database does not have
/// would fail the whole request.
pub const SERVES: nano_shared::Domain = nano_shared::Domain::Sales;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, authenticate_device, basic_credentials, verify_admin};
use crate::error::{AppError, AppResult};
use crate::SharedState;

pub const MAX_GROUPS_PER_PUSH: usize = 200;
pub const MAX_PULL: i64 = 1000;

/// Largest pull response this server will build. Most rows are a few hundred
/// bytes, but an attachment carries a base64 image, so a full page of them
/// would exceed the request body limit of the device asking for the next one.
/// The cursor is unaffected: the page is still cut in `server_seq` order and
/// the device simply comes back for the rest.
pub const MAX_PULL_BYTES: usize = 8 * 1024 * 1024;

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/devices/register", post(register))
        .route("/api/v1/sync/push", post(push))
        .route("/api/v1/sync/pull", get(pull))
        .route("/api/v1/admin/devices", get(admin_devices))
        .route("/api/v1/admin/devices/{id}/revoke", post(admin_revoke))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(32 * 1024 * 1024))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(s): State<SharedState>) -> AppResult<Json<HealthResponse>> {
    let client = s.pool.get().await?;
    client.query_one("SELECT 1", &[]).await?;
    Ok(Json(HealthResponse { status: "ok".into(), protocol: SYNC_PROTOCOL_VERSION, server_time: chrono::Utc::now().to_rfc3339() }))
}

fn client_ip(addr: &std::net::SocketAddr, headers: &HeaderMap) -> String {
    // Only trust X-Forwarded-For when the server runs behind our own reverse proxy.
    if std::env::var("NANO_TRUST_PROXY").as_deref() != Ok("1") {
        return addr.ip().to_string();
    }
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| addr.ip().to_string())
}

async fn register(
    State(s): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> AppResult<Json<RegisterResponse>> {
    let ip = client_ip(&addr, &headers);
    s.limiter.check(&format!("register:{ip}"))?;
    let device_id = Uuid::parse_str(&req.device_id).map_err(|_| AppError::bad_request("شناسه دستگاه نامعتبر است"))?;
    let name = req.device_name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::bad_request("نام دستگاه الزامی است"));
    }
    let mut client = s.pool.get().await?;
    let tx = client.transaction().await?;
    tx.execute("SELECT pg_advisory_xact_lock(7002)", &[]).await?;
    let users: i64 = tx.query_one("SELECT count(*) FROM users WHERE NOT deleted", &[]).await?.get(0);
    let server_empty = users == 0;

    let (bootstrap, registered_by) = match (&req.bootstrap_token, &req.admin_username, &req.admin_password) {
        (Some(token), _, _) => {
            let expected = s.config.bootstrap_token.as_deref().ok_or_else(|| AppError::forbidden("راه‌اندازی اولیه روی این سرور فعال نیست"))?;
            if !auth::constant_eq(token, expected) {
                return Err(AppError::unauthorized("کد راه‌اندازی اولیه نادرست است"));
            }
            if !server_empty {
                return Err(AppError::conflict("سرور قبلاً راه‌اندازی شده است. با حساب مدیر دستگاه را ثبت کنید."));
            }
            (true, "bootstrap".to_string())
        }
        (None, Some(u), Some(p)) => {
            let admin_id = verify_admin(&*tx, u, p).await?;
            s.limiter.reset(&format!("register:{ip}"));
            (false, admin_id.to_string())
        }
        _ => return Err(AppError::bad_request("کد راه‌اندازی یا اطلاعات ورود مدیر لازم است")),
    };

    let existing = tx.query_opt("SELECT code FROM devices WHERE id = $1", &[&device_id]).await?;
    let code = match (&existing, &req.requested_code) {
        (Some(r), _) => r.get::<_, String>(0),
        (None, Some(code)) => {
            let valid = code.len() <= 8 && code.chars().all(|c| c.is_ascii_alphanumeric());
            if !valid {
                return Err(AppError::bad_request("کد دستگاه نامعتبر است"));
            }
            if tx.query_opt("SELECT 1 FROM devices WHERE code = $1", &[code]).await?.is_some() {
                return Err(AppError::conflict(format!("کد دستگاه {code} قبلاً به کمپیوتر دیگری داده شده است")));
            }
            code.clone()
        }
        (None, None) => {
            let mut n: i64 = tx.query_one("SELECT count(*) FROM devices", &[]).await?.get(0);
            loop {
                n += 1;
                let candidate = format!("D{n:02}");
                if tx.query_opt("SELECT 1 FROM devices WHERE code = $1", &[&candidate]).await?.is_none() {
                    break candidate;
                }
            }
        }
    };
    let token = auth::new_token();
    tx.execute(
        "INSERT INTO devices (id, name, code, token_hash, bootstrap, registered_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, token_hash = excluded.token_hash,
           revoked_at = NULL, registered_by = excluded.registered_by, bootstrap = devices.bootstrap OR excluded.bootstrap",
        &[&device_id, &name, &code, &auth::hash_token(&token), &bootstrap, &registered_by],
    )
    .await?;
    tx.execute(
        "INSERT INTO server_events (event, device_id, details) VALUES ('device.registered', $1, $2)",
        &[&device_id, &json!({ "name": name, "code": code, "by": registered_by, "ip": ip })],
    )
    .await?;
    tx.commit().await?;
    tracing::info!(%device_id, %code, "device registered");
    Ok(Json(RegisterResponse { device_id: req.device_id, device_code: code, device_token: token, server_empty }))
}

async fn push(State(s): State<SharedState>, headers: HeaderMap, Json(req): Json<PushRequest>) -> AppResult<Json<PushResponse>> {
    if req.protocol != SYNC_PROTOCOL_VERSION {
        return Err(AppError::bad_request("نسخه پروتکل همگام‌سازی پشتیبانی نمی‌شود"));
    }
    if req.groups.len() > MAX_GROUPS_PER_PUSH {
        return Err(AppError::bad_request("تعداد تغییرات ارسالی بیش از حد مجاز است"));
    }
    let mut client = s.pool.get().await?;
    let device = authenticate_device(&**client, &headers).await?;
    if req.device_id != device.id.to_string() {
        return Err(AppError::forbidden("شناسه دستگاه با کلید آن مطابقت ندارد"));
    }
    let mut tx = client.transaction().await?;
    // Serialise writers so server_seq values become visible in order.
    tx.execute("SELECT pg_advisory_xact_lock(7003)", &[]).await?;
    tx.batch_execute("SET CONSTRAINTS ALL DEFERRED").await?;
    let mut chain = HashMap::new();
    let mut results = Vec::with_capacity(req.groups.len());
    for group in &req.groups {
        results.push(crate::apply::apply_group(&mut *tx, &device, group, &mut chain).await?);
    }
    tx.commit().await?;
    Ok(Json(PushResponse { results }))
}

#[derive(Deserialize)]
struct PullQuery {
    #[serde(default)]
    cursor: i64,
    #[serde(default)]
    limit: Option<i64>,
}

async fn pull(State(s): State<SharedState>, headers: HeaderMap, Query(q): Query<PullQuery>) -> AppResult<Json<PullResponse>> {
    let client = s.pool.get().await?;
    authenticate_device(&**client, &headers).await?;
    let limit = q.limit.unwrap_or(500).clamp(1, MAX_PULL);
    let mut all: Vec<ServerRow> = Vec::new();
    for def in entities_for(SERVES) {
        let sql = format!(
            "SELECT t.server_seq, row_to_json(t)::jsonb - 'server_seq' FROM {} t WHERE t.server_seq > $1 ORDER BY t.server_seq LIMIT $2",
            def.table()
        );
        for r in client.query(&sql, &[&q.cursor, &(limit + 1)]).await? {
            all.push(ServerRow { entity: def.name.into(), server_seq: r.get(0), row: r.get::<_, Value>(1) });
        }
    }
    all.sort_by_key(|r| r.server_seq);
    let mut has_more = all.len() as i64 > limit;
    all.truncate(limit as usize);
    // Cut the page short when the rows are large. At least one row always goes
    // out, or a device holding a big attachment could never make progress.
    let mut bytes = 0usize;
    if let Some(n) = all.iter().position(|r| {
        bytes += r.row.to_string().len();
        bytes > MAX_PULL_BYTES
    }) {
        let keep = n.max(1);
        if keep < all.len() {
            all.truncate(keep);
            has_more = true;
        }
    }
    let next_cursor = all.last().map(|r| r.server_seq).unwrap_or(q.cursor);
    let latest: i64 = client
        .query_one("SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM nano_change_seq", &[])
        .await?
        .get(0);
    let epoch: Option<String> = client.query_opt("SELECT value FROM nano_meta WHERE key = 'epoch'", &[]).await?.map(|r| r.get(0));
    Ok(Json(PullResponse { changes: all, next_cursor, has_more, latest_seq: Some(latest), epoch }))
}

async fn require_admin(s: &SharedState, headers: &HeaderMap) -> AppResult<Uuid> {
    let (u, p) = basic_credentials(headers).ok_or_else(|| AppError::unauthorized("اطلاعات ورود مدیر لازم است"))?;
    s.limiter.check(&format!("admin:{}", u.to_lowercase()))?;
    let client = s.pool.get().await?;
    let id = verify_admin(&**client, &u, &p).await?;
    s.limiter.reset(&format!("admin:{}", u.to_lowercase()));
    Ok(id)
}

async fn admin_devices(State(s): State<SharedState>, headers: HeaderMap) -> AppResult<Json<Value>> {
    require_admin(&s, &headers).await?;
    let client = s.pool.get().await?;
    let rows = client
        .query("SELECT id, name, code, bootstrap, created_at, last_seen_at, revoked_at FROM devices ORDER BY code", &[])
        .await?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<_, Uuid>(0), "name": r.get::<_, String>(1), "code": r.get::<_, String>(2),
                "bootstrap": r.get::<_, bool>(3),
                "created_at": r.get::<_, chrono::DateTime<chrono::Utc>>(4),
                "last_seen_at": r.get::<_, Option<chrono::DateTime<chrono::Utc>>>(5),
                "revoked_at": r.get::<_, Option<chrono::DateTime<chrono::Utc>>>(6),
            })
        })
        .collect();
    Ok(Json(json!(list)))
}

async fn admin_revoke(State(s): State<SharedState>, headers: HeaderMap, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let admin = require_admin(&s, &headers).await?;
    let client = s.pool.get().await?;
    let n = client.execute("UPDATE devices SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL", &[&id]).await?;
    client
        .execute("INSERT INTO server_events (event, device_id, details) VALUES ('device.revoked', $1, $2)", &[&id, &json!({ "by": admin })])
        .await?;
    Ok(Json(json!({ "revoked": n == 1 })))
}

/// Used by tests and the CLI to verify the schema matches the entity registry.
pub async fn check_schema(client: &impl tokio_postgres::GenericClient) -> Result<(), String> {
    for def in entities_for(SERVES) {
        let rows = client
            .query("SELECT column_name FROM information_schema.columns WHERE table_name = $1", &[&def.table()])
            .await
            .map_err(|e| e.to_string())?;
        let names: Vec<String> = rows.iter().map(|r| r.get(0)).collect();
        for c in def.all_columns() {
            if !names.iter().any(|n| n == c.name) {
                return Err(format!("{}.{} missing in PostgreSQL schema", def.table(), c.name));
            }
        }
        if !names.iter().any(|n| n == "server_seq") {
            return Err(format!("{}.server_seq missing", def.table()));
        }
        let _ = entity(def.name);
    }
    Ok(())
}
