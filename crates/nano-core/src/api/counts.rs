//! Inventory counting.
//!
//! Counting is two steps on purpose. While a count is **open** the figures
//! from the shelves are only written down — nothing about stock changes, so a
//! count can be done over an afternoon, interrupted, and checked. **Posting**
//! turns the differences into one `count` stock document, which is an ordinary
//! append-only correction in the ledger.
//!
//! That is what keeps "correcting stock after a count" from being a way to
//! overwrite a quantity: even the authoritative figure from the shelf arrives
//! as a movement with a reason, and the sheet it came from stays readable
//! beside it.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT c.id, c.doc_no, c.count_date, c.status, c.note, c.posted_doc_id, c.sync_state,
                l.name AS location_name,
                coalesce((SELECT count(*) FROM stock_count_items i WHERE i.count_id = c.id AND i.deleted = 0), 0) AS line_count,
                coalesce((SELECT count(*) FROM stock_count_items i
                          WHERE i.count_id = c.id AND i.deleted = 0 AND i.counted_qty <> i.system_qty), 0) AS diff_count
         FROM stock_counts c LEFT JOIN locations l ON l.id = c.location_id
         WHERE c.deleted = 0 AND c.count_date BETWEEN ?2 AND ?3
           AND (c.doc_no LIKE ?1 ESCAPE '\\' OR coalesce(c.note,'') LIKE ?1 ESCAPE '\\')
         ORDER BY c.count_date DESC, c.created_at DESC LIMIT ?4 OFFSET ?5",
        &[a.q().into(), a.from().into(), a.to().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    Ok(json!({ "rows": rows }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let IdParam { id } = p(params)?;
    let c = db::query_one(
        conn,
        "SELECT c.*, l.name AS location_name, l.kind AS location_kind
         FROM stock_counts c LEFT JOIN locations l ON l.id = c.location_id
         WHERE c.id = ?1 AND c.deleted = 0",
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("شمارش پیدا نشد"))?;

    let location = c["location_id"].as_str().unwrap_or_default().to_string();
    // `system_qty` is what the ledger said when the line was entered; `on_hand`
    // is what it says now. They differ if stock moved during the count, which
    // the screen shows so nobody posts a stale difference by accident.
    let items = db::query_json(
        conn,
        "SELECT i.id, i.part_id, i.counted_qty, i.system_qty, i.note,
                p.name_fa AS part_name, p.name_en, p.sku, p.unit, p.storage_location,
                coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                          WHERE m.part_id = i.part_id AND m.location_id = ?2 AND m.deleted = 0), 0) AS on_hand
         FROM stock_count_items i JOIN parts p ON p.id = i.part_id
         WHERE i.count_id = ?1 AND i.deleted = 0 ORDER BY p.name_fa",
        &[id.clone().into(), location.into()],
        None,
    )?;
    Ok(json!({ "count": c, "items": items }))
}

