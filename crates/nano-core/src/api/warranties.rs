//! Warranties (created automatically when a bicycle or battery is sold).

use nano_shared::Permission;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{p, settings, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{normalize_text, today};
use crate::writer::Writer;

/// `active` warranties whose end date has passed are reported as `expired`.
const EFFECTIVE_STATUS: &str = "CASE WHEN w.status = 'active' AND w.end_date < ?7 THEN 'expired' ELSE w.status END";

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::WarrantiesView)?;
    #[derive(Deserialize, Default)]
    struct P {
        #[serde(flatten)]
        list: ListParams,
        #[serde(default)]
        expiring_days: Option<i64>,
    }
    let a: P = p(params)?;
    let today = today();
    let until = a
        .expiring_days
        .map(|d| (chrono::Local::now().date_naive() + chrono::Duration::days(d)).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "9999-12-31".into());
    let sql = format!(
        "SELECT * FROM (SELECT w.id, w.warranty_no, w.item_type, w.item_id, w.serial, w.description, w.start_date, w.end_date,
                {EFFECTIVE_STATUS} AS status, w.sale_id, w.customer_id, c.full_name AS customer_name, c.phone AS customer_phone, s.invoice_no
         FROM warranties w JOIN customers c ON c.id = w.customer_id LEFT JOIN sales s ON s.id = w.sale_id
         WHERE w.deleted = 0 AND w.end_date <= ?5
           AND (w.warranty_no LIKE ?1 ESCAPE '\\' OR coalesce(w.serial,'') LIKE ?1 ESCAPE '\\' OR c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\'))
         WHERE (?2 = '' OR status = ?2) AND (?6 = 0 OR (status = 'active' AND end_date >= ?7))
         ORDER BY end_date LIMIT ?3 OFFSET ?4"
    );
    Ok(json!(db::query_json(
        conn,
        &sql,
        &[
            a.list.q().into(),
            a.list.status().into(),
            a.list.limit().into(),
            a.list.offset().into(),
            until.into(),
            (a.expiring_days.is_some() as i64).into(),
            today.into(),
        ],
        None,
    )?))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::WarrantiesView)?;
    let IdParam { id } = p(params)?;
    let mut w = db::query_one(
        conn,
        "SELECT w.*, s.invoice_no, s.sale_date FROM warranties w LEFT JOIN sales s ON s.id = w.sale_id WHERE w.id = ?1 AND w.deleted = 0",
        &[id.clone().into()],
        nano_shared::entity("warranties"),
    )?
    .ok_or_else(|| ApiError::not_found("گرانتی پیدا نشد"))?;
    if w["status"] == json!("active") && w["end_date"].as_str().unwrap_or("") < today().as_str() {
        w["status"] = json!("expired");
    }
    let customer = db::query_one(conn, "SELECT * FROM customers WHERE id = ?1", &[w["customer_id"].as_str().unwrap_or_default().to_string().into()], nano_shared::entity("customers"))?;
    let item_id = w["item_id"].as_str().unwrap_or_default().to_string();
    let item = match w["item_type"].as_str() {
        Some("bicycle") => db::query_one(conn, "SELECT id, brand, model, color, frame_serial, motor_serial, model_year, motor_power_w FROM bicycles WHERE id = ?1", &[item_id.clone().into()], None)?,
        Some("battery") => db::query_one(conn, "SELECT id, brand, model, serial, chemistry, voltage, capacity_ah FROM batteries WHERE id = ?1", &[item_id.clone().into()], None)?,
        _ => None,
    };
    let services = db::query_json(
        conn,
        "SELECT id, order_no, received_date, status, problem FROM service_orders WHERE warranty_id = ?1 AND deleted = 0 ORDER BY received_date DESC",
        &[id.into()],
        None,
    )?;
    Ok(json!({ "warranty": w, "customer": customer, "item": item, "services": services, "store": settings::get_all(conn)? }))
}

/// Quick warranty check by serial number, warranty number or phone.
pub fn lookup(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::WarrantiesView)?;
    #[derive(Deserialize)]
    struct P {
        q: String,
    }
    let a: P = p(params)?;
    let q = normalize_text(&a.q).to_uppercase();
    if q.len() < 3 {
        return Err(ApiError::validation("q", "حداقل ۳ حرف وارد کنید"));
    }
    Ok(json!(db::query_json(
        conn,
        "SELECT w.id, w.warranty_no, w.item_type, w.serial, w.description, w.start_date, w.end_date,
                CASE WHEN w.status = 'active' AND w.end_date < ?2 THEN 'expired' ELSE w.status END AS status,
                c.full_name AS customer_name, c.phone AS customer_phone
         FROM warranties w JOIN customers c ON c.id = w.customer_id
         WHERE w.deleted = 0 AND (upper(w.serial) = ?1 OR upper(w.warranty_no) = ?1 OR c.phone = ?1)
         ORDER BY w.end_date DESC",
        &[q.into(), today().into()],
        None,
    )?))
}

#[derive(Deserialize)]
struct VoidWarranty {
    id: String,
    reason: String,
}

pub fn void(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::WarrantiesEdit)?;
    let a: VoidWarranty = p(params)?;
    let reason = normalize_text(&a.reason);
    if reason.is_empty() {
        return Err(ApiError::validation("reason", "دلیل ابطال گرانتی الزامی است"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut patch = Map::new();
    patch.insert("status".into(), json!("void"));
    let row = w.update("warranties", &a.id, patch)?;
    w.audit("warranties.voided", "warranties", &a.id, json!({ "warranty_no": row["warranty_no"], "reason": reason }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}
