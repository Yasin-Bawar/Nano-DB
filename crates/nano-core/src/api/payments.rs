//! Customer payments (cash, bank, hawala, mobile money...). Payments are
//! append-only: a mistake is corrected by voiding the payment with a reason.

use nano_shared::Permission;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{next_doc_no, p, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{normalize_text, today};
use crate::writer::Writer;

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsView)?;
    let a: ListParams = p(params)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT p.id, p.receipt_no, p.payment_date, p.amount, p.method, p.reference, p.status, p.void_reason, p.notes, p.sync_state,
                p.customer_id, c.full_name AS customer_name, s.invoice_no, p.sale_id, u.full_name AS received_by_name
         FROM payments p JOIN customers c ON c.id = p.customer_id
         LEFT JOIN sales s ON s.id = p.sale_id LEFT JOIN users u ON u.id = p.received_by
         WHERE p.deleted = 0 AND p.payment_date BETWEEN ?2 AND ?3 AND (?4 = '' OR p.status = ?4)
           AND (p.receipt_no LIKE ?1 ESCAPE '\\' OR c.full_name LIKE ?1 ESCAPE '\\' OR coalesce(s.invoice_no,'') LIKE ?1 ESCAPE '\\' OR coalesce(p.reference,'') LIKE ?1 ESCAPE '\\')
         ORDER BY p.payment_date DESC, p.created_at DESC LIMIT ?5 OFFSET ?6",
        &[a.q().into(), a.from().into(), a.to().into(), a.status().into(), a.limit().into(), a.offset().into()],
        nano_shared::entity("payments"),
    )?))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_payment(
    tx: &rusqlite::Transaction<'_>,
    w: &Writer<'_, '_>,
    customer_id: &str,
    sale_id: Option<&str>,
    amount: i64,
    method: &str,
    date: &str,
    reference: Option<&str>,
    notes: Option<&str>,
) -> ApiResult<Map<String, Value>> {
    let mut m = Map::new();
    m.insert("receipt_no".into(), json!(next_doc_no(tx, "RCP")?));
    m.insert("customer_id".into(), json!(customer_id));
    m.insert("sale_id".into(), json!(sale_id));
    m.insert("amount".into(), json!(amount));
    m.insert("method".into(), json!(method));
    m.insert("payment_date".into(), json!(date));
    m.insert("reference".into(), json!(reference.map(normalize_text).filter(|s| !s.is_empty())));
    m.insert("notes".into(), json!(notes.map(normalize_text).filter(|s| !s.is_empty())));
    m.insert("status".into(), json!("valid"));
    m.insert("received_by".into(), json!(w.ctx.user_id));
    w.create("payments", m)
}

#[derive(Deserialize)]
struct CreatePayment {
    customer_id: String,
    #[serde(default)]
    sale_id: Option<String>,
    amount: i64,
    #[serde(default = "cash")]
    method: String,
    #[serde(default)]
    payment_date: Option<String>,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

fn cash() -> String {
    "cash".into()
}

pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsCreate)?;
    let a: CreatePayment = p(params)?;
    if a.amount <= 0 {
        return Err(ApiError::validation("amount", "مبلغ باید بزرگتر از صفر باشد"));
    }
    if db::get_row(conn, "customers", &a.customer_id)?.is_none() {
        return Err(ApiError::validation("customer_id", "مشتری پیدا نشد"));
    }
    let sale_id = a.sale_id.filter(|s| !s.is_empty());
    if let Some(sid) = &sale_id {
        let sale = db::get_row(conn, "sales", sid)?.ok_or_else(|| ApiError::validation("sale_id", "فاکتور پیدا نشد"))?;
        if sale["customer_id"].as_str() != Some(a.customer_id.as_str()) {
            return Err(ApiError::validation("sale_id", "این فاکتور مربوط به مشتری دیگری است"));
        }
        if sale["status"] != json!("completed") {
            return Err(ApiError::business("برای فاکتور باطل شده پرداخت ثبت نمی‌شود"));
        }
        let paid = db::scalar_i64(conn, "SELECT sum(amount) FROM payments WHERE sale_id = ?1 AND status = 'valid' AND deleted = 0", &[sid.clone().into()])?;
        let balance = sale["total"].as_i64().unwrap_or(0) - paid;
        if a.amount > balance {
            return Err(ApiError::validation("amount", format!("مبلغ بیشتر از باقی‌مانده فاکتور است (باقی‌مانده: {balance})")));
        }
    }
    let date = a.payment_date.filter(|s| !s.is_empty()).unwrap_or_else(today);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = write_payment(&tx, &w, &a.customer_id, sale_id.as_deref(), a.amount, &a.method, &date, a.reference.as_deref(), a.notes.as_deref())?;
    w.audit("payments.created", "payments", row["id"].as_str().unwrap_or_default(), json!({ "receipt_no": row["receipt_no"], "amount": a.amount }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

#[derive(Deserialize)]
struct VoidPayment {
    id: String,
    reason: String,
}

pub fn void(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsVoid)?;
    let a: VoidPayment = p(params)?;
    let reason = normalize_text(&a.reason);
    if reason.is_empty() {
        return Err(ApiError::validation("reason", "دلیل ابطال الزامی است"));
    }
    let pm = db::get_row(conn, "payments", &a.id)?.ok_or_else(|| ApiError::not_found("پرداخت پیدا نشد"))?;
    if pm["status"] != json!("valid") {
        return Err(ApiError::business("این پرداخت قبلاً باطل شده است"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut patch = Map::new();
    patch.insert("status".into(), json!("voided"));
    patch.insert("void_reason".into(), json!(reason));
    let row = w.update("payments", &a.id, patch)?;
    w.audit("payments.voided", "payments", &a.id, json!({ "receipt_no": pm["receipt_no"], "reason": reason }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}
