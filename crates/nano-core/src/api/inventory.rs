//! Inventory: bicycles and batteries (serialised items) and parts/accessories
//! (quantity items tracked with an append-only stock ledger, which merges
//! safely when several computers sell offline).

use nano_shared::Permission;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

/// Statuses an employee may set by hand. `sold`/`installed` are set only by
/// sales and battery assignment.
const MANUAL_BICYCLE_STATUSES: &[&str] = &["in_stock", "reserved", "in_service", "returned", "written_off"];
const MANUAL_BATTERY_STATUSES: &[&str] = &["in_stock", "in_service", "returned", "written_off"];

fn hide_cost(ctx: &Ctx, rows: &mut [Value]) {
    if !ctx.can(Permission::InventoryViewCost) {
        for r in rows.iter_mut() {
            if let Some(o) = r.as_object_mut() {
                o.remove("purchase_price");
                o.remove("unit_cost");
            }
        }
    }
}

// ---------------------------------------------------------------- bicycles

pub fn bicycles_list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    let a: ListParams = p(params)?;
    let mut rows = db::query_json(
        conn,
        "SELECT b.id, b.brand, b.model, b.color, b.frame_serial, b.motor_serial, b.model_year, b.motor_power_w, b.received_date,
                b.purchase_price, b.sale_price, b.warranty_months, b.status, b.battery_id, b.sync_state,
                bt.serial AS battery_serial
         FROM bicycles b LEFT JOIN batteries bt ON bt.id = b.battery_id
         WHERE b.deleted = 0 AND (?2 = '' OR b.status = ?2)
           AND (b.brand LIKE ?1 ESCAPE '\\' OR b.model LIKE ?1 ESCAPE '\\' OR b.frame_serial LIKE ?1 ESCAPE '\\'
                OR coalesce(b.motor_serial,'') LIKE ?1 ESCAPE '\\' OR coalesce(b.color,'') LIKE ?1 ESCAPE '\\')
         ORDER BY b.created_at DESC LIMIT ?3 OFFSET ?4",
        &[a.q().into(), a.status().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    hide_cost(ctx, &mut rows);
    Ok(json!(rows))
}

pub fn bicycles_get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    let IdParam { id } = p(params)?;
    let mut b = db::query_one(conn, "SELECT * FROM bicycles WHERE id = ?1 AND deleted = 0", &[id.clone().into()], nano_shared::entity("bicycles"))?
        .ok_or_else(|| ApiError::not_found("بایسکل پیدا نشد"))?;
    hide_cost(ctx, std::slice::from_mut(&mut b));
    let battery = match b["battery_id"].as_str() {
        Some(bid) => db::query_one(conn, "SELECT id, serial, brand, model, voltage, capacity_ah, status FROM batteries WHERE id = ?1", &[bid.to_string().into()], None)?,
        None => None,
    };
    let idv: Vec<rusqlite::types::Value> = vec![id.into()];
    let sale = db::query_one(
        conn,
        "SELECT s.id, s.invoice_no, s.sale_date, s.status, c.full_name AS customer_name, c.id AS customer_id
         FROM sale_items i JOIN sales s ON s.id = i.sale_id JOIN customers c ON c.id = s.customer_id
         WHERE i.item_type = 'bicycle' AND i.item_id = ?1 AND s.status = 'completed' AND s.deleted = 0 AND i.deleted = 0 ORDER BY s.created_at DESC LIMIT 1",
        &idv,
        None,
    )?;
    let warranties = db::query_json(conn, "SELECT id, warranty_no, start_date, end_date, status FROM warranties WHERE item_type = 'bicycle' AND item_id = ?1 AND deleted = 0", &idv, None)?;
    let services = db::query_json(conn, "SELECT id, order_no, received_date, status, problem FROM service_orders WHERE bicycle_id = ?1 AND deleted = 0 ORDER BY received_date DESC", &idv, None)?;
    Ok(json!({ "bicycle": b, "battery": battery, "sale": sale, "warranties": warranties, "services": services }))
}

