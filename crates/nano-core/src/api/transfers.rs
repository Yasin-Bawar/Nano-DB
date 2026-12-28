//! Sending goods to the shop, with the owner's approval.
//!
//! The manager does not move stock to the shop directly. He raises a request;
//! the owner approves or refuses it; only then does the manager post it, which
//! writes the dispatch into the ledger.
//!
//! The request is a separate record from the stock document on purpose. A
//! request has a life — waiting, approved, refused — and stock must not move
//! until it is approved. If it were a stock document with a status, there
//! would be ledger rows sitting there that are not supposed to count yet, and
//! every balance would have to remember to exclude them. Instead the ledger
//! stays append-only and always true, and posting an approved request creates
//! an ordinary `dispatch` document like any other.
//!
//! Stock is checked twice: when the request is raised, so the manager is not
//! asking for something that is not there, and again at posting, because days
//! may pass between the two and the shelf may have changed.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

#[derive(serde::Deserialize)]
struct Line {
    part_id: String,
    qty: i64,
}

#[derive(serde::Deserialize)]
struct Create {
    #[serde(default)]
    request_date: Option<String>,
    #[serde(default)]
    from_location_id: Option<String>,
    #[serde(default)]
    to_location_id: Option<String>,
    worker_name: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    lines: Vec<Line>,
}

/// Raise a request to send goods to the shop.
pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockMove)?;
    let a: Create = p(params)?;
    if a.worker_name.trim().is_empty() {
        return Err(ApiError::validation("worker_name", "نام کارگری که جنس را می‌برد الزامی است"));
    }
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "حداقل یک قطعه را اضافه کنید"));
    }

    let from = match a.from_location_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => super::catalog::default_location(conn, "warehouse")?,
    };
    let to = match a.to_location_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => super::catalog::default_location(conn, "shop")?,
    };

    // Collapse repeats so the same part twice cannot ask for more than exists.
    let mut wanted: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for (i, l) in a.lines.iter().enumerate() {
        if l.qty <= 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد باید مثبت باشد"));
        }
        if db::get_row(conn, "parts", &l.part_id)?.filter(|r| r["deleted"] != json!(true)).is_none() {
            return Err(ApiError::validation(format!("lines.{i}.part_id"), "قطعه پیدا نشد"));
        }
        *wanted.entry(l.part_id.clone()).or_default() += l.qty;
    }
    check_available(conn, &from, &wanted)?;

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut head = Map::new();
    head.insert("doc_no".into(), json!(next_doc_no(&tx, "REQ")?));
    head.insert("request_date".into(), json!(a.request_date.clone().unwrap_or_else(crate::util::today)));
    head.insert("from_location_id".into(), json!(from));
    head.insert("to_location_id".into(), json!(to));
    head.insert("worker_name".into(), json!(a.worker_name));
    head.insert("note".into(), json!(a.note));
    head.insert("status".into(), json!("pending"));
    normalize_fields(&mut head, &["doc_no", "request_date", "status"]);
    let req = w.create("transfer_requests", head)?;
    let req_id = req["id"].as_str().unwrap_or_default().to_string();

    for (seq, l) in a.lines.iter().enumerate() {
        let mut m = Map::new();
        m.insert("request_id".into(), json!(req_id));
        m.insert("part_id".into(), json!(l.part_id));
        m.insert("qty".into(), json!(l.qty));
        m.insert("seq".into(), json!(seq as i64));
        w.create("transfer_request_items", m)?;
    }
    w.audit(
        "transfers.requested",
        "transfer_requests",
        &req_id,
        json!({ "doc_no": req["doc_no"], "worker": a.worker_name, "lines": a.lines.len() }),
    )?;
    tx.commit()?;
    Ok(Value::Object(req))
}

/// Enough on the shelf for everything asked for?
fn check_available(
    conn: &Connection,
    location: &str,
    wanted: &std::collections::BTreeMap<String, i64>,
) -> ApiResult<()> {
    for (part_id, qty) in wanted {
        let have = super::stock::balance_at(conn, part_id, location)?;
        if *qty > have {
            let name = db::get_row(conn, "parts", part_id)?
                .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                .unwrap_or_else(|| "قطعه".into());
            return Err(ApiError::business(format!(
                "موجودی «{name}» کافی نیست (موجودی: {have}، درخواست: {qty})"
            )));
        }
    }
    Ok(())
}

