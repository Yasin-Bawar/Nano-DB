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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use nano_shared::sync::*;
use nano_shared::entities::{entities_for, Domain, EntityDef};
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

/// Largest push body this computer will build. Most rows are a few hundred
/// bytes, but an invoice attachment carries a base64 image, so a hundred groups
/// could otherwise exceed the server's request limit. Whatever does not fit
/// stays in the outbox and goes out on the next round of the push loop.
pub const PUSH_BYTE_BUDGET: usize = 8 * 1024 * 1024;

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
    // A PostgreSQL connection string is not an address to be normalised: the
    // scheme carries its own credentials and options, and trimming or
    // lower-casing it would change what it means. It is always encrypted in
    // transit, so the HTTPS rule below has nothing to add.
    if crate::pg::is_postgres_url(url) {
        return Ok(url.to_string());
    }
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

/// The production transport for NANO Parts Manager: Supabase, with no service
/// of our own in between.
///
/// Supabase is PostgreSQL with an HTTP front end, so the server half of the
/// protocol lives in the database as four functions (`db/supabase/migrations`)
/// and this type is a thin RPC client for them. The wire types are the same
/// ones the axum server uses, so everything above this — the outbox, group
/// merging, conflict storage, the restore recovery — is shared with NANO Sales
/// and is not duplicated.
///
/// Errors come back as PostgREST error objects; the SQLSTATE the function
/// raised is mapped to the same error codes `HttpTransport` produces, so the
/// user interface cannot tell the two backends apart.
pub struct SupabaseTransport {
    rpc_base: String,
    anon_key: String,
    device_token: Option<String>,
    client: reqwest::blocking::Client,
}

/// Turn a Supabase project URL into the RPC base, accepting either form so an
/// operator can paste what the dashboard shows them.
fn supabase_rpc_base(url: &str) -> ApiResult<String> {
    let base = normalize_server_url(url)?;
    let base = base.trim_end_matches("/rest/v1/rpc").trim_end_matches("/rest/v1").trim_end_matches('/');
    Ok(format!("{base}/rest/v1/rpc"))
}

impl SupabaseTransport {
    /// `token` carries the project's anon key and this computer's device token
    /// as `anon_key|device_token`; the device token is absent until the
    /// computer has registered. They travel together because the core's
    /// `TransportFactory` passes exactly one secret.
    pub fn new(url: &str, token: Option<String>) -> ApiResult<Self> {
        let (anon_key, device_token) = match token.as_deref() {
            Some(t) => match t.split_once('|') {
                Some((key, dev)) => (key.to_string(), Some(dev.to_string()).filter(|d| !d.is_empty())),
                None => (t.to_string(), None),
            },
            None => (String::new(), None),
        };
        if anon_key.is_empty() {
            return Err(ApiError::validation("anon_key", "کلید عمومی Supabase وارد نشده است"));
        }
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(90))
            .user_agent(concat!("NANO-Parts/", env!("CARGO_PKG_VERSION")))
            .https_only(url.trim().to_ascii_lowercase().starts_with("https://"))
            .build()
            .map_err(|e| ApiError::internal(format!("http client: {e}")))?;
        Ok(Self { rpc_base: supabase_rpc_base(url)?, anon_key, device_token, client })
    }

    fn call<T: serde::de::DeserializeOwned>(&self, function: &str, body: Value) -> ApiResult<T> {
        let res = self
            .client
            .post(format!("{}/{function}", self.rpc_base))
            .header("apikey", &self.anon_key)
            .bearer_auth(&self.anon_key)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .map_err(|e| ApiError::network(format!("اتصال به سرور برقرار نشد: {e}")))?;

        let status = res.status();
        let text = res.text().map_err(|e| ApiError::network(format!("پاسخ نامعتبر از سرور: {e}")))?;
        if status.is_success() {
            return serde_json::from_str::<T>(&text)
                .map_err(|e| ApiError::network(format!("پاسخ نامعتبر از سرور: {e}")));
        }
        Err(supabase_error(status.as_u16(), &text))
    }
}

