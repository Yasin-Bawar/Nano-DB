//! Inventory reports: what is on the shelves, what it is worth, what moved,
//! and who carried it away.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{p, ListParams};
use crate::db;
use crate::error::ApiResult;
use crate::session::Ctx;

/// Weighted average purchase cost of one part, in whole Afghani.
///
/// Replays the ledger in order, keeping a running quantity and value. A
/// receipt adds at the price it was bought for and moves the average; anything
/// that takes stock out leaves at the average of the moment, which is what
/// "weighted average" means and why the figure cannot be computed from the
/// last price alone.
///
/// Returns `None` for a part that never had a priced receipt — there is no
/// honest figure for it, and showing zero would understate the stock's worth.
pub fn weighted_average_cost(conn: &Connection, part_id: &str) -> ApiResult<Option<i64>> {
    // Movements between our own places cancel out, so only the rows that
    // change how much the business owns are replayed; a dispatch to the shop
    // must not look like a sale.
    let rows = db::query_json(
        conn,
        "SELECT m.qty_delta, m.unit_cost, d.kind
         FROM stock_movements m JOIN stock_docs d ON d.id = m.doc_id
         WHERE m.part_id = ?1 AND m.deleted = 0 AND d.deleted = 0
           AND d.kind NOT IN ('dispatch', 'return_to_warehouse', 'transfer')
         ORDER BY d.doc_date, d.created_at, m.seq",
        &[part_id.to_string().into()],
        None,
    )?;

    let mut qty: i64 = 0;
    let mut value: i128 = 0;
    let mut ever_priced = false;

    for r in &rows {
        let delta = r["qty_delta"].as_i64().unwrap_or(0);
        let cost = r["unit_cost"].as_i64();
        if delta > 0 {
            // Coming in. A receipt with no price recorded is valued at the
            // average so far, so it neither inflates nor deflates the figure.
            let unit = match cost.filter(|c| *c > 0) {
                Some(c) => {
                    ever_priced = true;
                    c
                }
                None if qty > 0 => (value / qty as i128) as i64,
                None => continue,
            };
            qty += delta;
            value += unit as i128 * delta as i128;
        } else if delta < 0 {
            // Going out at the average of the moment.
            let out = -delta;
            if qty <= 0 {
                continue;
            }
            let unit = value / qty as i128;
            let taken = out.min(qty);
            qty -= taken;
            value -= unit * taken as i128;
            if qty == 0 {
                value = 0;
            }
        }
    }

    if !ever_priced {
        return Ok(None);
    }
    Ok(Some(if qty > 0 { (value / qty as i128) as i64 } else { 0 }))
}

