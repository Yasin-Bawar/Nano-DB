//! Offline-first synchronization engine.
//!
//! 1. Check connectivity (`nano_health`).
//! 2. Push pending local change groups (outbox) to the server.
//! 3. The server validates each group and applies it atomically, or reports a
//!    conflict / rejection. Conflicts are stored locally with both copies;
//!    local data is never thrown away.
//! 4. Pull every server change newer than the local cursor and apply rows that
//!    have no pending local edits.
//! 5. Record the result so the interface can show the synchronization status.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use nano_shared::sync::*;
use nano_shared::entities::{EntityDef, ENTITIES};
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

/// Network access to the online database.
pub trait Transport: Send + Sync {
    fn health(&self) -> ApiResult<HealthResponse>;
    fn list_shops(&self) -> ApiResult<Vec<ShopInfo>>;
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse>;
    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse>;
    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse>;
}

/// Where the online database is: the Supabase project URL and its public
/// (anon / publishable) API key. Neither is a secret: the key only allows
/// calling the `nano_*` functions, which check each computer's device key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub url: String,
    pub api_key: String,
}

/// Built into the application at compile time (`NANO_SUPABASE_URL`,
/// `NANO_SUPABASE_KEY`), so the shop does not have to type them.
pub fn builtin_endpoint() -> Option<Endpoint> {
    let url = option_env!("NANO_SUPABASE_URL").unwrap_or("").trim();
    let key = option_env!("NANO_SUPABASE_KEY").unwrap_or("").trim();
    (!url.is_empty() && !key.is_empty()).then(|| Endpoint { url: url.into(), api_key: key.into() })
}

impl Endpoint {
    /// Validate user-supplied settings. The secret (service_role) key gives
    /// full access to the database and must never be stored in the app.
    pub fn new(url: &str, api_key: &str) -> ApiResult<Endpoint> {
        let url = normalize_server_url(url)?;
        let key = api_key.trim();
        if key.is_empty() {
            return Err(ApiError::validation("api_key", "کلید عمومی (anon / publishable) پروژه را وارد کنید"));
        }
        if is_secret_key(key) {
            return Err(ApiError::validation(
                "api_key",
                "این کلید محرمانه (service_role / secret) است و نباید در برنامه استفاده شود. کلید anon یا publishable را وارد کنید.",
            ));
        }
        Ok(Endpoint { url, api_key: key.to_string() })
    }
}

/// Secret Supabase keys: new-style `sb_secret_...`, or a legacy JWT with the
/// `service_role` role.
pub fn is_secret_key(key: &str) -> bool {
    use base64::Engine;
    if key.starts_with("sb_secret_") {
        return true;
    }
    let mut parts = key.split('.');
    if let (Some(_), Some(payload), Some(_)) = (parts.next(), parts.next(), parts.next()) {
        if let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')) {
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                return v.get("role").and_then(Value::as_str) == Some("service_role");
            }
        }
    }
    false
}

pub type TransportFactory = Box<dyn Fn(&Endpoint, Option<String>) -> ApiResult<Box<dyn Transport>> + Send + Sync>;

