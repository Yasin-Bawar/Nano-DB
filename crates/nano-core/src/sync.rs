//! Offline-first synchronization engine.
//!
//! 1. Check connectivity (`/health`).
//! 2. Push pending local change groups (outbox) to the server.
//! 3. The server validates each group and applies it atomically, or reports a
//!    conflict / rejection. Conflicts are stored locally with both copies;
//!    local data is never thrown away.
//! 4. Pull every server change newer than the local cursor and apply rows that
//!    have no pending local edits.
//! 5. Record the result so the interface can show the synchronization status.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use nano_shared::sync::*;
use nano_shared::{entity, SYNC_PROTOCOL_VERSION};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{new_id, now_ts};
use crate::writer::Writer;

pub const PUSH_GROUP_LIMIT: i64 = 100;
pub const PULL_PAGE: u32 = 500;

/// Network access to the cloud API.
pub trait Transport: Send + Sync {
    fn health(&self) -> ApiResult<HealthResponse>;
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse>;
    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse>;
    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse>;
}

pub type TransportFactory = Box<dyn Fn(&str, Option<String>) -> ApiResult<Box<dyn Transport>> + Send + Sync>;

/// The production transport: HTTPS to the NANO server.
pub fn http_factory() -> TransportFactory {
    Box::new(|url, token| Ok(Box::new(HttpTransport::new(url, token)?) as Box<dyn Transport>))
}

/// Validate and normalise a server URL. HTTPS is required except for a
/// server on the same machine (development / testing).
pub fn normalize_server_url(url: &str) -> ApiResult<String> {
    let url = url.trim().trim_end_matches('/');
    let lower = url.to_ascii_lowercase();
    let local = lower.starts_with("http://localhost") || lower.starts_with("http://127.0.0.1");
    if lower.starts_with("https://") && url.len() > 8 {
        return Ok(url.to_string());
    }
    if local || (lower.starts_with("http://") && std::env::var("NANO_ALLOW_INSECURE_HTTP").as_deref() == Ok("1")) {
        return Ok(url.to_string());
    }
    Err(ApiError::validation("server_url", "آدرس سرور باید با https:// شروع شود"))
}

pub struct HttpTransport {
    base: String,
    token: Option<String>,
    client: reqwest::blocking::Client,
}

impl HttpTransport {
    pub fn new(base_url: &str, token: Option<String>) -> ApiResult<Self> {
        let base = normalize_server_url(base_url)?;
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("NANO-Desktop/", env!("CARGO_PKG_VERSION")))
            .https_only(base.starts_with("https://"))
            .build()
            .map_err(|e| ApiError::internal(format!("http client: {e}")))?;
        Ok(Self { base, token, client })
    }

    fn handle<T: serde::de::DeserializeOwned>(&self, res: reqwest::Result<reqwest::blocking::Response>) -> ApiResult<T> {
        let res = res.map_err(|e| ApiError::network(format!("اتصال به سرور برقرار نشد: {e}")))?;
        let status = res.status();
        if status.is_success() {
            return res.json::<T>().map_err(|e| ApiError::network(format!("پاسخ نامعتبر از سرور: {e}")));
        }
        let body: Option<ApiErrorBody> = res.json().ok();
        let message = body.map(|b| b.message).unwrap_or_else(|| format!("خطای سرور ({status})"));
        Err(match status.as_u16() {
            401 => ApiError::new("DEVICE_UNAUTHORIZED", message),
            403 => ApiError::new("FORBIDDEN", message),
            409 => ApiError::business(message),
            400 | 422 => ApiError::bad_request(message),
            _ => ApiError::network(message),
        })
    }

    fn auth(&self, rb: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        match &self.token {
            Some(t) => rb.bearer_auth(t),
            None => rb,
        }
    }
}