/// The dashboard: the handful of numbers the store keeper wants on opening the
/// application.
pub fn dashboard(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let on_hand = "coalesce((SELECT sum(m.qty_delta) FROM stock_movements m WHERE m.part_id = p.id AND m.deleted = 0), 0)";

    let part_count = db::scalar_i64(conn, "SELECT count(*) FROM parts WHERE deleted = 0 AND active = 1", &[])?;
    let total_qty = db::scalar_i64(conn, "SELECT sum(qty_delta) FROM stock_movements WHERE deleted = 0", &[])?;
    // Disjoint, so the two add up without counting a sold-out part twice.
    let low = db::scalar_i64(
        conn,
        &format!(
            "SELECT count(*) FROM parts p
             WHERE p.deleted = 0 AND p.active = 1 AND p.min_stock > 0
               AND {on_hand} > 0 AND {on_hand} <= p.min_stock"
        ),
        &[],
    )?;
    let out = db::scalar_i64(
        conn,
        &format!("SELECT count(*) FROM parts p WHERE p.deleted = 0 AND p.active = 1 AND {on_hand} <= 0"),
        &[],
    )?;

    let by_location = db::query_json(
        conn,
        "SELECT l.id, l.name, l.kind,
                coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                          WHERE m.location_id = l.id AND m.deleted = 0), 0) AS qty
         FROM locations l WHERE l.deleted = 0 ORDER BY l.kind DESC, l.code",
        &[],
        None,
    )?;

    let recent_movements = db::query_json(
        conn,
        "SELECT d.id AS doc_id, d.doc_no, d.kind, d.doc_date, d.worker_name,
                p.name_fa AS part_name, m.qty_delta, l.name AS location_name
         FROM stock_movements m
         JOIN stock_docs d ON d.id = m.doc_id
         JOIN parts p ON p.id = m.part_id
         LEFT JOIN locations l ON l.id = m.location_id
         WHERE m.deleted = 0 AND m.qty_delta > 0
         ORDER BY d.created_at DESC, m.seq LIMIT 8",
        &[],
        None,
    )?;

    let recent_purchases = db::query_json(
        conn,
        "SELECT pu.id, pu.doc_no, pu.purchase_date, pu.status, s.name AS supplier_name,
                coalesce((SELECT sum(i.qty_ordered * coalesce(i.unit_cost, 0)) FROM purchase_items i
                          WHERE i.purchase_id = pu.id AND i.deleted = 0), 0) AS total
         FROM purchases pu LEFT JOIN suppliers s ON s.id = pu.supplier_id
         WHERE pu.deleted = 0 ORDER BY pu.purchase_date DESC, pu.created_at DESC LIMIT 5",
        &[],
        None,
    )?;

    let low_stock_parts = db::query_json(
        conn,
        &format!(
            "SELECT p.id, p.name_fa, p.sku, p.unit, p.min_stock, {on_hand} AS on_hand
             FROM parts p
             WHERE p.deleted = 0 AND p.active = 1 AND p.min_stock > 0 AND {on_hand} <= p.min_stock
             ORDER BY ({on_hand} * 1.0 / p.min_stock), p.name_fa LIMIT 10"
        ),
        &[],
        None,
    )?;

    Ok(json!({
        "part_count": part_count,
        "total_qty": total_qty,
        "low_stock": low,
        "out_of_stock": out,
        "by_location": by_location,
        "recent_movements": recent_movements,
        "recent_purchases": recent_purchases,
        "low_stock_parts": low_stock_parts,
        "open_counts": db::scalar_i64(conn, "SELECT count(*) FROM stock_counts WHERE status = 'open' AND deleted = 0", &[])?,
        // Waiting on the owner, and waiting on the manager to actually move
        // the goods: the two halves of the approval that someone must act on.
        "pending_requests": db::scalar_i64(
            conn,
            "SELECT count(*) FROM transfer_requests WHERE status = 'pending' AND deleted = 0",
            &[],
        )?,
        "approved_requests": db::scalar_i64(
            conn,
            "SELECT count(*) FROM transfer_requests WHERE status = 'approved' AND deleted = 0",
            &[],
        )?,
        // Today's end-of-day report, which must be filed every day.
        "production_today": db::query_one(
            conn,
            "SELECT id, doc_no, motorcycles_built FROM stock_docs
             WHERE kind = 'production' AND doc_date = ?1 AND deleted = 0",
            &[crate::util::today().into()],
            None,
        )?,
        "built_this_month": db::scalar_i64(
            conn,
            "SELECT sum(motorcycles_built) FROM stock_docs
             WHERE kind = 'production' AND deleted = 0 AND doc_date >= ?1",
            // Dates are stored as `YYYY-MM-DD`, so the first of the current
            // month is the prefix plus `01` — spelled out rather than relying
            // on a string comparison against a truncated date.
            &[format!("{}01", &crate::util::today()[..8]).into()],
        )?,
        "sales_today": db::query_one(
            conn,
            "SELECT count(*) AS count, coalesce(sum(total), 0) AS revenue,
                    coalesce(sum(coalesce(paid, 0)), 0) AS collected
             FROM sales WHERE deleted = 0 AND sale_date = ?1",
            &[crate::util::today().into()],
            None,
        )?,
        // The money tiles the brief asks for. Behind `accounting.view`, so the
        // counter clerk sees the stock dashboard without the margins: the
        // figures are null there rather than the page being refused.
        "money": if ctx.can(Permission::AccountingView) { money_summary(conn)? } else { Value::Null },
    }))
}

