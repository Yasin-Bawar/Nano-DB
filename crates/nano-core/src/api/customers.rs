//! Customers.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

const BALANCE_SQL: &str = "
  coalesce((SELECT sum(s.total) FROM sales s WHERE s.customer_id = c.id AND s.status = 'completed' AND s.deleted = 0), 0) AS total_sales,
  coalesce((SELECT sum(pm.amount) FROM payments pm WHERE pm.customer_id = c.id AND pm.status = 'valid' AND pm.deleted = 0), 0) AS total_paid";

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    let a: ListParams = p(params)?;
    let filter = "c.deleted = 0 AND (c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\' OR coalesce(c.phone2,'') LIKE ?1 ESCAPE '\\'
                  OR coalesce(c.national_id,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.code,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.father_name,'') LIKE ?1 ESCAPE '\\')";
    let only_debtors = a.status.as_deref() == Some("debtors");
    let sql = format!(
        "SELECT * FROM (SELECT c.id, c.code, c.full_name, c.father_name, c.phone, c.phone2, c.national_id, c.address, c.sync_state, c.created_at, {BALANCE_SQL}
         FROM customers c WHERE {filter}) WHERE (?4 = 0 OR total_sales - total_paid > 0)
         ORDER BY full_name LIMIT ?2 OFFSET ?3"
    );
    let mut rows = db::query_json(conn, &sql, &[a.q().into(), a.limit().into(), a.offset().into(), (only_debtors as i64).into()], None)?;
    for r in rows.iter_mut() {
        r["balance"] = json!(r["total_sales"].as_i64().unwrap_or(0) - r["total_paid"].as_i64().unwrap_or(0));
    }
    let total = db::scalar_i64(conn, &format!("SELECT count(*) FROM customers c WHERE {filter}"), &[a.q().into()])?;
    Ok(json!({ "rows": rows, "total": total }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    let IdParam { id } = p(params)?;
    let mut c = db::query_one(
        conn,
        &format!("SELECT c.*, {BALANCE_SQL} FROM customers c WHERE c.id = ?1 AND c.deleted = 0"),
        &[id.clone().into()],
        nano_shared::entity("customers"),
    )?
    .ok_or_else(|| ApiError::not_found("مشتری پیدا نشد"))?;
    c["balance"] = json!(c["total_sales"].as_i64().unwrap_or(0) - c["total_paid"].as_i64().unwrap_or(0));
    let idv: Vec<rusqlite::types::Value> = vec![id.into()];
    let sales = if ctx.can(Permission::SalesView) {
        json!(db::query_json(conn,
            "SELECT s.id, s.invoice_no, s.sale_date, s.total, s.status,
               coalesce((SELECT sum(amount) FROM payments WHERE sale_id = s.id AND status = 'valid' AND deleted = 0), 0) AS paid
             FROM sales s WHERE s.customer_id = ?1 AND s.deleted = 0 ORDER BY s.sale_date DESC, s.created_at DESC", &idv, None)?)
    } else { json!([]) };
    let payments = if ctx.can(Permission::PaymentsView) {
        json!(db::query_json(conn,
            "SELECT p.id, p.receipt_no, p.payment_date, p.amount, p.method, p.status, s.invoice_no
             FROM payments p LEFT JOIN sales s ON s.id = p.sale_id
             WHERE p.customer_id = ?1 AND p.deleted = 0 ORDER BY p.payment_date DESC, p.created_at DESC", &idv, None)?)
    } else { json!([]) };
    let warranties = if ctx.can(Permission::WarrantiesView) {
        json!(db::query_json(conn,
            "SELECT id, warranty_no, item_type, serial, description, start_date, end_date, status FROM warranties
             WHERE customer_id = ?1 AND deleted = 0 ORDER BY start_date DESC", &idv, None)?)
    } else { json!([]) };
    let services = if ctx.can(Permission::ServiceView) {
        json!(db::query_json(conn,
            "SELECT id, order_no, received_date, status, total, is_warranty_claim, problem FROM service_orders
             WHERE customer_id = ?1 AND deleted = 0 ORDER BY received_date DESC", &idv, None)?)
    } else { json!([]) };
    Ok(json!({ "customer": c, "sales": sales, "payments": payments, "warranties": warranties, "services": services }))
}

const FIELDS: &[&str] = &["full_name", "father_name", "phone", "phone2", "national_id", "address", "notes"];

pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match input.get("id").and_then(Value::as_str) {
        Some(id) => {
            let r = w.update("customers", id, m)?;
            w.audit("customers.updated", "customers", id, json!({ "name": r["full_name"] }))?;
            r
        }
        None => {
            m.insert("code".into(), json!(next_doc_no(&tx, "C")?));
            let r = w.create("customers", m)?;
            w.audit("customers.created", "customers", r["id"].as_str().unwrap_or_default(), json!({ "name": r["full_name"] }))?;
            r
        }
    };
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let IdParam { id } = p(params)?;
    let refs = db::scalar_i64(
        conn,
        "SELECT (SELECT count(*) FROM sales WHERE customer_id = ?1) + (SELECT count(*) FROM payments WHERE customer_id = ?1)
              + (SELECT count(*) FROM service_orders WHERE customer_id = ?1) + (SELECT count(*) FROM warranties WHERE customer_id = ?1)",
        &[id.clone().into()],
    )?;
    if refs > 0 {
        return Err(ApiError::business("این مشتری دارای فاکتور، پرداخت یا سرویس است و حذف نمی‌شود"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("customers", &id)?;
    w.audit("customers.deleted", "customers", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}