impl Transport for HttpTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        let r = self.client.get(format!("{}/api/v1/health", self.base)).timeout(Duration::from_secs(8)).send();
        self.handle(r)
    }
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        let r = self.client.post(format!("{}/api/v1/devices/register", self.base)).json(req).send();
        self.handle(r)
    }
    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse> {
        let r = self.auth(self.client.post(format!("{}/api/v1/sync/push", self.base))).json(req).send();
        self.handle(r)
    }
    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse> {
        let r = self
            .auth(self.client.get(format!("{}/api/v1/sync/pull", self.base)))
            .query(&[("cursor", cursor.to_string()), ("limit", limit.to_string())])
            .send();
        self.handle(r)
    }
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct SyncReport {
    pub pushed_groups: usize,
    pub applied_groups: usize,
    pub conflicts: usize,
    pub rejected: usize,
    pub pulled_rows: usize,
    pub skipped_rows: usize,
}

pub fn pending_count(conn: &Connection) -> ApiResult<i64> {
    db::scalar_i64(conn, "SELECT count(DISTINCT group_id) FROM sync_outbox", &[])
}

pub fn open_conflicts(conn: &Connection) -> ApiResult<i64> {
    db::scalar_i64(conn, "SELECT count(*) FROM sync_conflicts WHERE resolved_at IS NULL", &[])
}