/// The four money figures on the dashboard: what the stock is worth, what is
/// owed in each direction, and what the month has cost.
///
/// The stock value replays the weighted average for every part, which is a
/// query each. At a catalog of this size that is a few tens of milliseconds and
/// buys a figure that cannot drift from the ledger; a stored total could.
fn money_summary(conn: &Connection) -> ApiResult<Value> {
    let month_start = format!("{}01", &crate::util::today()[..8]);
    let parts = db::query_json(
        conn,
        "SELECT p.id,
                coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                          WHERE m.part_id = p.id AND m.deleted = 0), 0) AS on_hand
         FROM parts p WHERE p.deleted = 0",
        &[],
        None,
    )?;
    let (mut value, mut unpriced) = (0i64, 0i64);
    for row in &parts {
        let qty = row["on_hand"].as_i64().unwrap_or(0);
        if qty <= 0 {
            continue;
        }
        match weighted_average_cost(conn, row["id"].as_str().unwrap_or_default())? {
            Some(unit) => value = value.saturating_add(unit.saturating_mul(qty)),
            // Counted, not valued at zero: a total quietly missing stock is
            // worse than a total that says what it is missing.
            None => unpriced += 1,
        }
    }

    let receivable = db::scalar_i64(
        conn,
        "SELECT coalesce((SELECT sum(total - coalesce(paid, 0)) FROM sales
                          WHERE deleted = 0 AND customer_id IS NOT NULL), 0)
              - coalesce((SELECT sum(CASE WHEN direction = 'in' THEN amount ELSE -amount END)
                          FROM payments WHERE deleted = 0 AND party_kind = 'customer'), 0)",
        &[],
    )?;
    let payable = db::scalar_i64(
        conn,
        "SELECT coalesce((SELECT sum(i.qty_received * i.unit_cost)
                          FROM purchase_items i JOIN purchases pu ON pu.id = i.purchase_id
                          WHERE i.deleted = 0 AND pu.deleted = 0 AND pu.status <> 'cancelled'), 0)
              - coalesce((SELECT sum(CASE WHEN direction = 'out' THEN amount ELSE -amount END)
                          FROM payments WHERE deleted = 0 AND party_kind = 'supplier'), 0)",
        &[],
    )?;
    Ok(json!({
        "stock_value": value,
        "unpriced_parts": unpriced,
        "receivable": receivable,
        "payable": payable,
        "revenue_this_month": db::scalar_i64(
            conn,
            "SELECT coalesce(sum(total), 0) FROM sales WHERE deleted = 0 AND sale_date >= ?1",
            &[month_start.clone().into()],
        )?,
        "expenses_this_month": db::scalar_i64(
            conn,
            "SELECT coalesce(sum(amount), 0) FROM expenses WHERE deleted = 0 AND expense_date >= ?1",
            &[month_start.into()],
        )?,
    }))
}

/// Stock on hand with what it is worth, part by part.
pub fn valuation(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockReportsView)?;
    let a: ListParams = p(params)?;
    let on_hand = "coalesce((SELECT sum(m.qty_delta) FROM stock_movements m WHERE m.part_id = p.id AND m.deleted = 0), 0)";
    let mut rows = db::query_json(
        conn,
        &format!(
            "SELECT p.id, p.code, p.sku, p.name_fa, p.name_en, p.unit, p.last_cost,
                    c.name_fa AS category_name, b.name AS brand_name, {on_hand} AS on_hand
             FROM parts p
             LEFT JOIN categories c ON c.id = p.category_id AND c.deleted = 0
             LEFT JOIN brands b ON b.id = p.brand_id AND b.deleted = 0
             WHERE p.deleted = 0 AND (p.name_fa LIKE ?1 ESCAPE '\\' OR coalesce(p.sku,'') LIKE ?1 ESCAPE '\\')
             ORDER BY p.name_fa LIMIT ?2 OFFSET ?3"
        ),
        &[a.q().into(), a.limit().into(), a.offset().into()],
        None,
    )?;

    let mut total_value: i128 = 0;
    let mut total_qty: i64 = 0;
    let mut unpriced = 0i64;
    for r in rows.iter_mut() {
        let id = r["id"].as_str().unwrap_or_default().to_string();
        let qty = r["on_hand"].as_i64().unwrap_or(0);
        let avg = weighted_average_cost(conn, &id)?;
        let value = avg.map(|c| c as i128 * qty.max(0) as i128);
        if let Some(obj) = r.as_object_mut() {
            obj.insert("avg_cost".into(), json!(avg));
            obj.insert("value".into(), json!(value.map(|v| v as i64)));
        }
        total_qty += qty.max(0);
        match value {
            Some(v) => total_value += v,
            None if qty > 0 => unpriced += 1,
            None => {}
        }
    }

    Ok(json!({
        "rows": rows,
        "total_value": total_value as i64,
        "total_qty": total_qty,
        // Parts holding stock that never had a priced receipt. Reported rather
        // than valued at zero, so the total is never quietly wrong.
        "unpriced_parts": unpriced,
    }))
}