/// The production transport: HTTPS to the Supabase project.
pub fn supabase_factory() -> TransportFactory {
    Box::new(|ep, token| Ok(Box::new(SupabaseTransport::new(ep, token)?) as Box<dyn Transport>))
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

/// Calls the `public.nano_*` functions through the Supabase Data API
/// (`POST {project}/rest/v1/rpc/<function>`).
pub struct SupabaseTransport {
    rpc_base: String,
    api_key: String,
    token: Option<String>,
    client: reqwest::blocking::Client,
}

/// Error body of the Supabase Data API (PostgREST).
#[derive(serde::Deserialize)]
struct RestError {
    #[serde(default)]
    message: Option<String>,
}

/// `{"ok": false, "code": ..., "message": ...}` returned by nano_join / nano_create_shop.
#[derive(serde::Deserialize)]
struct Refusal {
    ok: bool,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

impl SupabaseTransport {
    pub fn new(ep: &Endpoint, token: Option<String>) -> ApiResult<Self> {
        let base = normalize_server_url(&ep.url)?;
        // A project URL gets the Data API path; a URL that already has a path
        // (a self-hosted PostgREST, tests) is used as given.
        let has_path = base.splitn(4, '/').nth(3).is_some_and(|p| !p.is_empty());
        let rpc_base = if has_path { format!("{base}/rpc") } else { format!("{base}/rest/v1/rpc") };
        Self::with_rpc_base(rpc_base, ep.api_key.clone(), token)
    }

    pub fn with_rpc_base(rpc_base: String, api_key: String, token: Option<String>) -> ApiResult<Self> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(90))
            .user_agent(concat!("NANO-Desktop/", env!("CARGO_PKG_VERSION")))
            .https_only(rpc_base.starts_with("https://"))
            .build()
            .map_err(|e| ApiError::internal(format!("http client: {e}")))?;
        Ok(Self { rpc_base, api_key, token, client })
    }

    fn call<T: serde::de::DeserializeOwned>(&self, function: &str, body: Value, timeout: Option<Duration>) -> ApiResult<T> {
        let mut rb = self
            .client
            .post(format!("{}/{function}", self.rpc_base))
            .header("apikey", &self.api_key)
            .json(&json!({ "body": body }));
        // Legacy anon keys are JWTs and also go in Authorization; new
        // publishable keys must not.
        if self.api_key.starts_with("eyJ") {
            rb = rb.bearer_auth(&self.api_key);
        }
        if let Some(t) = &self.token {
            rb = rb.header("x-nano-device-token", t);
        }
        if let Some(t) = timeout {
            rb = rb.timeout(t);
        }
        let res = rb.send().map_err(|e| ApiError::network(format!("اتصال به سرور برقرار نشد: {e}")))?;
        let status = res.status();
        if status.is_success() {
            return res.json::<T>().map_err(|e| ApiError::network(format!("پاسخ نامعتبر از سرور: {e}")));
        }
        let body: Option<RestError> = res.json().ok();
        let message = body.and_then(|b| b.message).unwrap_or_else(|| format!("خطای سرور ({status})"));
        Err(match status.as_u16() {
            401 => ApiError::new("DEVICE_UNAUTHORIZED", message),
            403 => ApiError::new("FORBIDDEN", message),
            404 if message.starts_with("Could not find the function") => {
                ApiError::new("SERVER_NOT_READY", "پایگاه داده آنلاین هنوز آماده نشده است (فایل‌های supabase/migrations اجرا نشده‌اند).")
            }
            404 | 409 => ApiError::business(message),
            400 | 422 => ApiError::bad_request(message),
            _ => ApiError::network(message),
        })
    }
}

