//! What it costs to keep the shop open.
//!
//! Rent, power, wages, transport. None of it is the price of goods, so none of
//! it belongs in the stock ledger — but without it «سود واقعی» is not real
//! profit, only gross margin. An expense is therefore its own record, kept here
//! so the monthly figure can be subtracted honestly.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

#[derive(serde::Deserialize)]
struct Save {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    expense_date: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    paid_to: Option<String>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ExpensesView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT e.id, e.doc_no, e.expense_date, e.category, e.amount, e.paid_to, e.method,
                e.note, e.sync_state, u.full_name AS recorded_by_name
         FROM expenses e LEFT JOIN users u ON u.id = e.created_by
         WHERE e.deleted = 0 AND e.expense_date BETWEEN ?2 AND ?3
           AND (coalesce(e.paid_to,'') LIKE ?1 ESCAPE '\\' OR e.doc_no LIKE ?1 ESCAPE '\\'
                OR coalesce(e.note,'') LIKE ?1 ESCAPE '\\')
         ORDER BY e.expense_date DESC, e.created_at DESC LIMIT ?4 OFFSET ?5",
        &[a.q().into(), a.from().into(), a.to().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    let by_category = db::query_json(
        conn,
        "SELECT category, sum(amount) AS amount, count(*) AS entries FROM expenses
         WHERE deleted = 0 AND expense_date BETWEEN ?1 AND ?2
         GROUP BY category ORDER BY sum(amount) DESC",
        &[a.from().into(), a.to().into()],
        None,
    )?;
    let total: i64 = by_category.iter().filter_map(|r| r["amount"].as_i64()).sum();
    Ok(json!({ "rows": rows, "by_category": by_category, "total": total, "from": a.from(), "to": a.to() }))
}

pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ExpensesEdit)?;
    let a: Save = p(params)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    let mut row = Map::new();
    row.insert("expense_date".into(), json!(a.expense_date.unwrap_or_else(crate::util::today)));
    row.insert("category".into(), json!(a.category.unwrap_or_else(|| "other".into())));
    row.insert("amount".into(), json!(a.amount.unwrap_or(0)));
    row.insert("paid_to".into(), json!(a.paid_to));
    row.insert("method".into(), json!(a.method.unwrap_or_else(|| "cash".into())));
    row.insert("note".into(), json!(a.note));
    normalize_fields(&mut row, &["expense_date", "category", "method"]);

    let saved = match a.id.filter(|s| !s.is_empty()) {
        Some(id) => w.update("expenses", &id, row)?,
        None => {
            row.insert("doc_no".into(), json!(next_doc_no(&tx, "EXP")?));
            w.create("expenses", row)?
        }
    };
    w.audit(
        "expenses.saved",
        "expenses",
        saved["id"].as_str().unwrap_or_default(),
        json!({ "doc_no": saved["doc_no"], "amount": saved["amount"], "category": saved["category"] }),
    )?;
    tx.commit()?;
    Ok(Value::Object(saved))
}

pub fn delete(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ExpensesEdit)?;
    let IdParam { id } = p(params)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("expenses", &id)?;
    w.audit("expenses.deleted", "expenses", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

/// Expenses month by month, for the chart on the accounting page.
pub fn monthly(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ExpensesView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT substr(expense_date, 1, 7) AS month, sum(amount) AS amount FROM expenses
         WHERE deleted = 0 AND expense_date BETWEEN ?1 AND ?2
         GROUP BY month ORDER BY month",
        &[a.from().into(), a.to().into()],
        None,
    )?;
    Ok(json!({ "rows": rows, "from": a.from(), "to": a.to() }))
}

pub fn dispatch(conn: &Connection, ctx: &Ctx, method: &str, params: Value) -> ApiResult<Value> {
    match method {
        "expenses.list" => list(conn, ctx, params),
        "expenses.save" => save(conn, ctx, params),
        "expenses.delete" => delete(conn, ctx, params),
        "expenses.monthly" => monthly(conn, ctx, params),
        _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
    }
}
