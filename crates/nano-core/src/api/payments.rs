//! Money in from a customer, money out to a supplier.
//!
//! **Append-only**, like the stock ledger and for the same reason: an account
//! balance is the sum of these rows, so there is no stored debt figure anywhere
//! for a screen to overwrite. A payment entered by mistake is undone by
//! `payments.reverse`, which writes its opposite and leaves both in the record.
//!
//! A payment may name the sale or purchase it settles, or no document at all —
//! a customer clearing part of what they owe across several sales is normal and
//! should not need the clerk to decide which sale the note belongs to.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

#[derive(serde::Deserialize)]
struct Create {
    #[serde(default)]
    payment_date: Option<String>,
    direction: String,
    party_kind: String,
    party_id: String,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    method: Option<String>,
    /// The sale or purchase being settled, when there is one.
    #[serde(default)]
    ref_entity: Option<String>,
    #[serde(default)]
    ref_id: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// The name of the party, read from its own table so a receipt still reads
/// correctly after a rename, and so a payment cannot be filed against a
/// customer or supplier that does not exist.
fn party_name(conn: &Connection, kind: &str, id: &str) -> ApiResult<String> {
    let (table, field, missing) = match kind {
        "customer" => ("customers", "full_name", "مشتری پیدا نشد"),
        "supplier" => ("suppliers", "name", "تأمین‌کننده پیدا نشد"),
        _ => return Err(ApiError::validation("party_kind", "طرف حساب معتبر نیست")),
    };
    let row = db::get_row(conn, table, id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::validation("party_id", missing))?;
    Ok(row[field].as_str().unwrap_or_default().to_string())
}

pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsEdit)?;
    let a: Create = p(params)?;
    if !nano_shared::models::PAYMENT_DIRECTIONS.contains(&a.direction.as_str()) {
        return Err(ApiError::validation("direction", "جهت پرداخت معتبر نیست"));
    }
    let amount = a.amount.unwrap_or(0);
    if amount <= 0 {
        return Err(ApiError::validation("amount", "مبلغ باید عددی مثبت باشد"));
    }
    let name = party_name(conn, &a.party_kind, &a.party_id)?;

    // A reference, if given, must point at a document of the right kind that
    // actually belongs to this party — otherwise a payment lands on one
    // account and a sale on another, and neither statement adds up.
    if let Some(ref_id) = a.ref_id.as_deref().filter(|s| !s.is_empty()) {
        match a.ref_entity.as_deref() {
            Some("sales") => {
                let sale = db::get_row(conn, "sales", ref_id)?
                    .filter(|r| r["deleted"] != json!(true))
                    .ok_or_else(|| ApiError::validation("ref_id", "فروش پیدا نشد"))?;
                if sale["customer_id"].as_str().unwrap_or_default() != a.party_id {
                    return Err(ApiError::validation("ref_id", "این فروش به نام این مشتری نیست"));
                }
            }
            Some("purchases") => {
                let pur = db::get_row(conn, "purchases", ref_id)?
                    .filter(|r| r["deleted"] != json!(true))
                    .ok_or_else(|| ApiError::validation("ref_id", "خرید پیدا نشد"))?;
                if pur["supplier_id"].as_str().unwrap_or_default() != a.party_id {
                    return Err(ApiError::validation("ref_id", "این خرید از این تأمین‌کننده نیست"));
                }
            }
            _ => return Err(ApiError::validation("ref_entity", "سند مرجع معتبر نیست")),
        }
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut row = Map::new();
    row.insert("doc_no".into(), json!(next_doc_no(&tx, if a.direction == "in" { "RCV" } else { "PAY" })?));
    row.insert("payment_date".into(), json!(a.payment_date.unwrap_or_else(crate::util::today)));
    row.insert("direction".into(), json!(a.direction));
    row.insert("party_kind".into(), json!(a.party_kind));
    row.insert("party_id".into(), json!(a.party_id));
    row.insert("party_name".into(), json!(name));
    row.insert("amount".into(), json!(amount));
    row.insert("method".into(), json!(a.method.unwrap_or_else(|| "cash".into())));
    row.insert("ref_entity".into(), json!(a.ref_entity));
    row.insert("ref_id".into(), json!(a.ref_id));
    row.insert("note".into(), json!(a.note));
    normalize_fields(
        &mut row,
        &["doc_no", "payment_date", "direction", "party_kind", "party_id", "method", "ref_entity", "ref_id"],
    );
    let saved = w.create("payments", row)?;
    let id = saved["id"].as_str().unwrap_or_default().to_string();
    w.audit(
        if saved["direction"] == json!("in") { "payments.received" } else { "payments.paid" },
        "payments",
        &id,
        json!({ "doc_no": saved["doc_no"], "amount": amount, "party": saved["party_name"] }),
    )?;
    tx.commit()?;

    // The balance after this payment, so the screen can show the clerk what is
    // left without a second round trip.
    let balance = match saved["party_kind"].as_str() {
        Some("customer") => super::accounts::customer_balance(conn, saved["party_id"].as_str().unwrap_or(""))?,
        _ => super::accounts::supplier_balance(conn, saved["party_id"].as_str().unwrap_or(""))?,
    };
    Ok(json!({ "payment": saved, "balance": balance }))
}

