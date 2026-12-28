//! The day's assembly.
//!
//! The motorcycles arrive from China in pieces. Workers in the store house
//! build them, and at the end of the day the manager files one report: the
//! parts that were used, and how many machines came out.
//!
//! That report is an ordinary stock document of kind `production`, so it
//! behaves like every other change to stock — append-only, auditable, and
//! impossible to make without leaving a movement behind. It does two things at
//! once:
//!
//! * the parts come **out of the assembly store**, and
//! * the finished motorcycles go **into the main store house**, where a shop
//!   worker can later collect one.
//!
//! One report per day, enforced by a unique index. Filing twice would
//! double-count the parts, and a day's figures are a day's figures.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{p, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;

#[derive(serde::Deserialize)]
struct Line {
    part_id: String,
    qty: i64,
}

#[derive(serde::Deserialize)]
struct Record {
    #[serde(default)]
    doc_date: Option<String>,
    /// How many machines the workers finished. One number for the day, which
    /// is how the manager thinks about it.
    motorcycles_built: i64,
    /// Which model they were. Optional: with the count alone the report still
    /// answers "what did we use and how many did we build", but naming the
    /// model is what puts finished machines into stock for the shop to collect.
    #[serde(default)]
    motorcycle_part_id: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    lines: Vec<Line>,
}

/// File the end-of-day report.
pub fn record(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ProductionRecord)?;
    ctx.require(Permission::StockMove)?;
    let a: Record = p(params)?;
    let date = a.doc_date.clone().unwrap_or_else(crate::util::today);

    if a.motorcycles_built < 0 {
        return Err(ApiError::validation("motorcycles_built", "تعداد نمی‌تواند منفی باشد"));
    }
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "قطعاتی که مصرف شده را اضافه کنید"));
    }

    // One report per day. Checked here for a readable message, and by a unique
    // index as the real guard.
    let existing = db::scalar_i64(
        conn,
        "SELECT count(*) FROM stock_docs WHERE kind = 'production' AND doc_date = ?1 AND deleted = 0",
        &[date.clone().into()],
    )?;
    if existing > 0 {
        return Err(ApiError::business(
            "برای این تاریخ قبلاً گزارش تولید ثبت شده است؛ برای اصلاح، یک سند تصحیح ثبت کنید",
        ));
    }

    // The model has to be a motorcycle in the catalog, or the finished machines
    // would be added to the stock of a brake pad.
    if let Some(model) = a.motorcycle_part_id.as_deref().filter(|s| !s.is_empty()) {
        let row = db::get_row(conn, "parts", model)?
            .filter(|r| r["deleted"] != json!(true))
            .ok_or_else(|| ApiError::validation("motorcycle_part_id", "مدل موترسایکل پیدا نشد"))?;
        if row["item_kind"] != json!("motorcycle") {
            return Err(ApiError::validation(
                "motorcycle_part_id",
                "ردیف انتخاب‌شده موترسایکل نیست",
            ));
        }
        if a.motorcycles_built == 0 {
            return Err(ApiError::validation(
                "motorcycles_built",
                "اگر مدل انتخاب شده، تعداد باید بیشتر از صفر باشد",
            ));
        }
    }

    let assembly = super::catalog::default_location(conn, "assembly")?;
    let warehouse = super::catalog::default_location(conn, "warehouse")?;

    // Parts leave the assembly store; the finished machines arrive in the main
    // store house. Both legs are lines of the one document, so the whole day's
    // assembly is one group and can never be half-recorded.
    let mut lines: Vec<Value> = Vec::new();
    for (i, l) in a.lines.iter().enumerate() {
        if l.qty <= 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد باید مثبت باشد"));
        }
        lines.push(json!({ "part_id": l.part_id, "qty": -l.qty, "location_id": assembly }));
    }
    if let Some(model) = a.motorcycle_part_id.as_deref().filter(|s| !s.is_empty()) {
        lines.push(json!({ "part_id": model, "qty": a.motorcycles_built, "location_id": warehouse }));
    }

    let doc = super::stock::post_signed(
        conn,
        ctx,
        "production",
        json!({
            "doc_date": date,
            "note": a.note,
            "motorcycles_built": a.motorcycles_built,
            "motorcycle_part_id": a.motorcycle_part_id,
            "lines": lines,
        }),
    )?;
    Ok(json!({ "doc": doc }))
}