#[derive(serde::Deserialize)]
struct Create {
    #[serde(default)]
    location_id: Option<String>,
    #[serde(default)]
    count_date: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// Open a new count sheet for one place.
pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let a: Create = p(params)?;
    let location = match a.location_id.filter(|s| !s.is_empty()) {
        Some(id) => id,
        None => super::catalog::default_location(conn, "warehouse")?,
    };
    // Two open sheets for the same place would each post a correction against
    // a figure the other had already changed.
    let open = db::scalar_i64(
        conn,
        "SELECT count(*) FROM stock_counts WHERE location_id = ?1 AND status = 'open' AND deleted = 0",
        &[location.clone().into()],
    )?;
    if open > 0 {
        return Err(ApiError::business("یک شمارش باز برای این محل وجود دارد؛ اول آن را ثبت یا لغو کنید"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("doc_no".into(), json!(next_doc_no(&tx, "CNT")?));
    m.insert("location_id".into(), json!(location));
    m.insert("count_date".into(), json!(a.count_date.unwrap_or_else(crate::util::today)));
    m.insert("status".into(), json!("open"));
    m.insert("note".into(), json!(a.note));
    normalize_fields(&mut m, &["doc_no", "count_date", "status"]);
    let row = w.create("stock_counts", m)?;
    w.audit("counts.created", "stock_counts", row["id"].as_str().unwrap_or_default(), json!({ "doc_no": row["doc_no"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

/// Write down what was counted for one part.
///
/// Called once per shelf as the person works through the store house, so it
/// takes a single line rather than the whole sheet.
pub fn save_item(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let input = row_param(&params)?;
    let count_id = input
        .get("count_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::validation("count_id", "شمارش انتخاب نشده است"))?
        .to_string();
    let part_id = input
        .get("part_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::validation("part_id", "قطعه انتخاب نشده است"))?
        .to_string();
    let counted = input
        .get("counted_qty")
        .and_then(Value::as_i64)
        .ok_or_else(|| ApiError::validation("counted_qty", "تعداد شمارش‌شده الزامی است"))?;

    let c = db::get_row(conn, "stock_counts", &count_id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("شمارش پیدا نشد"))?;
    if c["status"] != json!("open") {
        return Err(ApiError::business("این شمارش ثبت شده است و تغییر نمی‌کند"));
    }
    let location = c["location_id"].as_str().unwrap_or_default().to_string();
    let system = super::stock::balance_at(conn, &part_id, &location)?;

    let existing = db::query_one(
        conn,
        "SELECT id FROM stock_count_items WHERE count_id = ?1 AND part_id = ?2 AND deleted = 0",
        &[count_id.clone().into(), part_id.clone().into()],
        None,
    )?;

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("count_id".into(), json!(count_id));
    m.insert("part_id".into(), json!(part_id));
    m.insert("counted_qty".into(), json!(counted));
    m.insert("system_qty".into(), json!(system));
    m.insert("note".into(), json!(input.get("note").and_then(Value::as_str)));
    normalize_fields(&mut m, &[]);
    let row = match existing.as_ref().and_then(|r| r["id"].as_str()) {
        Some(id) => w.update("stock_count_items", id, m)?,
        None => w.create("stock_count_items", m)?,
    };
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete_item(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let IdParam { id } = p(params)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("stock_count_items", &id)?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

/// Post the count: turn every difference into one correction document.
///
/// Lines that match the ledger produce nothing. A sheet with no differences at
/// all posts no document — there was nothing to correct — but is still closed,
/// because the count did happen and the fact that it agreed is worth keeping.
pub fn post(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    ctx.require(Permission::StockMove)?;
    let IdParam { id } = p(params)?;
    let c = db::get_row(conn, "stock_counts", &id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("شمارش پیدا نشد"))?;
    if c["status"] != json!("open") {
        return Err(ApiError::business("این شمارش قبلاً ثبت شده است"));
    }
    let location = c["location_id"].as_str().unwrap_or_default().to_string();
    let doc_no = c["doc_no"].as_str().unwrap_or_default().to_string();

    let items = db::query_json(
        conn,
        "SELECT part_id, counted_qty FROM stock_count_items WHERE count_id = ?1 AND deleted = 0",
        &[id.clone().into()],
        None,
    )?;
    if items.is_empty() {
        return Err(ApiError::business("این شمارش هیچ سطری ندارد"));
    }

    // Compare against the ledger *now*, not against the figure recorded when
    // the line was typed: stock may have moved during the count, and the shelf
    // is the authority on what is there, so the correction must close the gap
    // that actually exists at the moment of posting.
    let mut lines = Vec::new();
    for it in &items {
        let part_id = it["part_id"].as_str().unwrap_or_default().to_string();
        let counted = it["counted_qty"].as_i64().unwrap_or(0);
        let now = super::stock::balance_at(conn, &part_id, &location)?;
        let delta = counted - now;
        if delta != 0 {
            lines.push(json!({ "part_id": part_id, "qty": delta }));
        }
    }

    if lines.is_empty() {
        let tx = conn.unchecked_transaction()?;
        let w = Writer::new(&tx, ctx);
        let mut m = Map::new();
        m.insert("status".into(), json!("posted"));
        w.update("stock_counts", &id, m)?;
        w.audit("counts.posted", "stock_counts", &id, json!({ "doc_no": doc_no, "corrections": 0 }))?;
        tx.commit()?;
        return Ok(json!({ "ok": true, "corrections": 0, "doc": Value::Null }));
    }

    let corrections = lines.len();
    let doc = super::stock::post_for(
        conn,
        ctx,
        "count",
        json!({
            "to_location_id": location,
            "count_date": c["count_date"],
            "doc_date": c["count_date"],
            "note": format!("تصحیح پس از شمارش {doc_no}"),
            "ref_entity": "stock_counts",
            "ref_id": id,
            "lines": lines,
        }),
        |w, doc_id| {
            // The count points at the correction it produced, so the sheet and
            // the movements can always be read together.
            let mut m = Map::new();
            m.insert("status".into(), json!("posted"));
            m.insert("posted_doc_id".into(), json!(doc_id));
            w.update("stock_counts", &id, m)?;
            w.audit(
                "counts.posted",
                "stock_counts",
                &id,
                json!({ "doc_no": doc_no, "corrections": corrections }),
            )?;
            Ok(())
        },
    )?;
    Ok(json!({ "ok": true, "corrections": corrections, "doc": doc }))
}

/// Abandon a count sheet without touching stock.
pub fn cancel(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockCount)?;
    let IdParam { id } = p(params)?;
    let c = db::get_row(conn, "stock_counts", &id)?.ok_or_else(|| ApiError::not_found("شمارش پیدا نشد"))?;
    if c["status"] != json!("open") {
        return Err(ApiError::business("فقط شمارش باز لغو می‌شود"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("status".into(), json!("cancelled"));
    w.update("stock_counts", &id, m)?;
    w.audit("counts.posted", "stock_counts", &id, json!({ "cancelled": true }))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}
