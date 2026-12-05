//! Repair and service orders (including warranty claims).

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, settings, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::today;
use crate::writer::Writer;

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceView)?;
    let a: ListParams = p(params)?;
    let open_only = a.status.as_deref() == Some("open");
    Ok(json!(db::query_json(
        conn,
        "SELECT o.id, o.order_no, o.received_date, o.promised_date, o.delivered_date, o.status, o.is_warranty_claim, o.problem,
                o.total, o.sync_state, c.full_name AS customer_name, c.phone AS customer_phone,
                b.frame_serial AS bicycle_serial, bt.serial AS battery_serial, o.item_description, t.full_name AS technician_name
         FROM service_orders o JOIN customers c ON c.id = o.customer_id
         LEFT JOIN bicycles b ON b.id = o.bicycle_id LEFT JOIN batteries bt ON bt.id = o.battery_id
         LEFT JOIN users t ON t.id = o.technician_id
         WHERE o.deleted = 0 AND o.received_date BETWEEN ?2 AND ?3
           AND (?4 = '' OR o.status = ?4 OR (?5 = 1 AND o.status NOT IN ('delivered', 'cancelled')))
           AND (o.order_no LIKE ?1 ESCAPE '\\' OR c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\'
                OR coalesce(b.frame_serial,'') LIKE ?1 ESCAPE '\\' OR coalesce(bt.serial,'') LIKE ?1 ESCAPE '\\' OR o.problem LIKE ?1 ESCAPE '\\')
         ORDER BY o.received_date DESC, o.created_at DESC LIMIT ?6 OFFSET ?7",
        &[
            a.q().into(),
            a.from().into(),
            a.to().into(),
            if open_only { String::new() } else { a.status() }.into(),
            (open_only as i64).into(),
            a.limit().into(),
            a.offset().into(),
        ],
        nano_shared::entity("service_orders"),
    )?))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceView)?;
    let IdParam { id } = p(params)?;
    let o = db::query_one(
        conn,
        "SELECT o.*, t.full_name AS technician_name FROM service_orders o LEFT JOIN users t ON t.id = o.technician_id WHERE o.id = ?1 AND o.deleted = 0",
        &[id.into()],
        nano_shared::entity("service_orders"),
    )?
    .ok_or_else(|| ApiError::not_found("سفارش سرویس پیدا نشد"))?;
    let s = |col: &str| o[col].as_str().unwrap_or_default().to_string();
    let customer = db::query_one(conn, "SELECT * FROM customers WHERE id = ?1", &[s("customer_id").into()], nano_shared::entity("customers"))?;
    let bicycle = db::query_one(conn, "SELECT id, brand, model, color, frame_serial, motor_serial FROM bicycles WHERE id = ?1", &[s("bicycle_id").into()], None)?;
    let battery = db::query_one(conn, "SELECT id, brand, model, serial, voltage, capacity_ah FROM batteries WHERE id = ?1", &[s("battery_id").into()], None)?;
    let warranty = db::query_one(conn, "SELECT id, warranty_no, start_date, end_date, status FROM warranties WHERE id = ?1", &[s("warranty_id").into()], None)?;
    Ok(json!({ "order": o, "customer": customer, "bicycle": bicycle, "battery": battery, "warranty": warranty, "store": settings::get_all(conn)? }))
}

const FIELDS: &[&str] = &[
    "customer_id", "bicycle_id", "battery_id", "warranty_id", "item_description", "is_warranty_claim", "received_date",
    "promised_date", "problem", "diagnosis", "work_done", "status", "technician_id", "labor_cost", "parts_cost", "delivered_date", "notes",
];

pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &["customer_id", "bicycle_id", "battery_id", "warranty_id", "technician_id", "status", "received_date", "promised_date", "delivered_date"]);
    for k in ["bicycle_id", "battery_id", "warranty_id", "technician_id", "promised_date", "delivered_date"] {
        if m.get(k).and_then(Value::as_str) == Some("") {
            m.insert(k.into(), Value::Null);
        }
    }
    let id = input.get("id").and_then(Value::as_str).map(str::to_string);
    let existing = match &id {
        Some(id) => Some(db::get_row(conn, "service_orders", id)?.ok_or_else(|| ApiError::not_found("سفارش سرویس پیدا نشد"))?),
        None => None,
    };
    let merged = |m: &serde_json::Map<String, Value>, k: &str| -> Value {
        m.get(k).cloned().or_else(|| existing.as_ref().and_then(|e| e.get(k).cloned())).unwrap_or(Value::Null)
    };
    if existing.as_ref().is_some_and(|e| matches!(e["status"].as_str(), Some("delivered" | "cancelled")))
        && !ctx.can(Permission::SettingsManage)
    {
        return Err(ApiError::business("سفارش تحویل‌شده یا لغوشده فقط توسط مدیر قابل ویرایش است"));
    }

    // Warranty claims must reference a warranty that is valid on the receive date.
    let is_claim = merged(&m, "is_warranty_claim") == json!(true);
    let received = merged(&m, "received_date").as_str().map(str::to_string).unwrap_or_else(today);
    if is_claim {
        let wid = merged(&m, "warranty_id").as_str().map(str::to_string)
            .ok_or_else(|| ApiError::validation("warranty_id", "برای ادعای گرانتی، گرانتی را انتخاب کنید"))?;
        let w = db::get_row(conn, "warranties", &wid)?.ok_or_else(|| ApiError::validation("warranty_id", "گرانتی پیدا نشد"))?;
        if w["status"] != json!("active") || w["end_date"].as_str().unwrap_or("") < received.as_str() {
            return Err(ApiError::validation("warranty_id", "گرانتی فعال نیست یا تاریخ آن ختم شده است"));
        }
        if w["customer_id"] != merged(&m, "customer_id") {
            return Err(ApiError::validation("warranty_id", "این گرانتی مربوط به مشتری دیگری است"));
        }
    }
    let labor = merged(&m, "labor_cost").as_i64().unwrap_or(0);
    let parts = merged(&m, "parts_cost").as_i64().unwrap_or(0);
    m.insert("labor_cost".into(), json!(labor));
    m.insert("parts_cost".into(), json!(parts));
    m.insert("total".into(), json!(labor + parts));
    m.insert("is_warranty_claim".into(), json!(is_claim));
    if merged(&m, "status") == json!("delivered") && merged(&m, "delivered_date").is_null() {
        m.insert("delivered_date".into(), json!(today()));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match &id {
        Some(id) => {
            let r = w.update("service_orders", id, m)?;
            w.audit("service.updated", "service_orders", id, json!({ "order_no": r["order_no"], "status": r["status"] }))?;
            r
        }
        None => {
            m.insert("order_no".into(), json!(next_doc_no(&tx, "SRV")?));
            m.entry("status").or_insert(json!("received"));
            m.entry("received_date").or_insert(json!(received));
            let r = w.create("service_orders", m)?;
            w.audit("service.created", "service_orders", r["id"].as_str().unwrap_or_default(), json!({ "order_no": r["order_no"] }))?;
            r
        }
    };
    tx.commit()?;
    Ok(Value::Object(row))
}

/// Active employees that can be assigned to a service order.
pub fn technicians(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::ServiceView)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT id, full_name, role FROM users WHERE deleted = 0 AND active = 1 ORDER BY role = 'technician' DESC, full_name",
        &[],
        None,
    )?))
}

/// Bicycles and batteries the customer bought here, with their warranty (if any).
pub fn customer_items(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceView)?;
    #[derive(serde::Deserialize)]
    struct P {
        customer_id: String,
    }
    let a: P = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT i.item_type, i.item_id, i.description, s.sale_date, s.invoice_no,
                coalesce(b.frame_serial, bt.serial) AS serial,
                w.id AS warranty_id, w.warranty_no, w.end_date,
                CASE WHEN w.status = 'active' AND w.end_date < ?2 THEN 'expired' ELSE w.status END AS warranty_status
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         LEFT JOIN bicycles b ON i.item_type = 'bicycle' AND b.id = i.item_id
         LEFT JOIN batteries bt ON i.item_type = 'battery' AND bt.id = i.item_id
         LEFT JOIN warranties w ON w.sale_id = s.id AND w.item_id = i.item_id AND w.deleted = 0
         WHERE s.customer_id = ?1 AND s.status = 'completed' AND s.deleted = 0 AND i.deleted = 0
           AND i.item_type IN ('bicycle', 'battery')
         ORDER BY s.sale_date DESC",
        &[a.customer_id.clone().into(), today().into()],
        None,
    )?;
    // Batteries installed on a sold bicycle have their own warranty but no invoice line.
    let extra = db::query_json(
        conn,
        "SELECT w.item_type, w.item_id, w.description, w.start_date AS sale_date, s.invoice_no, w.serial,
                w.id AS warranty_id, w.warranty_no, w.end_date,
                CASE WHEN w.status = 'active' AND w.end_date < ?2 THEN 'expired' ELSE w.status END AS warranty_status
         FROM warranties w LEFT JOIN sales s ON s.id = w.sale_id
         WHERE w.customer_id = ?1 AND w.deleted = 0 ORDER BY w.start_date DESC",
        &[a.customer_id.into(), today().into()],
        None,
    )?;
    let mut rows = rows;
    for e in extra {
        if !rows.iter().any(|r| r["item_id"] == e["item_id"]) {
            rows.push(e);
        }
    }
    Ok(json!(rows))
}