const BICYCLE_FIELDS: &[&str] = &[
    "brand", "model", "color", "frame_serial", "motor_serial", "model_year", "motor_power_w", "supplier",
    "received_date", "purchase_price", "sale_price", "warranty_months", "status", "battery_id", "notes",
];

fn serial_taken(conn: &Connection, table: &str, col: &str, serial: &str, except: &str) -> ApiResult<bool> {
    Ok(db::scalar_i64(
        conn,
        &format!("SELECT count(*) FROM {table} WHERE upper({col}) = upper(?1) AND deleted = 0 AND id <> ?2"),
        &[serial.to_string().into(), except.to_string().into()],
    )? > 0)
}

pub fn bicycles_save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, BICYCLE_FIELDS);
    normalize_fields(&mut m, &["status", "battery_id", "received_date"]);
    if let Some(Value::String(s)) = m.get_mut("frame_serial") {
        *s = s.to_uppercase();
    }
    if !ctx.can(Permission::InventoryViewCost) {
        m.remove("purchase_price");
    }
    let id = input.get("id").and_then(Value::as_str).map(str::to_string);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let existing = match &id {
        Some(id) => Some(db::get_row(&tx, "bicycles", id)?.ok_or_else(|| ApiError::not_found("بایسکل پیدا نشد"))?),
        None => None,
    };
    let current_status = existing.as_ref().and_then(|e| e["status"].as_str()).unwrap_or("in_stock").to_string();
    let new_status = m.get("status").and_then(Value::as_str).unwrap_or(&current_status).to_string();
    if new_status != current_status && (current_status == "sold" || !MANUAL_BICYCLE_STATUSES.contains(&new_status.as_str())) {
        return Err(ApiError::business("وضعیت بایسکل فروخته شده فقط با ابطال فاکتور تغییر می‌کند"));
    }
    m.insert("status".into(), json!(new_status));
    if let Some(serial) = m.get("frame_serial").and_then(Value::as_str) {
        if serial_taken(&tx, "bicycles", "frame_serial", serial, id.as_deref().unwrap_or(""))? {
            return Err(ApiError::validation("frame_serial", "بایسکل دیگری با این شماره شاسی ثبت شده است"));
        }
    }

    // Battery assignment.
    let old_battery = existing.as_ref().and_then(|e| e["battery_id"].as_str()).map(str::to_string);
    let new_battery = if m.contains_key("battery_id") { m["battery_id"].as_str().map(str::to_string) } else { old_battery.clone() };
    if old_battery != new_battery && current_status == "sold" {
        return Err(ApiError::business("بتری بایسکل فروخته شده قابل تغییر نیست"));
    }
    if let Some(bid) = new_battery.as_deref().filter(|b| Some(*b) != old_battery.as_deref()) {
        let bt = db::get_row(&tx, "batteries", bid)?.ok_or_else(|| ApiError::validation("battery_id", "بتری پیدا نشد"))?;
        if bt["status"] != json!("in_stock") {
            return Err(ApiError::validation("battery_id", "این بتری در گدام موجود نیست"));
        }
    }

    let row = match &id {
        Some(id) => w.update("bicycles", id, m)?,
        None => w.create("bicycles", m)?,
    };
    let bike_id = row["id"].as_str().unwrap_or_default().to_string();
    if old_battery != new_battery {
        if let Some(old) = old_battery {
            let mut patch = Map::new();
            patch.insert("status".into(), json!("in_stock"));
            patch.insert("bicycle_id".into(), Value::Null);
            w.update("batteries", &old, patch)?;
        }
        if let Some(new) = &new_battery {
            let mut patch = Map::new();
            patch.insert("status".into(), json!("installed"));
            patch.insert("bicycle_id".into(), json!(bike_id));
            w.update("batteries", new, patch)?;
        }
    }
    w.audit(if id.is_some() { "bicycles.updated" } else { "bicycles.created" }, "bicycles", &bike_id, json!({ "serial": row["frame_serial"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

// --------------------------------------------------------------- batteries

pub fn batteries_list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    let a: ListParams = p(params)?;
    let mut rows = db::query_json(
        conn,
        "SELECT bt.id, bt.brand, bt.model, bt.serial, bt.chemistry, bt.voltage, bt.capacity_ah, bt.received_date,
                bt.purchase_price, bt.sale_price, bt.warranty_months, bt.status, bt.bicycle_id, bt.sync_state,
                b.frame_serial AS bicycle_serial
         FROM batteries bt LEFT JOIN bicycles b ON b.id = bt.bicycle_id
         WHERE bt.deleted = 0 AND (?2 = '' OR bt.status = ?2)
           AND (bt.brand LIKE ?1 ESCAPE '\\' OR coalesce(bt.model,'') LIKE ?1 ESCAPE '\\' OR bt.serial LIKE ?1 ESCAPE '\\')
         ORDER BY bt.created_at DESC LIMIT ?3 OFFSET ?4",
        &[a.q().into(), a.status().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    hide_cost(ctx, &mut rows);
    Ok(json!(rows))
}

pub fn batteries_get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    let IdParam { id } = p(params)?;
    let mut b = db::query_one(conn, "SELECT * FROM batteries WHERE id = ?1 AND deleted = 0", &[id.clone().into()], nano_shared::entity("batteries"))?
        .ok_or_else(|| ApiError::not_found("بتری پیدا نشد"))?;
    hide_cost(ctx, std::slice::from_mut(&mut b));
    let idv: Vec<rusqlite::types::Value> = vec![id.into()];
    let warranties = db::query_json(conn, "SELECT id, warranty_no, start_date, end_date, status, customer_id FROM warranties WHERE item_type = 'battery' AND item_id = ?1 AND deleted = 0", &idv, None)?;
    let services = db::query_json(conn, "SELECT id, order_no, received_date, status, problem FROM service_orders WHERE battery_id = ?1 AND deleted = 0 ORDER BY received_date DESC", &idv, None)?;
    Ok(json!({ "battery": b, "warranties": warranties, "services": services }))
}

const BATTERY_FIELDS: &[&str] = &[
    "brand", "model", "serial", "chemistry", "voltage", "capacity_ah", "supplier", "received_date",
    "purchase_price", "sale_price", "warranty_months", "status", "notes",
];

pub fn batteries_save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, BATTERY_FIELDS);
    normalize_fields(&mut m, &["status", "chemistry", "received_date"]);
    if let Some(Value::String(s)) = m.get_mut("serial") {
        *s = s.to_uppercase();
    }
    if !ctx.can(Permission::InventoryViewCost) {
        m.remove("purchase_price");
    }
    let id = input.get("id").and_then(Value::as_str).map(str::to_string);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let current_status = match &id {
        Some(id) => db::get_row(&tx, "batteries", id)?.ok_or_else(|| ApiError::not_found("بتری پیدا نشد"))?["status"]
            .as_str()
            .unwrap_or("in_stock")
            .to_string(),
        None => "in_stock".into(),
    };
    let new_status = m.get("status").and_then(Value::as_str).unwrap_or(&current_status).to_string();
    if new_status != current_status
        && (matches!(current_status.as_str(), "sold" | "installed") || !MANUAL_BATTERY_STATUSES.contains(&new_status.as_str()))
    {
        return Err(ApiError::business("وضعیت این بتری از طریق فروش یا بایسکل مربوطه تغییر می‌کند"));
    }
    m.insert("status".into(), json!(new_status));
    if let Some(serial) = m.get("serial").and_then(Value::as_str) {
        if serial_taken(&tx, "batteries", "serial", serial, id.as_deref().unwrap_or(""))? {
            return Err(ApiError::validation("serial", "بتری دیگری با این شماره سریال ثبت شده است"));
        }
    }
    let row = match &id {
        Some(id) => w.update("batteries", id, m)?,
        None => w.create("batteries", m)?,
    };
    w.audit(if id.is_some() { "batteries.updated" } else { "batteries.created" }, "batteries", row["id"].as_str().unwrap_or_default(), json!({ "serial": row["serial"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

// ---------------------------------------------------------------- products

pub fn stock_of(conn: &Connection, product_id: &str) -> ApiResult<i64> {
    db::scalar_i64(conn, "SELECT sum(quantity) FROM stock_movements WHERE product_id = ?1 AND deleted = 0", &[product_id.to_string().into()])
}

pub fn products_list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    let a: ListParams = p(params)?;
    let mut rows = db::query_json(
        conn,
        "SELECT * FROM (
           SELECT pr.id, pr.sku, pr.name, pr.category, pr.unit, pr.purchase_price, pr.sale_price, pr.min_stock, pr.active, pr.notes, pr.sync_state,
             coalesce((SELECT sum(quantity) FROM stock_movements m WHERE m.product_id = pr.id AND m.deleted = 0), 0) AS stock
           FROM products pr
           WHERE pr.deleted = 0 AND (pr.name LIKE ?1 ESCAPE '\\' OR coalesce(pr.sku,'') LIKE ?1 ESCAPE '\\' OR coalesce(pr.category,'') LIKE ?1 ESCAPE '\\'))
         WHERE (?2 = '' OR (?2 = 'low' AND stock <= coalesce(min_stock, 0)) OR (?2 = 'active' AND active = 1))
         ORDER BY name LIMIT ?3 OFFSET ?4",
        &[a.q().into(), a.status().into(), a.limit().into(), a.offset().into()],
        nano_shared::entity("products"),
    )?;
    hide_cost(ctx, &mut rows);
    Ok(json!(rows))
}

const PRODUCT_FIELDS: &[&str] = &["sku", "name", "category", "unit", "purchase_price", "sale_price", "min_stock", "active", "notes"];

pub fn products_save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, PRODUCT_FIELDS);
    normalize_fields(&mut m, &[]);
    if !ctx.can(Permission::InventoryViewCost) {
        m.remove("purchase_price");
    }
    let id = input.get("id").and_then(Value::as_str).map(str::to_string);
    if let Some(sku) = m.get("sku").and_then(Value::as_str) {
        if serial_taken(conn, "products", "sku", sku, id.as_deref().unwrap_or(""))? {
            return Err(ApiError::validation("sku", "جنس دیگری با این کد ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match &id {
        Some(id) => w.update("products", id, m)?,
        None => {
            m.entry("active").or_insert(json!(true));
            let row = w.create("products", m)?;
            let opening = params
                .get("opening_stock")
                .or_else(|| input.get("opening_stock"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if opening > 0 {
                let mut mv = Map::new();
                mv.insert("product_id".into(), row["id"].clone());
                mv.insert("quantity".into(), json!(opening));
                mv.insert("reason".into(), json!("opening"));
                mv.insert("unit_cost".into(), row.get("purchase_price").cloned().unwrap_or(Value::Null));
                w.create("stock_movements", mv)?;
            }
            row
        }
    };
    w.audit(if id.is_some() { "products.updated" } else { "products.created" }, "products", row["id"].as_str().unwrap_or_default(), json!({ "name": row["name"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

#[derive(Deserialize)]
struct AdjustStock {
    product_id: String,
    quantity: i64,
    reason: String,
    #[serde(default)]
    unit_cost: Option<i64>,
    #[serde(default)]
    note: Option<String>,
}

pub fn adjust_stock(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryEdit)?;
    let a: AdjustStock = p(params)?;
    if !matches!(a.reason.as_str(), "purchase" | "adjustment" | "damage" | "return") {
        return Err(ApiError::validation("reason", "دلیل تغییر موجودی معتبر نیست"));
    }
    if db::get_row(conn, "products", &a.product_id)?.is_none() {
        return Err(ApiError::not_found("جنس پیدا نشد"));
    }
    let stock = stock_of(conn, &a.product_id)?;
    if stock + a.quantity < 0 {
        return Err(ApiError::validation("quantity", format!("موجودی کافی نیست (موجودی فعلی: {stock})")));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut mv = Map::new();
    mv.insert("product_id".into(), json!(a.product_id));
    mv.insert("quantity".into(), json!(a.quantity));
    mv.insert("reason".into(), json!(a.reason));
    mv.insert("unit_cost".into(), json!(a.unit_cost));
    mv.insert("note".into(), json!(a.note.map(|s| crate::util::normalize_text(&s)).filter(|s| !s.is_empty())));
    let row = w.create("stock_movements", mv)?;
    w.audit("products.stock_adjusted", "products", &a.product_id, json!({ "quantity": a.quantity, "reason": a.reason }))?;
    tx.commit()?;
    Ok(json!({ "movement": row, "stock": stock + a.quantity }))
}

pub fn movements(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::InventoryView)?;
    #[derive(Deserialize)]
    struct P {
        product_id: String,
    }
    let a: P = p(params)?;
    let mut rows = db::query_json(
        conn,
        "SELECT m.id, m.quantity, m.reason, m.ref_type, m.ref_id, m.unit_cost, m.note, m.created_at, u.full_name AS user_name
         FROM stock_movements m LEFT JOIN users u ON u.id = m.created_by
         WHERE m.product_id = ?1 AND m.deleted = 0 ORDER BY m.created_at DESC LIMIT 500",
        &[a.product_id.into()],
        None,
    )?;
    hide_cost(ctx, &mut rows);
    Ok(json!(rows))
}

/// Items that can be put on an invoice.
pub fn search_sellable(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesCreate)?;
    let a: ListParams = p(params)?;
    let q = a.q();
    let mut out = db::query_json(
        conn,
        "SELECT 'bicycle' AS item_type, b.id AS item_id, b.brand || ' ' || b.model || coalesce(' - ' || b.color, '') AS title,
                b.frame_serial AS serial, b.sale_price AS price, 1 AS stock, b.warranty_months,
                bt.serial AS battery_serial
         FROM bicycles b LEFT JOIN batteries bt ON bt.id = b.battery_id
         WHERE b.deleted = 0 AND b.status IN ('in_stock', 'reserved')
           AND (b.brand LIKE ?1 ESCAPE '\\' OR b.model LIKE ?1 ESCAPE '\\' OR b.frame_serial LIKE ?1 ESCAPE '\\' OR coalesce(b.motor_serial,'') LIKE ?1 ESCAPE '\\')
         ORDER BY b.created_at DESC LIMIT 30",
        &[q.clone().into()],
        None,
    )?;
    out.extend(db::query_json(
        conn,
        "SELECT 'battery' AS item_type, id AS item_id, brand || coalesce(' ' || model, '') || ' ' || coalesce(printf('%g', voltage), '') || 'V ' || coalesce(printf('%g', capacity_ah), '') || 'Ah' AS title,
                serial, sale_price AS price, 1 AS stock, warranty_months
         FROM batteries WHERE deleted = 0 AND status = 'in_stock'
           AND (brand LIKE ?1 ESCAPE '\\' OR coalesce(model,'') LIKE ?1 ESCAPE '\\' OR serial LIKE ?1 ESCAPE '\\')
         ORDER BY created_at DESC LIMIT 30",
        &[q.clone().into()],
        None,
    )?);
    out.extend(db::query_json(
        conn,
        "SELECT * FROM (SELECT 'product' AS item_type, pr.id AS item_id, pr.name AS title, pr.sku AS serial, pr.sale_price AS price,
                coalesce((SELECT sum(quantity) FROM stock_movements m WHERE m.product_id = pr.id AND m.deleted = 0), 0) AS stock, 0 AS warranty_months
         FROM products pr WHERE pr.deleted = 0 AND pr.active = 1
           AND (pr.name LIKE ?1 ESCAPE '\\' OR coalesce(pr.sku,'') LIKE ?1 ESCAPE '\\'))
         WHERE stock > 0 ORDER BY title LIMIT 30",
        &[q.into()],
        None,
    )?);
    Ok(json!(out))
}
