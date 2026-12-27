//! Who owes the business money, and who the business owes.
//!
//! Both balances are **computed, never stored**, for the same reason the stock
//! figures are: a stored debt is a number a screen can overwrite without
//! leaving a trace. A customer's balance is what was billed less what was paid;
//! a supplier's is what was received less what was paid out. Correcting a
//! mistake means entering its opposite, which leaves both in the record.
//!
//! A supplier's bill is deliberately taken from what **arrived**, not from what
//! was ordered. A purchase order is an intention; goods on the shelf are a
//! debt. That is also why a partly delivered order shows only the part that
//! came.
//!
//! Both directions count on both kinds of account. Money going out to a
//! customer is a refund, money coming in from a supplier is a credit note, and
//! either is also how a payment entered by mistake is undone — by its opposite,
//! which leaves both rows in the record.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{p, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;

/// What one customer owes, in whole Afghani. Negative means the shop is
/// holding money for them (they overpaid, or paid in advance).
pub fn customer_balance(conn: &Connection, id: &str) -> ApiResult<i64> {
    let row = db::query_one(
        conn,
        "SELECT
            coalesce((SELECT sum(total - coalesce(paid, 0)) FROM sales
                      WHERE deleted = 0 AND customer_id = ?1), 0) AS billed,
            coalesce((SELECT sum(CASE WHEN direction = 'in' THEN amount ELSE -amount END)
                      FROM payments
                      WHERE deleted = 0 AND party_kind = 'customer' AND party_id = ?1), 0) AS received",
        &[id.to_string().into()],
        None,
    )?
    .unwrap_or(json!({}));
    Ok(row["billed"].as_i64().unwrap_or(0) - row["received"].as_i64().unwrap_or(0))
}

/// What the business owes one supplier.
pub fn supplier_balance(conn: &Connection, id: &str) -> ApiResult<i64> {
    let row = db::query_one(
        conn,
        "SELECT
            coalesce((SELECT sum(i.qty_received * i.unit_cost)
                      FROM purchase_items i JOIN purchases pu ON pu.id = i.purchase_id
                      WHERE i.deleted = 0 AND pu.deleted = 0 AND pu.status <> 'cancelled'
                        AND pu.supplier_id = ?1), 0) AS received_value,
            coalesce((SELECT sum(CASE WHEN direction = 'out' THEN amount ELSE -amount END)
                      FROM payments
                      WHERE deleted = 0 AND party_kind = 'supplier' AND party_id = ?1), 0) AS paid",
        &[id.to_string().into()],
        None,
    )?
    .unwrap_or(json!({}));
    Ok(row["received_value"].as_i64().unwrap_or(0) - row["paid"].as_i64().unwrap_or(0))
}

/// One customer's account: every sale and every payment, oldest first, with a
/// running balance so the page reads like a passbook.
pub fn customer_statement(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    ctx.require(Permission::PaymentsView)?;
    let IdParam { id } = p(params)?;
    let customer = db::get_row(conn, "customers", &id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("مشتری پیدا نشد"))?;

    let mut rows = db::query_json(
        conn,
        "SELECT 'sale' AS kind, id, doc_no, sale_date AS date, total AS charge,
                coalesce(paid, 0) AS credit, payment_method AS method, note
         FROM sales WHERE deleted = 0 AND customer_id = ?1
         UNION ALL
         SELECT 'payment' AS kind, id, doc_no, payment_date AS date,
                CASE WHEN direction = 'out' THEN amount ELSE 0 END AS charge,
                CASE WHEN direction = 'in' THEN amount ELSE 0 END AS credit, method, note
         FROM payments WHERE deleted = 0
           AND party_kind = 'customer' AND party_id = ?1
         ORDER BY date, doc_no",
        &[id.clone().into()],
        None,
    )?;

    // The running balance is built here rather than in SQL: SQLite has window
    // functions, but doing it in Rust keeps the two balance definitions in one
    // place instead of repeating the arithmetic in a query.
    let mut running: i64 = 0;
    for r in rows.iter_mut() {
        running += r["charge"].as_i64().unwrap_or(0) - r["credit"].as_i64().unwrap_or(0);
        if let Some(obj) = r.as_object_mut() {
            obj.insert("balance".into(), json!(running));
        }
    }

    let limit = customer["credit_limit"].as_i64().unwrap_or(0);
    Ok(json!({
        "customer": customer,
        "rows": rows,
        "balance": running,
        "credit_limit": limit,
        "over_credit_limit": limit > 0 && running > limit,
    }))
}

/// One supplier's account: what arrived, and what has been paid for it.
pub fn supplier_statement(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingView)?;
    ctx.require(Permission::PaymentsView)?;
    let IdParam { id } = p(params)?;
    let supplier = db::get_row(conn, "suppliers", &id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("تأمین‌کننده پیدا نشد"))?;

    let mut rows = db::query_json(
        conn,
        "SELECT 'purchase' AS kind, pu.id, pu.doc_no, pu.purchase_date AS date,
                coalesce((SELECT sum(i.qty_received * i.unit_cost) FROM purchase_items i
                          WHERE i.purchase_id = pu.id AND i.deleted = 0), 0) AS charge,
                0 AS credit, NULL AS method, pu.notes AS note
         FROM purchases pu
         WHERE pu.deleted = 0 AND pu.status <> 'cancelled' AND pu.supplier_id = ?1
         UNION ALL
         SELECT 'payment' AS kind, id, doc_no, payment_date AS date,
                CASE WHEN direction = 'in' THEN amount ELSE 0 END AS charge,
                CASE WHEN direction = 'out' THEN amount ELSE 0 END AS credit, method, note
         FROM payments WHERE deleted = 0
           AND party_kind = 'supplier' AND party_id = ?1
         ORDER BY date, doc_no",
        &[id.clone().into()],
        None,
    )?;
    let mut running: i64 = 0;
    for r in rows.iter_mut() {
        running += r["charge"].as_i64().unwrap_or(0) - r["credit"].as_i64().unwrap_or(0);
        if let Some(obj) = r.as_object_mut() {
            obj.insert("balance".into(), json!(running));
        }
    }
    Ok(json!({ "supplier": supplier, "rows": rows, "balance": running }))
}