/// Has today's report been filed? The dashboard asks, so the manager is
/// reminded rather than discovering a gap a week later.
pub fn today(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let today = crate::util::today();
    let doc = db::query_one(
        conn,
        "SELECT id, doc_no, doc_date, motorcycles_built, note FROM stock_docs
         WHERE kind = 'production' AND doc_date = ?1 AND deleted = 0",
        &[today.clone().into()],
        None,
    )?;
    Ok(json!({ "date": today, "filed": doc.is_some(), "doc": doc }))
}

/// The production reports over a period: what was used, and what came out.
pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT d.id, d.doc_no, d.doc_date, d.motorcycles_built, d.note, d.sync_state,
                m.name_fa AS model_name,
                coalesce((SELECT count(DISTINCT x.part_id) FROM stock_movements x
                          WHERE x.doc_id = d.id AND x.deleted = 0 AND x.qty_delta < 0), 0) AS part_count,
                coalesce((SELECT sum(-x.qty_delta) FROM stock_movements x
                          WHERE x.doc_id = d.id AND x.deleted = 0 AND x.qty_delta < 0), 0) AS parts_used
         FROM stock_docs d
         LEFT JOIN parts m ON m.id = d.motorcycle_part_id
         WHERE d.kind = 'production' AND d.deleted = 0 AND d.doc_date BETWEEN ?1 AND ?2
         ORDER BY d.doc_date DESC LIMIT ?3 OFFSET ?4",
        &[a.from().into(), a.to().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    let built = db::scalar_i64(
        conn,
        "SELECT sum(motorcycles_built) FROM stock_docs
         WHERE kind = 'production' AND deleted = 0 AND doc_date BETWEEN ?1 AND ?2",
        &[a.from().into(), a.to().into()],
    )?;
    Ok(json!({ "rows": rows, "total_built": built, "from": a.from(), "to": a.to() }))
}

/// Which parts the assembly actually consumed over a period, and how much of
/// each went into one machine on average — the figure that tells the owner
/// whether the shelves are being used the way he expects.
pub fn consumption(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockReportsView)?;
    let a: ListParams = p(params)?;
    let args: Vec<rusqlite::types::Value> = vec![a.from().into(), a.to().into()];
    let built = db::scalar_i64(
        conn,
        "SELECT sum(motorcycles_built) FROM stock_docs
         WHERE kind = 'production' AND deleted = 0 AND doc_date BETWEEN ?1 AND ?2",
        &args,
    )?;
    let rows = db::query_json(
        conn,
        "SELECT p.id, p.name_fa, p.sku, p.unit,
                sum(-m.qty_delta) AS used,
                count(DISTINCT d.id) AS day_count
         FROM stock_docs d
         JOIN stock_movements m ON m.doc_id = d.id AND m.deleted = 0 AND m.qty_delta < 0
         JOIN parts p ON p.id = m.part_id
         WHERE d.kind = 'production' AND d.deleted = 0 AND d.doc_date BETWEEN ?1 AND ?2
         GROUP BY p.id ORDER BY sum(-m.qty_delta) DESC",
        &args,
        None,
    )?;
    // `per_motorcycle` is only meaningful once something was built; reporting
    // it as null rather than zero keeps the screen from implying a rate that
    // was never measured.
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|mut r| {
            let used = r["used"].as_i64().unwrap_or(0);
            let per = if built > 0 { Some((used as f64) / (built as f64)) } else { None };
            if let Some(o) = r.as_object_mut() {
                o.insert("per_motorcycle".into(), json!(per));
            }
            r
        })
        .collect();
    Ok(json!({ "rows": rows, "total_built": built, "from": a.from(), "to": a.to() }))
}