/// Undo a payment by writing its opposite.
///
/// Nothing is edited or removed: the original row stays, the reversal points at
/// it, and the two cancel in every balance. A receipt already handed to a
/// customer therefore still matches a record in the system.
pub fn reverse(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsEdit)?;
    #[derive(serde::Deserialize)]
    struct Args {
        id: String,
        #[serde(default)]
        note: Option<String>,
    }
    let a: Args = p(params)?;
    let original = db::get_row(conn, "payments", &a.id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("پرداخت پیدا نشد"))?;
    let reason = a.note.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
        ApiError::validation("note", "دلیل برگشت پرداخت را بنویسید")
    })?;

    // Reversing a reversal would net to the original amount again, which is
    // never what anyone means by it.
    if original["ref_entity"] == json!("payments") {
        return Err(ApiError::business("این سند خودش برگشت یک پرداخت است"));
    }
    if db::query_one(
        conn,
        "SELECT 1 AS found FROM payments WHERE deleted = 0 AND ref_entity = 'payments' AND ref_id = ?1",
        &[a.id.clone().into()],
        None,
    )?
    .is_some()
    {
        return Err(ApiError::business("این پرداخت قبلاً برگشت داده شده است"));
    }

    let flipped = if original["direction"] == json!("in") { "out" } else { "in" };
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut row = Map::new();
    row.insert("doc_no".into(), json!(next_doc_no(&tx, if flipped == "in" { "RCV" } else { "PAY" })?));
    row.insert("payment_date".into(), json!(crate::util::today()));
    row.insert("direction".into(), json!(flipped));
    row.insert("party_kind".into(), json!(original["party_kind"]));
    row.insert("party_id".into(), json!(original["party_id"]));
    row.insert("party_name".into(), json!(original["party_name"]));
    row.insert("amount".into(), json!(original["amount"]));
    row.insert("method".into(), json!(original["method"]));
    row.insert("ref_entity".into(), json!("payments"));
    row.insert("ref_id".into(), json!(a.id));
    row.insert(
        "note".into(),
        json!(format!("برگشت سند {}: {reason}", original["doc_no"].as_str().unwrap_or_default())),
    );
    let saved = w.create("payments", row)?;
    w.audit(
        "payments.reversed",
        "payments",
        &a.id,
        json!({ "reversal": saved["doc_no"], "amount": original["amount"], "reason": reason }),
    )?;
    tx.commit()?;
    Ok(json!({ "payment": saved }))
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsView)?;
    #[derive(serde::Deserialize)]
    struct Args {
        #[serde(flatten)]
        page: ListParams,
        #[serde(default)]
        direction: Option<String>,
        #[serde(default)]
        party_id: Option<String>,
    }
    let a: Args = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT pm.id, pm.doc_no, pm.payment_date, pm.direction, pm.party_kind, pm.party_id,
                pm.party_name, pm.amount, pm.method, pm.ref_entity, pm.ref_id, pm.note,
                pm.sync_state, u.full_name AS recorded_by_name,
                EXISTS(SELECT 1 FROM payments r WHERE r.deleted = 0
                       AND r.ref_entity = 'payments' AND r.ref_id = pm.id) AS reversed
         FROM payments pm LEFT JOIN users u ON u.id = pm.created_by
         WHERE pm.deleted = 0 AND pm.payment_date BETWEEN ?2 AND ?3
           AND (?6 = '' OR pm.direction = ?6)
           AND (?7 = '' OR pm.party_id = ?7)
           AND (pm.party_name LIKE ?1 ESCAPE '\\' OR pm.doc_no LIKE ?1 ESCAPE '\\'
                OR coalesce(pm.note,'') LIKE ?1 ESCAPE '\\')
         ORDER BY pm.payment_date DESC, pm.created_at DESC LIMIT ?4 OFFSET ?5",
        &[
            a.page.q().into(),
            a.page.from().into(),
            a.page.to().into(),
            a.page.limit().into(),
            a.page.offset().into(),
            a.direction.clone().unwrap_or_default().into(),
            a.party_id.clone().unwrap_or_default().into(),
        ],
        None,
    )?;
    // `EXISTS` is an integer in SQLite, and `reversed` is not a declared column
    // so nothing maps it back. Left as 1/0 it would be a lie to the TypeScript
    // interface, which calls it a boolean.
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|mut r| {
            if let Some(obj) = r.as_object_mut() {
                let reversed = obj.get("reversed").and_then(Value::as_i64).unwrap_or(0) != 0;
                obj.insert("reversed".into(), json!(reversed));
            }
            r
        })
        .collect();
    let totals = db::query_one(
        conn,
        "SELECT coalesce(sum(CASE WHEN direction = 'in' THEN amount ELSE 0 END), 0) AS received,
                coalesce(sum(CASE WHEN direction = 'out' THEN amount ELSE 0 END), 0) AS paid
         FROM payments WHERE deleted = 0 AND payment_date BETWEEN ?1 AND ?2",
        &[a.page.from().into(), a.page.to().into()],
        None,
    )?
    .unwrap_or(json!({}));
    Ok(json!({
        "rows": rows,
        "received": totals["received"],
        "paid": totals["paid"],
        "from": a.page.from(),
        "to": a.page.to(),
    }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PaymentsView)?;
    let IdParam { id } = p(params)?;
    let row = db::get_row(conn, "payments", &id)?
        .filter(|r| r["deleted"] != json!(true))
        .ok_or_else(|| ApiError::not_found("پرداخت پیدا نشد"))?;
    Ok(Value::Object(row))
}

pub fn dispatch(conn: &Connection, ctx: &Ctx, method: &str, params: Value) -> ApiResult<Value> {
    match method {
        "payments.create" => create(conn, ctx, params),
        "payments.reverse" => reverse(conn, ctx, params),
        "payments.list" => list(conn, ctx, params),
        "payments.get" => get(conn, ctx, params),
        _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
    }
}