fn load(conn: &Connection, id: &str) -> ApiResult<Map<String, Value>> {
    db::get_row(conn, "transfer_requests", id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("درخواست پیدا نشد"))
}

fn items(conn: &Connection, id: &str) -> ApiResult<std::collections::BTreeMap<String, i64>> {
    let mut out = std::collections::BTreeMap::new();
    for r in db::query_json(
        conn,
        "SELECT part_id, qty FROM transfer_request_items WHERE request_id = ?1 AND deleted = 0",
        &[id.to_string().into()],
        None,
    )? {
        let part = r["part_id"].as_str().unwrap_or_default().to_string();
        *out.entry(part).or_default() += r["qty"].as_i64().unwrap_or(0);
    }
    Ok(out)
}

#[derive(serde::Deserialize)]
struct Decision {
    id: String,
    #[serde(default)]
    note: Option<String>,
}

/// The owner agrees the goods may go.
pub fn approve(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockApprove)?;
    let a: Decision = p(params)?;
    let req = load(conn, &a.id)?;
    if req["status"] != json!("pending") {
        return Err(ApiError::business("این درخواست قبلاً بررسی شده است"));
    }
    decide(conn, ctx, &a.id, "approved", a.note.as_deref(), "transfers.approved")
}

/// The owner refuses, and says why — a refusal the manager cannot read is a
/// request that silently never moves.
pub fn reject(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockApprove)?;
    let a: Decision = p(params)?;
    let req = load(conn, &a.id)?;
    if req["status"] != json!("pending") {
        return Err(ApiError::business("این درخواست قبلاً بررسی شده است"));
    }
    if a.note.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return Err(ApiError::validation("note", "دلیل رد درخواست را بنویسید"));
    }
    decide(conn, ctx, &a.id, "rejected", a.note.as_deref(), "transfers.rejected")
}