/// Map a PostgREST error body onto the same codes the axum transport returns,
/// so the screens that read them need no second branch.
fn supabase_error(status: u16, body: &str) -> ApiError {
    #[derive(serde::Deserialize)]
    struct Body {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        hint: Option<String>,
    }
    let parsed: Option<Body> = serde_json::from_str(body).ok();
    let sqlstate = parsed.as_ref().and_then(|b| b.code.clone()).unwrap_or_default();
    let message = parsed
        .as_ref()
        .and_then(|b| b.message.clone().or_else(|| b.hint.clone()))
        .unwrap_or_else(|| format!("خطای سرور ({status})"));
    match sqlstate.as_str() {
        // `insufficient_privilege` is what the functions raise for an unknown
        // or revoked device, which is the one error the UI acts on by offering
        // to register again.
        "42501" => ApiError::new("DEVICE_UNAUTHORIZED", message),
        "0A000" => ApiError::new("PROTOCOL", message),
        "22023" => ApiError::bad_request(message),
        _ => match status {
            401 | 403 => ApiError::new("DEVICE_UNAUTHORIZED", message),
            400 | 422 => ApiError::bad_request(message),
            _ => ApiError::network(message),
        },
    }
}

impl Transport for SupabaseTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        self.call("sync_health", json!({}))
    }

    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        self.call("sync_register", json!({ "payload": req }))
    }

    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse> {
        self.call("sync_push", json!({ "token": self.device_token, "payload": req }))
    }

    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse> {
        self.call("sync_pull", json!({ "token": self.device_token, "cursor_seq": cursor, "lim": limit }))
    }
}