/// What each worker carried to the shop over a period: the report the shop
/// owner asked for.
pub fn by_worker(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockReportsView)?;
    let a: ListParams = p(params)?;
    let args: Vec<rusqlite::types::Value> = vec![a.from().into(), a.to().into()];

    let workers = db::query_json(
        conn,
        "SELECT d.worker_name AS name,
                count(DISTINCT d.id) AS dispatch_count,
                count(DISTINCT m.part_id) AS part_count,
                coalesce(sum(m.qty_delta), 0) AS total_qty,
                max(d.doc_date) AS last_date
         FROM stock_docs d
         JOIN stock_movements m ON m.doc_id = d.id AND m.deleted = 0 AND m.qty_delta > 0
         WHERE d.deleted = 0 AND d.kind = 'dispatch' AND d.doc_date BETWEEN ?1 AND ?2
           AND d.worker_name IS NOT NULL AND trim(d.worker_name) <> ''
         GROUP BY d.worker_name ORDER BY coalesce(sum(m.qty_delta), 0) DESC",
        &args,
        None,
    )?;

    // Which parts went to the shop most, so the shop owner can see what the
    // counter actually sells.
    let parts = db::query_json(
        conn,
        "SELECT p.id, p.name_fa, p.sku, p.unit, coalesce(sum(m.qty_delta), 0) AS total_qty,
                count(DISTINCT d.id) AS dispatch_count
         FROM stock_docs d
         JOIN stock_movements m ON m.doc_id = d.id AND m.deleted = 0 AND m.qty_delta > 0
         JOIN parts p ON p.id = m.part_id
         WHERE d.deleted = 0 AND d.kind = 'dispatch' AND d.doc_date BETWEEN ?1 AND ?2
         GROUP BY p.id ORDER BY coalesce(sum(m.qty_delta), 0) DESC LIMIT 25",
        &args,
        None,
    )?;

    Ok(json!({ "workers": workers, "parts": parts, "from": a.from(), "to": a.to() }))
}

/// Totals per kind of movement over a period: how much came in, how much went
/// to the shop, how much was written off.
pub fn movement_summary(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockReportsView)?;
    let a: ListParams = p(params)?;
    let args: Vec<rusqlite::types::Value> = vec![a.from().into(), a.to().into()];
    let by_kind = db::query_json(
        conn,
        "SELECT d.kind, count(DISTINCT d.id) AS doc_count,
                coalesce(sum(CASE WHEN m.qty_delta > 0 THEN m.qty_delta ELSE 0 END), 0) AS qty_in,
                coalesce(sum(CASE WHEN m.qty_delta < 0 THEN -m.qty_delta ELSE 0 END), 0) AS qty_out
         FROM stock_docs d
         JOIN stock_movements m ON m.doc_id = d.id AND m.deleted = 0
         WHERE d.deleted = 0 AND d.doc_date BETWEEN ?1 AND ?2
         GROUP BY d.kind ORDER BY d.kind",
        &args,
        None,
    )?;
    let daily = db::query_json(
        conn,
        "SELECT d.doc_date AS day,
                coalesce(sum(CASE WHEN d.kind IN ('receipt','opening') AND m.qty_delta > 0 THEN m.qty_delta ELSE 0 END), 0) AS received,
                coalesce(sum(CASE WHEN d.kind = 'dispatch' AND m.qty_delta > 0 THEN m.qty_delta ELSE 0 END), 0) AS dispatched
         FROM stock_docs d
         JOIN stock_movements m ON m.doc_id = d.id AND m.deleted = 0
         WHERE d.deleted = 0 AND d.doc_date BETWEEN ?1 AND ?2
         GROUP BY d.doc_date ORDER BY d.doc_date",
        &args,
        None,
    )?;
    Ok(json!({ "by_kind": by_kind, "daily": daily, "from": a.from(), "to": a.to() }))
}