fn decide(conn: &Connection, ctx: &Ctx, id: &str, status: &str, note: Option<&str>, action: &str) -> ApiResult<Value> {
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("status".into(), json!(status));
    m.insert("decided_by".into(), json!(ctx.user_id));
    m.insert("decided_at".into(), json!(crate::util::now_ts()));
    m.insert("decision_note".into(), json!(note));
    normalize_fields(&mut m, &["status", "decided_by", "decided_at"]);
    let row = w.update("transfer_requests", id, m)?;
    w.audit(action, "transfer_requests", id, json!({ "doc_no": row["doc_no"], "note": note }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

/// Move the approved goods, which finally writes the dispatch into the ledger.
pub fn post(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockMove)?;
    let IdParam { id } = p(params)?;
    let req = load(conn, &id)?;
    match req["status"].as_str() {
        Some("approved") => {}
        Some("pending") => return Err(ApiError::business("این درخواست هنوز تأیید نشده است")),
        Some("rejected") => return Err(ApiError::business("این درخواست رد شده است")),
        _ => return Err(ApiError::business("این درخواست قبلاً ارسال شده است")),
    }

    let from = req["from_location_id"].as_str().unwrap_or_default().to_string();
    let to = req["to_location_id"].as_str().unwrap_or_default().to_string();
    let wanted = items(conn, &id)?;
    if wanted.is_empty() {
        return Err(ApiError::business("این درخواست هیچ قطعه‌ای ندارد"));
    }
    // Days may have passed since the owner agreed, and the shelf may have
    // changed. The approval is permission to move the goods, not a promise
    // that they are still there.
    check_available(conn, &from, &wanted)?;

    let lines: Vec<Value> = wanted.iter().map(|(part, qty)| json!({ "part_id": part, "qty": qty })).collect();

    // The dispatch and the request's new status land in one group, so the
    // goods and the paperwork can never disagree.
    let doc = super::stock::post_for(
        conn,
        ctx,
        "dispatch",
        json!({
            "from_location_id": from,
            "to_location_id": to,
            "worker_name": req["worker_name"],
            "note": req["note"],
            "ref_entity": "transfer_requests",
            "ref_id": id,
            "lines": lines,
        }),
        |w, doc_id| {
            let mut m = Map::new();
            m.insert("status".into(), json!("posted"));
            m.insert("posted_doc_id".into(), json!(doc_id));
            w.update("transfer_requests", &id, m)?;
            w.audit("transfers.posted", "transfer_requests", &id, json!({ "doc_id": doc_id }))?;
            Ok(())
        },
    )?;
    Ok(json!({ "doc": doc }))
}

/// Withdraw a request that has not been decided yet.
pub fn cancel(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockMove)?;
    let IdParam { id } = p(params)?;
    let req = load(conn, &id)?;
    if req["status"] != json!("pending") {
        return Err(ApiError::business("فقط درخواست در انتظار قابل لغو است"));
    }
    decide(conn, ctx, &id, "rejected", Some("لغو توسط درخواست‌کننده"), "transfers.rejected")
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let a: ListParams = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![a.q().into(), a.from().into(), a.to().into()];
    let mut filter = String::from(
        "r.deleted = 0 AND r.request_date BETWEEN ?2 AND ?3
         AND (r.doc_no LIKE ?1 ESCAPE '\\' OR coalesce(r.worker_name,'') LIKE ?1 ESCAPE '\\'
              OR coalesce(r.note,'') LIKE ?1 ESCAPE '\\')",
    );
    if let Some(status) = a.status.as_deref().filter(|s| !s.is_empty()) {
        args.push(status.to_string().into());
        filter.push_str(&format!(" AND r.status = ?{}", args.len()));
    }
    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(a.limit().into());
    page.push(a.offset().into());

    let rows = db::query_json(
        conn,
        &format!(
            "SELECT r.id, r.doc_no, r.request_date, r.worker_name, r.note, r.status,
                    r.decided_at, r.decision_note, r.posted_doc_id, r.sync_state, r.created_at,
                    f.name AS from_name, t.name AS to_name,
                    u.full_name AS decided_by_name,
                    coalesce((SELECT count(*) FROM transfer_request_items i
                              WHERE i.request_id = r.id AND i.deleted = 0), 0) AS part_count,
                    coalesce((SELECT sum(i.qty) FROM transfer_request_items i
                              WHERE i.request_id = r.id AND i.deleted = 0), 0) AS total_qty
             FROM transfer_requests r
             LEFT JOIN locations f ON f.id = r.from_location_id
             LEFT JOIN locations t ON t.id = r.to_location_id
             LEFT JOIN users u ON u.id = r.decided_by
             WHERE {filter} ORDER BY r.request_date DESC, r.created_at DESC LIMIT ?{limit_i} OFFSET ?{offset_i}"
        ),
        &page,
        None,
    )?;
    let total = db::scalar_i64(conn, &format!("SELECT count(*) FROM transfer_requests r WHERE {filter}"), &args)?;
    let pending = db::scalar_i64(
        conn,
        "SELECT count(*) FROM transfer_requests WHERE status = 'pending' AND deleted = 0",
        &[],
    )?;
    Ok(json!({ "rows": rows, "total": total, "pending": pending }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let IdParam { id } = p(params)?;
    let req = db::query_one(
        conn,
        "SELECT r.*, f.name AS from_name, t.name AS to_name, u.full_name AS decided_by_name
         FROM transfer_requests r
         LEFT JOIN locations f ON f.id = r.from_location_id
         LEFT JOIN locations t ON t.id = r.to_location_id
         LEFT JOIN users u ON u.id = r.decided_by
         WHERE r.id = ?1 AND r.deleted = 0",
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("درخواست پیدا نشد"))?;

    // `available` is what is on the shelf *now*, so the owner decides against
    // the truth rather than against the figure at the moment of asking.
    let from = req["from_location_id"].as_str().unwrap_or_default().to_string();
    let lines = db::query_json(
        conn,
        "SELECT i.id, i.part_id, i.qty, i.seq, p.name_fa AS part_name, p.name_en, p.sku, p.unit,
                p.storage_location,
                coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                          WHERE m.part_id = i.part_id AND m.location_id = ?2 AND m.deleted = 0), 0) AS available
         FROM transfer_request_items i JOIN parts p ON p.id = i.part_id
         WHERE i.request_id = ?1 AND i.deleted = 0 ORDER BY i.seq",
        &[id.clone().into(), from.into()],
        None,
    )?;
    Ok(json!({ "request": req, "lines": lines }))
}