/// The production transport for the warehouse application.
pub fn supabase_factory() -> TransportFactory {
    Box::new(|url, token| Ok(Box::new(SupabaseTransport::new(url, token)?) as Box<dyn Transport>))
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
    let mut budget = PUSH_BYTE_BUDGET;
    for r in roots {
        let gid = order[r].to_string();
        let mut changes = Vec::new();
        let mut size = 0usize;
        for (ent, id) in rows.remove(&gid).unwrap_or_default() {
            if let Some(row) = db::get_row(conn, &ent, &id)? {
                let base_version = row.get("version").and_then(Value::as_i64).unwrap_or(0);
                let row = Value::Object(row);
                size += row.to_string().len();
                changes.push(Change { entity: ent, id, base_version, row });
            }
        }
        // A group is atomic, so it is never split: the first group is always
        // sent, however large, and the budget only stops the ones after it.
        if !groups.is_empty() && size > budget {
            break;
        }
        budget = budget.saturating_sub(size);
        groups.push(ChangeGroup { group_id: gid, changes });
    }
    // Only the groups that fit may be reported as sent, or the rest would be
    // cleared from the outbox without ever reaching the server.
    let sent: std::collections::HashSet<&str> = groups.iter().map(|g| g.group_id.as_str()).collect();
    members.retain(|root, _| sent.contains(root.as_str()));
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
pub fn recover_after_server_restore(conn: &Mutex<Connection>, transport: &dyn Transport, app: Domain) -> ApiResult<usize> {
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
    for def in entities_for(app) {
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
            let group = new_id();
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
    // Fallback when the operator did not run `nano-server mark-restored`.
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
/// Where an entity's rows point, so a child is never sent without its parent.
///
/// The central database declares these as deferred foreign keys, which are
/// checked once per group rather than per row -- so a parent and its children
/// land together inside one group whatever order they are listed in, but a
/// child sent in a group of its own is refused while its parent is still
/// waiting in another.
const PARENTS: &[(&str, &[(&str, &str)])] = &[
    ("invoices", &[("customer_id", "customers"), ("current_owner_id", "customers"), ("seller_id", "users")]),
    ("free_service_visits", &[("invoice_id", "invoices"), ("customer_id", "customers")]),
    (
        "ownership_transfers",
        &[("invoice_id", "invoices"), ("from_customer_id", "customers"), ("to_customer_id", "customers")],
    ),
    ("repair_jobs", &[("customer_id", "customers")]),
    ("repair_problems", &[("job_id", "repair_jobs")]),
];

fn parents_of(entity_name: &str) -> &'static [(&'static str, &'static str)] {
    PARENTS.iter().find(|(e, _)| *e == entity_name).map(|(_, p)| *p).unwrap_or(&[])
}

/// Registry position, so rows go into a group parents first.
fn registry_rank(entity_name: &str) -> usize {
    nano_shared::entities::ENTITIES.iter().position(|d| d.name == entity_name).unwrap_or(usize::MAX)
}

/// Restore one conflict's rows and say which to send, without committing.
///
/// The caller owns the transaction and the group, so that answering many
/// conflicts at once puts every row into one group: the server then applies
/// them in a single step and a parent cannot be refused for arriving after its
/// own child.
fn resolve_into(
    tx: &rusqlite::Transaction<'_>,
    ctx: &Ctx,
    conflict_id: &str,
    resolution: &str,
    queue: &mut Vec<(String, String)>,
) -> ApiResult<()> {
    let row = db::query_one(
        tx,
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

    match resolution {
        "mine" => {
            for c in &local {
                let Some(def) = entity(&c.entity) else { continue };
                let server_version = server_of(&c.entity, &c.id)
                    .and_then(|s| s.row.get("version").and_then(Value::as_i64))
                    .unwrap_or(c.base_version);
                if db::get_row(tx, &c.entity, &c.id)?.is_none() {
                    // The row only exists in the conflict record: restore it.
                    if let Some(m) = c.row.as_object() {
                        db::upsert_row(tx, def, m, "pending", None)?;
                    }
                }
                tx.execute(
                    &format!("UPDATE {} SET version = ?1, sync_state = 'pending' WHERE id = ?2", def.table()),
                    params![server_version, c.id],
                )?;
                queue.push((c.entity.clone(), c.id.clone()));
            }
        }
        "server" => {
            for c in &local {
                let Some(def) = entity(&c.entity) else { continue };
                match server_of(&c.entity, &c.id).and_then(|s| sanitize_row(&c.entity, &s.row).map(|r| (r, s.server_seq))) {
                    Some((srow, seq)) => db::upsert_row(tx, def, &srow, "synced", Some(seq))?,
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
    Ok(())
}

/// Put the rows a resolution freed into one group, parents first.
///
/// A row whose parent is missing here too is carried along rather than left
/// out: the central database decides, and its answer names the record, which
/// is more use than this side guessing.
fn queue_group(tx: &rusqlite::Transaction<'_>, group_id: &str, mut queue: Vec<(String, String)>) -> ApiResult<()> {
    // Pull in parents that are themselves waiting, so the pair travels together.
    let mut seen: HashSet<(String, String)> = queue.iter().cloned().collect();
    let mut i = 0;
    while i < queue.len() {
        let (ent, id) = queue[i].clone();
        i += 1;
        let Some(row) = db::get_row(tx, &ent, &id)? else { continue };
        for (col, parent) in parents_of(&ent) {
            let Some(pid) = row.get(*col).and_then(Value::as_str) else { continue };
            let key = (parent.to_string(), pid.to_string());
            if seen.contains(&key) {
                continue;
            }
            // Only a parent this computer has not had accepted yet: one the
            // server already holds needs no second trip.
            let pending = matches!(db::get_sync_state(tx, parent, pid)?.as_deref(), Some(st) if st != "synced");
            if pending {
                seen.insert(key.clone());
                queue.push(key);
            }
        }
    }
    queue.sort_by_key(|(ent, _)| registry_rank(ent));
    for (ent, id) in queue {
        tx.execute(
            "INSERT INTO sync_outbox(group_id, entity, entity_id, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![group_id, ent, id, now_ts()],
        )?;
    }
    Ok(())
}

pub fn resolve_conflict(conn: &Connection, ctx: &Ctx, conflict_id: &str, resolution: &str) -> ApiResult<()> {
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut queue = Vec::new();
    resolve_into(&tx, ctx, conflict_id, resolution, &mut queue)?;
    queue_group(&tx, &w.group_id, queue)?;
    w.audit("sync.conflict_resolved", "sync_conflicts", conflict_id, json!({ "resolution": resolution }))?;
    tx.commit()?;
    Ok(())
}

/// Answer every waiting conflict at once, as one group.
///
/// All of it or none of it: a half-answered pile is worse than one that can be
/// tried again, and the whole point of the single group is that the rows arrive
/// together.
pub fn resolve_all_conflicts(conn: &Connection, ctx: &Ctx, resolution: &str) -> ApiResult<usize> {
    let ids = db::query_json(
        conn,
        "SELECT id FROM sync_conflicts WHERE resolved_at IS NULL ORDER BY created_at",
        &[],
        None,
    )?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut queue = Vec::new();
    let mut done = 0;
    for row in &ids {
        let Some(id) = row["id"].as_str() else { continue };
        resolve_into(&tx, ctx, id, resolution, &mut queue)?;
        done += 1;
    }
    queue_group(&tx, &w.group_id, queue)?;
    w.audit("sync.conflicts_resolved_all", "sync_conflicts", &w.group_id, json!({ "resolution": resolution, "count": done }))?;
    tx.commit()?;
    Ok(done)
}