impl Transport for SupabaseTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        self.call("nano_health", json!({}), Some(Duration::from_secs(10)))
    }
    fn list_shops(&self) -> ApiResult<Vec<ShopInfo>> {
        self.call("nano_shops", json!({}), Some(Duration::from_secs(20)))
    }
    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        let function = if req.shop_id.is_some() { "nano_join" } else { "nano_create_shop" };
        let v: Value = self.call(function, serde_json::to_value(req)?, None)?;
        if let Ok(r) = serde_json::from_value::<Refusal>(v.clone()) {
            if !r.ok {
                let message = r.message.unwrap_or_else(|| "درخواست رد شد".into());
                return Err(match r.code.as_deref() {
                    Some("UNAUTHORIZED") => ApiError::new("DEVICE_UNAUTHORIZED", message),
                    Some("TOO_MANY") => ApiError::new("TOO_MANY_ATTEMPTS", message),
                    _ => ApiError::business(message),
                });
            }
        }
        serde_json::from_value(v).map_err(|e| ApiError::network(format!("پاسخ نامعتبر از سرور: {e}")))
    }
    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse> {
        self.call("nano_push", serde_json::to_value(req)?, None)
    }
    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse> {
        self.call("nano_pull", json!({ "cursor": cursor, "limit": limit }), None)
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

/// The next push batch, plus the outbox groups each pushed group stands for.
struct Batch {
    req: PushRequest,
    max_seq: i64,
    members: HashMap<String, Vec<String>>,
}

/// Build the next push batch: whole groups, oldest first.
///
/// The outbox records which rows changed, and a row is always sent as it is
/// now. When a later operation changed a row again (a battery created, then
/// fitted to a new bicycle), its earlier group would carry a reference to a
/// row that only a later group creates. Groups that share a row are
/// therefore merged and applied together, which keeps every group valid on
/// its own on the server.
fn build_batch(conn: &Connection, device_id: &str) -> ApiResult<Option<Batch>> {
    let mut stmt = conn.prepare("SELECT seq, group_id, entity, entity_id FROM sync_outbox ORDER BY seq")?;
    let entries: Vec<(i64, String, String, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    if entries.is_empty() {
        return Ok(None);
    }
    let max_seq = entries.iter().map(|e| e.0).max().unwrap_or(0);

    // Union-find over groups, joined through shared rows.
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut order: Vec<&str> = Vec::new();
    for (_, gid, _, _) in &entries {
        if !index.contains_key(gid.as_str()) {
            index.insert(gid, order.len());
            order.push(gid);
        }
    }
    let mut parent: Vec<usize> = (0..order.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut owner: HashMap<(&str, &str), usize> = HashMap::new();
    for (_, gid, ent, id) in &entries {
        let g = index[gid.as_str()];
        if let Some(&other) = owner.get(&(ent.as_str(), id.as_str())) {
            let (a, b) = (find(&mut parent, g), find(&mut parent, other));
            if a != b {
                // Keep the older group as the root so the merged group keeps its place.
                let (keep, drop) = if a < b { (a, b) } else { (b, a) };
                parent[drop] = keep;
            }
        } else {
            owner.insert((ent, id), g);
        }
    }

    let mut members: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for (i, gid) in order.iter().enumerate() {
        let r = find(&mut parent, i);
        if r == i {
            if roots.len() as i64 >= PUSH_GROUP_LIMIT {
                continue;
            }
            roots.push(r);
        }
        members.entry(order[r].to_string()).or_default().push(gid.to_string());
    }
    members.retain(|root, _| roots.iter().any(|&r| order[r] == root));

    let mut rows: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut seen = HashSet::new();
    for (_, gid, ent, id) in &entries {
        let root = order[find(&mut parent, index[gid.as_str()])];
        if members.contains_key(root) && seen.insert((ent.as_str(), id.as_str())) {
            rows.entry(root.to_string()).or_default().push((ent.clone(), id.clone()));
        }
    }

    let mut groups = Vec::new();
    for r in roots {
        let gid = order[r].to_string();
        let mut changes = Vec::new();
        for (ent, id) in rows.remove(&gid).unwrap_or_default() {
            if let Some(row) = db::get_row(conn, &ent, &id)? {
                let base_version = row.get("version").and_then(Value::as_i64).unwrap_or(0);
                changes.push(Change { entity: ent, id, base_version, row: Value::Object(row) });
            }
        }
        groups.push(ChangeGroup { group_id: gid, changes });
    }
    Ok(Some(Batch { req: PushRequest { protocol: SYNC_PROTOCOL_VERSION, device_id: device_id.into(), groups }, max_seq, members }))
}

/// Remove the outbox entries a pushed group stands for.
fn clear_outbox(conn: &Connection, batch: &Batch, group_id: &str) -> ApiResult<()> {
    let own = vec![group_id.to_string()];
    for gid in batch.members.get(group_id).unwrap_or(&own) {
        conn.execute("DELETE FROM sync_outbox WHERE group_id = ?1 AND seq <= ?2", params![gid, batch.max_seq])?;
    }
    Ok(())
}

fn apply_push_results(conn: &Connection, batch: &Batch, resp: &PushResponse, report: &mut SyncReport) -> ApiResult<()> {
    let req = &batch.req;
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
                clear_outbox(&tx, batch, &result.group_id)?;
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
                clear_outbox(&tx, batch, &result.group_id)?;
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

/// Keep the shop's identity and notification channel announced by the server.
fn remember_shop(conn: &Connection, resp: &PullResponse) -> ApiResult<()> {
    for (key, value) in [("shop_id", &resp.shop_id), ("shop_name", &resp.shop_name), ("realtime_topic", &resp.realtime_topic)] {
        if let Some(v) = value.as_deref().filter(|v| !v.is_empty()) {
            if db::meta_get(conn, key)?.as_deref() != Some(v) {
                db::meta_set(conn, key, Some(v))?;
            }
        }
    }
    Ok(())
}

fn server_restored_error() -> ApiError {
    ApiError::new(
        "SERVER_RESTORED",
        "اطلاعات سرور مرکزی از یک نسخه پشتیبان قدیمی‌تر بازگردانی شده است. همگام‌سازی برای حفاظت از اطلاعات متوقف شد. مدیر باید در صفحه همگام‌سازی «ارسال دوباره اطلاعات به سرور» را اجرا کند.",
    )
}

/// Recovery after the server database was restored from an older backup.
///
/// Every local row is compared with what the server has now. Rows the server
/// lost (or whose latest version it lost) are queued again, based on the
/// version the server has; rows changed on the server since are taken from
/// it. Unsynchronized local changes are never deleted or overwritten: the
/// normal synchronization that follows uploads them, and anything the server
/// refuses shows up as a conflict for a person to decide.
/// Returns the number of rows queued.
pub fn recover_after_server_restore(conn: &Mutex<Connection>, transport: &dyn Transport) -> ApiResult<usize> {
    // 1. Read the server's current state.
    let mut server: HashMap<(String, String), (i64, i64, Map<String, Value>)> = HashMap::new();
    let mut latest = 0i64;
    let mut cursor = 0i64;
    let mut epoch = None;
    for _ in 0..100_000 {
        let resp = transport.pull(cursor, PULL_PAGE)?;
        latest = resp.latest_seq.unwrap_or(latest).max(resp.next_cursor);
        epoch = resp.epoch.clone().or(epoch);
        for ch in &resp.changes {
            if let Some(row) = sanitize_row(&ch.entity, &ch.row) {
                let id = row["id"].as_str().unwrap_or_default().to_string();
                let v = row.get("version").and_then(Value::as_i64).unwrap_or(0);
                server.insert((ch.entity.clone(), id), (v, ch.server_seq, row));
            }
        }
        if !resp.has_more || resp.next_cursor <= cursor {
            break;
        }
        cursor = resp.next_cursor;
    }

    // 2. Compare every local row with the server, parents before children
    //    (registry order). Re-queue what the server lost; take what the
    //    server has that is newer or missing here.
    let c = conn.lock().unwrap();
    let tx = c.unchecked_transaction()?;
    let mut queued = 0usize;
    // Bicycles and batteries reference each other, so they travel together.
    let paired_group = new_id();
    for def in ENTITIES {
        let rows: Vec<(String, i64, String)> = {
            let mut stmt = tx.prepare(&format!("SELECT id, version, sync_state FROM {} ORDER BY server_seq", def.table()))?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
            rows
        };
        let mut local_ids = HashSet::new();
        for (id, local_version, state) in rows {
            local_ids.insert(id.clone());
            let srv = server.get(&(def.name.to_string(), id.clone()));
            match state.as_str() {
                "pending" => {
                    // Already queued: only rebase it if the server lost the
                    // version it was based on. A newer server version is a real
                    // conflict and is left for the normal conflict handling.
                    let server_version = srv.map(|s| s.0).unwrap_or(0);
                    if server_version < local_version {
                        tx.execute(&format!("UPDATE {} SET version = ?1 WHERE id = ?2", def.table()), params![server_version, id])?;
                    }
                    continue;
                }
                "synced" => {}
                // Open conflicts and discarded rows wait for a person.
                _ => continue,
            }
            if let Some((v, seq, srow)) = srv {
                let local = db::get_row(&tx, def.name, &id)?.unwrap_or_default();
                if same_content(def, &local, srow) {
                    // The server has the same content (perhaps sent again by another computer).
                    tx.execute(&format!("UPDATE {} SET version = ?1, server_seq = ?2 WHERE id = ?3", def.table()), params![v, seq, id])?;
                    continue;
                }
                if *v >= local_version {
                    // Changed on the server after this computer last saw it.
                    db::upsert_row(&tx, def, srow, "synced", Some(*seq))?;
                    continue;
                }
            }
            // The server lost this row or its latest version: send it again,
            // based on the version the server has now.
            let base = srv.map(|s| s.0).unwrap_or(0);
            tx.execute(
                &format!("UPDATE {} SET version = ?1, sync_state = 'pending', server_seq = 0 WHERE id = ?2", def.table()),
                params![base, id],
            )?;
            // One group per row, so a refused row does not hold back the others.
            let group = if matches!(def.name, "bicycles" | "batteries") { paired_group.clone() } else { new_id() };
            tx.execute(
                "INSERT INTO sync_outbox(group_id, entity, entity_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![group, def.name, id, now_ts()],
            )?;
            queued += 1;
        }
        // Rows only the server has (sent by other computers after their recovery).
        for ((ent, id), (_, seq, srow)) in &server {
            if ent == def.name && !local_ids.contains(id) {
                db::upsert_row(&tx, def, srow, "synced", Some(*seq))?;
            }
        }
    }
    if let Some(epoch) = &epoch {
        db::meta_set(&tx, "server_epoch", Some(epoch))?;
    }
    db::meta_set(&tx, "pull_cursor", Some(&latest.to_string()))?;
    tx.commit()?;
    Ok(queued)
}

/// Compare the business columns of a local row and a server row.
fn same_content(def: &EntityDef, local: &Map<String, Value>, server: &Map<String, Value>) -> bool {
    def.columns.iter().chain(std::iter::once(&nano_shared::entities::Col { name: "deleted", kind: nano_shared::entities::ColKind::Bool })).all(|c| {
        let a = local.get(c.name).unwrap_or(&Value::Null);
        let b = server.get(c.name).unwrap_or(&Value::Null);
        match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-9,
            _ => match (a, b) {
                (Value::Bool(x), Value::Number(n)) | (Value::Number(n), Value::Bool(x)) => n.as_i64() == Some(*x as i64),
                _ => a == b,
            },
        }
    })
}

/// Run one full synchronization cycle.
pub fn run(conn: &Mutex<Connection>, transport: &dyn Transport, device_id: &str) -> ApiResult<SyncReport> {
    let health = transport.health()?;
    if health.protocol != SYNC_PROTOCOL_VERSION {
        return Err(ApiError::new("PROTOCOL", "نسخه سرور با این برنامه سازگار نیست. لطفاً برنامه را به‌روزرسانی کنید."));
    }
    let mut report = SyncReport::default();

    // A server restored from an older backup has forgotten changes this
    // computer already received. Stop before pushing or pulling anything so
    // nothing is overwritten; an administrator runs the recovery.
    let (cursor, known_epoch) = {
        let c = conn.lock().unwrap();
        (db::meta_get(&c, "pull_cursor")?.and_then(|s| s.parse::<i64>().ok()).unwrap_or(0), db::meta_get(&c, "server_epoch")?)
    };
    let probe = transport.pull(cursor, 1)?;
    if let (Some(known), Some(now)) = (&known_epoch, &probe.epoch) {
        if known != now {
            return Err(server_restored_error());
        }
    }
    // Fallback when the operator did not run `select nano.mark_restored()`.
    if cursor > 0 && probe.latest_seq.is_some_and(|latest| latest < cursor) {
        return Err(server_restored_error());
    }
    if known_epoch.is_none() {
        if let Some(epoch) = &probe.epoch {
            db::meta_set(&conn.lock().unwrap(), "server_epoch", Some(epoch))?;
        }
    }

    // Push: loop until the outbox is empty (bounded to avoid endless loops).
    for _ in 0..50 {
        let batch = {
            let c = conn.lock().unwrap();
            build_batch(&c, device_id)?
        };
        let Some(batch) = batch else { break };
        let resp = transport.push(&batch.req)?;
        let c = conn.lock().unwrap();
        apply_push_results(&c, &batch, &resp, &mut report)?;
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
        remember_shop(&c, &resp)?;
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
                let mut parsed: Value = serde_json::from_str(s).unwrap_or(Value::Null);
                // Password hashes never leave the core, not even in conflicts.
                if let Some(list) = parsed.as_array_mut() {
                    for item in list {
                        if let Some(row) = item.get_mut("row").and_then(Value::as_object_mut) {
                            row.remove("password_hash");
                            row.remove("password_bcrypt");
                        }
                    }
                }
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