/// Every customer who owes something, most owed first — the «بدهکاری‌ها» the
/// brief asks for.
///
/// The balance filter sits in an outer query rather than a `HAVING` clause:
/// SQLite treats a `HAVING` without a `GROUP BY` as an aggregate over the whole
/// result, which would collapse the report to one row.
pub fn receivables(conn: &Connection, ctx: &Ctx, _params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AccountingView)?;
    let rows = db::query_json(
        conn,
        "SELECT * FROM (
            SELECT c.id, c.full_name, c.shop_name, c.phone, c.customer_kind, c.credit_limit,
                   coalesce(s.billed, 0) - coalesce(pm.received, 0) AS balance,
                   coalesce(s.last_sale, '') AS last_sale
            FROM customers c
            LEFT JOIN (SELECT customer_id, sum(total - coalesce(paid, 0)) AS billed,
                              max(sale_date) AS last_sale
                       FROM sales WHERE deleted = 0 AND customer_id IS NOT NULL
                       GROUP BY customer_id) s ON s.customer_id = c.id
            LEFT JOIN (SELECT party_id,
                              sum(CASE WHEN direction = 'in' THEN amount ELSE -amount END) AS received
                       FROM payments WHERE deleted = 0 AND party_kind = 'customer'
                       GROUP BY party_id) pm ON pm.party_id = c.id
            WHERE c.deleted = 0
         ) WHERE balance <> 0 ORDER BY balance DESC",
        &[],
        None,
    )?;
    let total: i64 = rows.iter().filter_map(|r| r["balance"].as_i64()).filter(|b| *b > 0).sum();
    Ok(json!({ "rows": rows, "total": total }))
}

/// Every supplier the business still owes.
pub fn payables(conn: &Connection, ctx: &Ctx, _params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AccountingView)?;
    let rows = db::query_json(
        conn,
        "SELECT * FROM (
            SELECT sp.id, sp.name, sp.phone,
                   coalesce(pu.received_value, 0) - coalesce(pm.paid, 0) AS balance,
                   coalesce(pu.last_purchase, '') AS last_purchase
            FROM suppliers sp
            LEFT JOIN (SELECT pu.supplier_id,
                              sum(i.qty_received * i.unit_cost) AS received_value,
                              max(pu.purchase_date) AS last_purchase
                       FROM purchases pu JOIN purchase_items i
                         ON i.purchase_id = pu.id AND i.deleted = 0
                       WHERE pu.deleted = 0 AND pu.status <> 'cancelled'
                       GROUP BY pu.supplier_id) pu ON pu.supplier_id = sp.id
            LEFT JOIN (SELECT party_id,
                              sum(CASE WHEN direction = 'out' THEN amount ELSE -amount END) AS paid
                       FROM payments WHERE deleted = 0 AND party_kind = 'supplier'
                       GROUP BY party_id) pm ON pm.party_id = sp.id
            WHERE sp.deleted = 0
         ) WHERE balance <> 0 ORDER BY balance DESC",
        &[],
        None,
    )?;
    let total: i64 = rows.iter().filter_map(|r| r["balance"].as_i64()).filter(|b| *b > 0).sum();
    Ok(json!({ "rows": rows, "total": total }))
}

/// Customers with a balance, for the picker on the payment form. Narrower than
/// `receivables`, which is a report and needs the accounting permission.
pub fn owing(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT * FROM (
            SELECT c.id, c.full_name, c.shop_name, c.phone,
                   coalesce(s.billed, 0) - coalesce(pm.received, 0) AS balance
            FROM customers c
            LEFT JOIN (SELECT customer_id, sum(total - coalesce(paid, 0)) AS billed FROM sales
                       WHERE deleted = 0 AND customer_id IS NOT NULL GROUP BY customer_id) s
                   ON s.customer_id = c.id
            LEFT JOIN (SELECT party_id,
                              sum(CASE WHEN direction = 'in' THEN amount ELSE -amount END) AS received
                       FROM payments WHERE deleted = 0 AND party_kind = 'customer'
                       GROUP BY party_id) pm ON pm.party_id = c.id
            WHERE c.deleted = 0 AND (c.full_name LIKE ?1 ESCAPE '\\'
                  OR coalesce(c.shop_name,'') LIKE ?1 ESCAPE '\\'
                  OR coalesce(c.phone,'') LIKE ?1 ESCAPE '\\')
         ) WHERE balance > 0 ORDER BY balance DESC LIMIT 50",
        &[a.q().into()],
        None,
    )?;
    Ok(json!(rows))
}

pub fn dispatch(conn: &Connection, ctx: &Ctx, method: &str, params: Value) -> ApiResult<Value> {
    match method {
        "accounts.customer" => customer_statement(conn, ctx, params),
        "accounts.supplier" => supplier_statement(conn, ctx, params),
        "accounts.receivables" => receivables(conn, ctx, params),
        "accounts.payables" => payables(conn, ctx, params),
        "accounts.owing" => owing(conn, ctx, params),
        _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
    }
}