/// Build the next push batch: whole groups, oldest first.
fn build_batch(conn: &Connection, device_id: &str) -> ApiResult<Option<(PushRequest, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT group_id, min(seq) AS first FROM sync_outbox GROUP BY group_id ORDER BY first LIMIT ?1",
    )?;
    let group_ids: Vec<String> = stmt.query_map([PUSH_GROUP_LIMIT], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if group_ids.is_empty() {
        return Ok(None);
    }
    let max_seq: i64 = db::scalar_i64(conn, "SELECT max(seq) FROM sync_outbox", &[])?;
    let mut groups = Vec::new();
    for gid in group_ids {
        let mut stmt = conn.prepare("SELECT entity, entity_id FROM sync_outbox WHERE group_id = ?1 ORDER BY seq")?;
        let entries: Vec<(String, String)> =
            stmt.query_map([&gid], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut seen = HashSet::new();
        let mut changes = Vec::new();
        for (ent, id) in entries {
            if !seen.insert((ent.clone(), id.clone())) {
                continue;
            }
            if let Some(row) = db::get_row(conn, &ent, &id)? {
                let base_version = row.get("version").and_then(Value::as_i64).unwrap_or(0);
                changes.push(Change { entity: ent, id, base_version, row: Value::Object(row) });
            }
        }
        groups.push(ChangeGroup { group_id: gid, changes });
    }
    Ok(Some((PushRequest { protocol: SYNC_PROTOCOL_VERSION, device_id: device_id.into(), groups }, max_seq)))
}

fn apply_push_results(conn: &Connection, req: &PushRequest, resp: &PushResponse, max_seq: i64, report: &mut SyncReport) -> ApiResult<()> {
    let tx = conn.unchecked_transaction()?;
    let groups: BTreeMap<&str, &ChangeGroup> = req.groups.iter().map(|g| (g.group_id.as_str(), g)).collect();
    for result in &resp.results {
        let Some(group) = groups.get(result.group_id.as_str()) else { continue };
        report.pushed_groups += 1;
        match result.status {
            GroupStatus::Applied => {
                report.applied_groups += 1;
                for a in &result.applied {
                    let Some(def) = entity(&a.entity) else { continue };
                    tx.execute(
                        &format!("UPDATE {} SET version = ?1, server_seq = max(server_seq, ?2) WHERE id = ?3", def.table()),
                        params![a.version, a.server_seq, a.id],
                    )?;
                }
                tx.execute("DELETE FROM sync_outbox WHERE group_id = ?1 AND seq <= ?2", params![result.group_id, max_seq])?;
                for c in &group.changes {
                    mark_synced_if_clean(&tx, &c.entity, &c.id)?;
                }
            }
            GroupStatus::Conflict | GroupStatus::Rejected => {
                if result.status == GroupStatus::Conflict {
                    report.conflicts += 1;
                } else {
                    report.rejected += 1;
                }
                let kind = if result.status == GroupStatus::Conflict { "conflict" } else { "rejected" };
                tx.execute(
                    "INSERT INTO sync_conflicts(id, group_id, kind, message, local_rows, server_rows, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        new_id(),
                        result.group_id,
                        kind,
                        result.message,
                        serde_json::to_string(&group.changes)?,
                        serde_json::to_string(&result.server_rows)?,
                        now_ts()
                    ],
                )?;
                tx.execute("DELETE FROM sync_outbox WHERE group_id = ?1 AND seq <= ?2", params![result.group_id, max_seq])?;
                for c in &group.changes {
                    if let Some(def) = entity(&c.entity) {
                        tx.execute(&format!("UPDATE {} SET sync_state = 'conflict' WHERE id = ?1", def.table()), [&c.id])?;
                    }
                }
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn mark_synced_if_clean(conn: &Connection, entity_name: &str, id: &str) -> ApiResult<()> {
    let remaining = db::scalar_i64(
        conn,
        "SELECT count(*) FROM sync_outbox WHERE entity = ?1 AND entity_id = ?2",
        &[entity_name.to_string().into(), id.to_string().into()],
    )?;
    if remaining == 0 {
        if let Some(def) = entity(entity_name) {
            conn.execute(
                &format!("UPDATE {} SET sync_state = 'synced' WHERE id = ?1 AND sync_state = 'pending'", def.table()),
                [id],
            )?;
        }
    }
    Ok(())
}

/// Keep only registry columns from a server row.
fn sanitize_row(entity_name: &str, row: &Value) -> Option<Map<String, Value>> {
    let def = entity(entity_name)?;
    let obj = row.as_object()?;
    let mut out = Map::new();
    for c in def.all_columns() {
        out.insert(c.name.to_string(), obj.get(c.name).cloned().unwrap_or(Value::Null));
    }
    out.get("id")?.as_str()?;
    Some(out)
}

/// Apply one page of server changes. Rows with local pending edits or open
/// conflicts are never overwritten.
pub fn apply_pull(conn: &Connection, resp: &PullResponse, report: &mut SyncReport) -> ApiResult<()> {
    let tx = conn.unchecked_transaction()?;
    for ch in &resp.changes {
        let Some(def) = entity(&ch.entity) else { continue };
        let Some(row) = sanitize_row(&ch.entity, &ch.row) else { continue };
        let id = row["id"].as_str().unwrap_or_default().to_string();
        match db::get_sync_state(&tx, &ch.entity, &id)?.as_deref() {
            Some("pending") | Some("conflict") => {
                report.skipped_rows += 1;
                continue;
            }
            _ => {}
        }
        db::upsert_row(&tx, def, &row, "synced", Some(ch.server_seq))?;
        report.pulled_rows += 1;
    }
    db::meta_set(&tx, "pull_cursor", Some(&resp.next_cursor.to_string()))?;
    tx.commit()?;
    Ok(())
}

/// Run one full synchronization cycle.
pub fn run(conn: &Mutex<Connection>, transport: &dyn Transport, device_id: &str) -> ApiResult<SyncReport> {
    let health = transport.health()?;
    if health.protocol != SYNC_PROTOCOL_VERSION {
        return Err(ApiError::new("PROTOCOL", "نسخه سرور با این برنامه سازگار نیست. لطفاً برنامه را به‌روزرسانی کنید."));
    }
    let mut report = SyncReport::default();

    // Push: loop until the outbox is empty (bounded to avoid endless loops).
    for _ in 0..50 {
        let batch = {
            let c = conn.lock().unwrap();
            build_batch(&c, device_id)?
        };
        let Some((req, max_seq)) = batch else { break };
        let resp = transport.push(&req)?;
        let c = conn.lock().unwrap();
        apply_push_results(&c, &req, &resp, max_seq, &mut report)?;
    }

    // Pull.
    for _ in 0..10_000 {
        let cursor: i64 = {
            let c = conn.lock().unwrap();
            db::meta_get(&c, "pull_cursor")?.and_then(|s| s.parse().ok()).unwrap_or(0)
        };
        let resp = transport.pull(cursor, PULL_PAGE)?;
        let c = conn.lock().unwrap();
        apply_pull(&c, &resp, &mut report)?;
        if !resp.has_more || resp.next_cursor <= cursor {
            break;
        }
    }

    let c = conn.lock().unwrap();
    db::meta_set(&c, "last_sync_at", Some(&now_ts()))?;
    db::meta_set(&c, "last_sync_error", None)?;
    db::meta_set(&c, "last_report", Some(&serde_json::to_string(&report)?))?;
    Ok(report)
}

/// List unresolved (and recently resolved) conflicts.
pub fn list_conflicts(conn: &Connection, include_resolved: bool) -> ApiResult<Vec<Value>> {
    let sql = if include_resolved {
        "SELECT * FROM sync_conflicts ORDER BY created_at DESC LIMIT 500"
    } else {
        "SELECT * FROM sync_conflicts WHERE resolved_at IS NULL ORDER BY created_at"
    };
    let mut rows = db::query_json(conn, sql, &[], None)?;
    for r in rows.iter_mut() {
        for k in ["local_rows", "server_rows"] {
            if let Some(Value::String(s)) = r.get(k) {
                let parsed: Value = serde_json::from_str(s).unwrap_or(Value::Null);
                r[k] = parsed;
            }
        }
    }
    Ok(rows)
}

/// Resolve a conflict.
///
/// * `mine`   – keep the local copy: it is re-sent based on the server's
///              current version, so it overwrites the server copy after
///              validation.
/// * `server` – accept the server copy. Rows that never reached the server are
///              hidden locally (marked deleted and `discarded`); their full
///              content remains in the conflict record.
pub fn resolve_conflict(conn: &Connection, ctx: &Ctx, conflict_id: &str, resolution: &str) -> ApiResult<()> {
    let row = db::query_one(
        conn,
        "SELECT local_rows, server_rows, resolved_at FROM sync_conflicts WHERE id = ?1",
        &[conflict_id.to_string().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("مورد تعارض پیدا نشد"))?;
    if !row["resolved_at"].is_null() {
        return Err(ApiError::business("این تعارض قبلاً حل شده است"));
    }
    let local: Vec<Change> = serde_json::from_str(row["local_rows"].as_str().unwrap_or("[]"))?;
    let server: Vec<ServerRow> = serde_json::from_str(row["server_rows"].as_str().unwrap_or("[]"))?;
    let server_of = |ent: &str, id: &str| {
        server.iter().find(|s| s.entity == ent && s.row.get("id").and_then(Value::as_str) == Some(id))
    };

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    match resolution {
        "mine" => {
            for c in &local {
                let Some(def) = entity(&c.entity) else { continue };
                let server_version = server_of(&c.entity, &c.id)
                    .and_then(|s| s.row.get("version").and_then(Value::as_i64))
                    .unwrap_or(c.base_version);
                if db::get_row(&tx, &c.entity, &c.id)?.is_none() {
                    // The row only exists in the conflict record: restore it.
                    if let Some(m) = c.row.as_object() {
                        db::upsert_row(&tx, def, m, "pending", None)?;
                    }
                }
                tx.execute(
                    &format!("UPDATE {} SET version = ?1, sync_state = 'pending' WHERE id = ?2", def.table()),
                    params![server_version, c.id],
                )?;
                tx.execute(
                    "INSERT INTO sync_outbox(group_id, entity, entity_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![w.group_id, c.entity, c.id, now_ts()],
                )?;
            }
        }
        "server" => {
            for c in &local {
                let Some(def) = entity(&c.entity) else { continue };
                match server_of(&c.entity, &c.id).and_then(|s| sanitize_row(&c.entity, &s.row).map(|r| (r, s.server_seq))) {
                    Some((srow, seq)) => db::upsert_row(&tx, def, &srow, "synced", Some(seq))?,
                    None => {
                        tx.execute(
                            &format!("UPDATE {} SET deleted = 1, sync_state = 'discarded' WHERE id = ?1", def.table()),
                            [&c.id],
                        )?;
                    }
                }
                tx.execute("DELETE FROM sync_outbox WHERE entity = ?1 AND entity_id = ?2", params![c.entity, c.id])?;
            }
        }
        _ => return Err(ApiError::bad_request("روش حل تعارض نامعتبر است")),
    }
    tx.execute(
        "UPDATE sync_conflicts SET resolved_at = ?2, resolution = ?3, resolved_by = ?4 WHERE id = ?1",
        params![conflict_id, now_ts(), resolution, ctx.username],
    )?;
    w.audit("sync.conflict_resolved", "sync_conflicts", conflict_id, json!({ "resolution": resolution }))?;
    tx.commit()?;
    Ok(())
}
