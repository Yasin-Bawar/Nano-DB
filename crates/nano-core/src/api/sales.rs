//! Sales (invoices). A sale is written as one sync group together with its
//! items, warranties, inventory changes and the initial payment, so the
//! central server either accepts all of it or none of it.

use std::collections::{HashMap, HashSet};

use nano_shared::Permission;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::inventory::stock_of;
use super::{next_doc_no, p, settings, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{add_months, normalize_text, today};
use crate::writer::Writer;

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT * FROM (
           SELECT s.id, s.invoice_no, s.sale_date, s.subtotal, s.discount, s.total, s.status, s.sync_state, s.created_at,
             c.full_name AS customer_name, c.phone AS customer_phone, u.full_name AS seller_name,
             coalesce((SELECT sum(amount) FROM payments p WHERE p.sale_id = s.id AND p.status = 'valid' AND p.deleted = 0), 0) AS paid
           FROM sales s JOIN customers c ON c.id = s.customer_id LEFT JOIN users u ON u.id = s.seller_id
           WHERE s.deleted = 0 AND s.sale_date BETWEEN ?2 AND ?3 AND (?4 = '' OR s.status = ?4 OR (?4 = 'unpaid' AND s.status = 'completed'))
             AND (s.invoice_no LIKE ?1 ESCAPE '\\' OR c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\'
                  OR EXISTS (SELECT 1 FROM sale_items i WHERE i.sale_id = s.id AND i.description LIKE ?1 ESCAPE '\\'))
         ) WHERE (?4 <> 'unpaid' OR total > paid)
         ORDER BY sale_date DESC, created_at DESC LIMIT ?5 OFFSET ?6",
        &[a.q().into(), a.from().into(), a.to().into(), a.status().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|mut r| {
            r["balance"] = json!(r["total"].as_i64().unwrap_or(0) - r["paid"].as_i64().unwrap_or(0));
            r
        })
        .collect();
    Ok(json!(rows))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesView)?;
    let IdParam { id } = p(params)?;
    let sale = db::query_one(
        conn,
        "SELECT s.*, u.full_name AS seller_name FROM sales s LEFT JOIN users u ON u.id = s.seller_id WHERE s.id = ?1 AND s.deleted = 0",
        &[id.clone().into()],
        nano_shared::entity("sales"),
    )?
    .ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    let idv: Vec<rusqlite::types::Value> = vec![id.into()];
    let items = db::query_json(
        conn,
        "SELECT i.*, coalesce(b.frame_serial, bt.serial, pr.sku) AS serial, b.motor_serial, bb.serial AS battery_serial
         FROM sale_items i
         LEFT JOIN bicycles b ON i.item_type = 'bicycle' AND b.id = i.item_id
         LEFT JOIN batteries bb ON bb.bicycle_id = b.id AND bb.deleted = 0
         LEFT JOIN batteries bt ON i.item_type = 'battery' AND bt.id = i.item_id
         LEFT JOIN products pr ON i.item_type = 'product' AND pr.id = i.item_id
         WHERE i.sale_id = ?1 AND i.deleted = 0 ORDER BY i.created_at",
        &idv,
        None,
    )?;
    let customer = db::query_one(conn, "SELECT * FROM customers WHERE id = ?1", &[sale["customer_id"].as_str().unwrap_or_default().to_string().into()], nano_shared::entity("customers"))?;
    let payments = db::query_json(
        conn,
        "SELECT p.*, u.full_name AS received_by_name FROM payments p LEFT JOIN users u ON u.id = p.received_by
         WHERE p.sale_id = ?1 AND p.deleted = 0 ORDER BY p.payment_date, p.created_at",
        &idv,
        nano_shared::entity("payments"),
    )?;
    let warranties = db::query_json(conn, "SELECT * FROM warranties WHERE sale_id = ?1 AND deleted = 0 ORDER BY item_type DESC", &idv, nano_shared::entity("warranties"))?;
    let paid: i64 = payments.iter().filter(|p| p["status"] == json!("valid")).filter_map(|p| p["amount"].as_i64()).sum();
    let total = sale["total"].as_i64().unwrap_or(0);
    Ok(json!({
        "sale": sale, "items": items, "customer": customer, "payments": payments, "warranties": warranties,
        "paid": paid, "balance": total - paid, "store": settings::get_all(conn)?,
    }))
}

#[derive(Deserialize)]
pub struct ItemInput {
    pub item_type: String,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "one")]
    pub quantity: i64,
    pub unit_price: i64,
    #[serde(default)]
    pub discount: i64,
}

/// 48.0 -> "48", 12.5 -> "12.5", null -> "".
fn num(v: &Value) -> String {
    match v.as_f64() {
        Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
        Some(f) => format!("{f}"),
        None => String::new(),
    }
}

fn one() -> i64 {
    1
}

#[derive(Deserialize)]
pub struct PaymentInput {
    pub amount: i64,
    #[serde(default = "cash")]
    pub method: String,
    #[serde(default)]
    pub reference: Option<String>,
}

fn cash() -> String {
    "cash".into()
}

#[derive(Deserialize)]
pub struct CreateSale {
    pub customer_id: String,
    #[serde(default)]
    pub sale_date: Option<String>,
    pub items: Vec<ItemInput>,
    #[serde(default)]
    pub discount: i64,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub payment: Option<PaymentInput>,
}

struct Warrantable {
    item_type: &'static str,
    item_id: String,
    serial: String,
    description: String,
    months: i64,
}

pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesCreate)?;
    let a: CreateSale = p(params)?;
    if a.items.is_empty() {
        return Err(ApiError::validation("items", "حداقل یک جنس به فاکتور اضافه کنید"));
    }
    let sale_date = a.sale_date.clone().filter(|s| !s.is_empty()).unwrap_or_else(today);
    let customer = db::get_row(conn, "customers", &a.customer_id)?;
    if customer.as_ref().is_none_or(|c| c["deleted"] == json!(true)) {
        return Err(ApiError::validation("customer_id", "مشتری پیدا نشد"));
    }
    if a.discount < 0 || a.items.iter().any(|i| i.discount < 0 || i.unit_price < 0) {
        return Err(ApiError::validation("discount", "مبلغ منفی مجاز نیست"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let sale_id = crate::util::new_id();
    let mut seen = HashSet::new();
    let mut product_qty: HashMap<String, i64> = HashMap::new();
    let mut lines = Vec::new();
    let mut warrantable = Vec::new();
    let mut needs_discount_permission = a.discount > 0;

    for (idx, it) in a.items.iter().enumerate() {
        let field = format!("items.{idx}");
        let (list_price, description) = match it.item_type.as_str() {
            "bicycle" => {
                let id = it.item_id.clone().ok_or_else(|| ApiError::validation(&field, "بایسکل انتخاب نشده"))?;
                let b = db::get_row(&tx, "bicycles", &id)?.ok_or_else(|| ApiError::validation(&field, "بایسکل پیدا نشد"))?;
                if !matches!(b["status"].as_str(), Some("in_stock" | "reserved")) || b["deleted"] == json!(true) {
                    return Err(ApiError::business(format!("بایسکل {} قابل فروش نیست (فروخته شده یا موجود نیست)", b["frame_serial"].as_str().unwrap_or(""))));
                }
                let serial = b["frame_serial"].as_str().unwrap_or_default().to_string();
                let desc = format!("بایسکل {} {} - شاسی {}", b["brand"].as_str().unwrap_or(""), b["model"].as_str().unwrap_or(""), serial);
                warrantable.push(Warrantable { item_type: "bicycle", item_id: id.clone(), serial, description: desc.clone(), months: b["warranty_months"].as_i64().unwrap_or(0) });
                if let Some(bid) = b["battery_id"].as_str() {
                    if let Some(bt) = db::get_row(&tx, "batteries", bid)? {
                        let s = bt["serial"].as_str().unwrap_or_default().to_string();
                        warrantable.push(Warrantable {
                            item_type: "battery",
                            item_id: bid.to_string(),
                            description: format!("بتری {} نصب شده روی بایسکل - سریال {}", bt["brand"].as_str().unwrap_or(""), s),
                            serial: s,
                            months: bt["warranty_months"].as_i64().unwrap_or(0),
                        });
                    }
                }
                (b["sale_price"].as_i64().unwrap_or(0), desc)
            }
            "battery" => {
                let id = it.item_id.clone().ok_or_else(|| ApiError::validation(&field, "بتری انتخاب نشده"))?;
                let b = db::get_row(&tx, "batteries", &id)?.ok_or_else(|| ApiError::validation(&field, "بتری پیدا نشد"))?;
                if b["status"] != json!("in_stock") || b["deleted"] == json!(true) {
                    return Err(ApiError::business(format!("بتری {} قابل فروش نیست", b["serial"].as_str().unwrap_or(""))));
                }
                let serial = b["serial"].as_str().unwrap_or_default().to_string();
                let desc = format!("بتری {} {}V {}Ah - سریال {}", b["brand"].as_str().unwrap_or(""), num(&b["voltage"]), num(&b["capacity_ah"]), serial)
                    .replace("null", "-");
                warrantable.push(Warrantable { item_type: "battery", item_id: id, serial, description: desc.clone(), months: b["warranty_months"].as_i64().unwrap_or(0) });
                (b["sale_price"].as_i64().unwrap_or(0), desc)
            }
            "product" => {
                let id = it.item_id.clone().ok_or_else(|| ApiError::validation(&field, "جنس انتخاب نشده"))?;
                let pr = db::get_row(&tx, "products", &id)?.ok_or_else(|| ApiError::validation(&field, "جنس پیدا نشد"))?;
                if pr["active"] != json!(true) || pr["deleted"] == json!(true) {
                    return Err(ApiError::business(format!("جنس {} غیرفعال است", pr["name"].as_str().unwrap_or(""))));
                }
                *product_qty.entry(id.clone()).or_default() += it.quantity;
                let stock = stock_of(&tx, &id)?;
                if product_qty[&id] > stock {
                    return Err(ApiError::business(format!("موجودی {} کافی نیست (موجودی: {stock})", pr["name"].as_str().unwrap_or(""))));
                }
                (pr["sale_price"].as_i64().unwrap_or(0), pr["name"].as_str().unwrap_or_default().to_string())
            }
            "service" => {
                let d = it.description.as_deref().map(normalize_text).filter(|s| !s.is_empty())
                    .ok_or_else(|| ApiError::validation(&field, "شرح خدمت الزامی است"))?;
                (it.unit_price, d)
            }
            _ => return Err(ApiError::validation(&field, "نوع جنس معتبر نیست")),
        };
        if let Some(id) = &it.item_id {
            if it.item_type != "product" && !seen.insert(id.clone()) {
                return Err(ApiError::validation(&field, "یک جنس سریال‌دار دوبار در فاکتور آمده است"));
            }
        }
        if it.unit_price < list_price || it.discount > 0 {
            needs_discount_permission = true;
        }
        if it.quantity <= 0 {
            return Err(ApiError::validation(&field, "تعداد باید بزرگتر از صفر باشد"));
        }
        let line_total = it.quantity * it.unit_price - it.discount;
        if line_total < 0 {
            return Err(ApiError::validation(&field, "تخفیف از قیمت جنس بیشتر است"));
        }
        let mut li = Map::new();
        li.insert("sale_id".into(), json!(sale_id));
        li.insert("item_type".into(), json!(it.item_type));
        li.insert("item_id".into(), json!(if it.item_type == "service" { None } else { it.item_id.clone() }));
        li.insert("description".into(), json!(description));
        li.insert("quantity".into(), json!(it.quantity));
        li.insert("unit_price".into(), json!(it.unit_price));
        li.insert("discount".into(), json!(it.discount));
        li.insert("line_total".into(), json!(line_total));
        lines.push(li);
    }
    if needs_discount_permission {
        ctx.require(Permission::SalesDiscount).map_err(|_| ApiError::business("شما صلاحیت تخفیف یا تغییر قیمت را ندارید"))?;
    }
    let subtotal: i64 = lines.iter().map(|l| l["line_total"].as_i64().unwrap_or(0)).sum();
    if a.discount > subtotal {
        return Err(ApiError::validation("discount", "تخفیف نمی‌تواند از جمع فاکتور بیشتر باشد"));
    }
    let total = subtotal - a.discount;
    let invoice_no = next_doc_no(&tx, "INV")?;

    let mut s = Map::new();
    s.insert("id".into(), json!(sale_id));
    s.insert("invoice_no".into(), json!(invoice_no));
    s.insert("customer_id".into(), json!(a.customer_id));
    s.insert("sale_date".into(), json!(sale_date));
    s.insert("subtotal".into(), json!(subtotal));
    s.insert("discount".into(), json!(a.discount));
    s.insert("total".into(), json!(total));
    s.insert("status".into(), json!("completed"));
    s.insert("seller_id".into(), json!(ctx.user_id));
    s.insert("notes".into(), json!(a.notes.as_deref().map(crate::util::normalize_chars).filter(|s| !s.is_empty())));
    w.create("sales", s)?;
    for li in lines {
        let item_type = li["item_type"].as_str().unwrap_or_default().to_string();
        let item_id = li["item_id"].as_str().map(str::to_string);
        let qty = li["quantity"].as_i64().unwrap_or(0);
        w.create("sale_items", li)?;
        match (item_type.as_str(), item_id) {
            ("bicycle", Some(id)) => {
                let mut patch = Map::new();
                patch.insert("status".into(), json!("sold"));
                let bike = w.update("bicycles", &id, patch)?;
                if let Some(bid) = bike["battery_id"].as_str() {
                    let mut patch = Map::new();
                    patch.insert("status".into(), json!("sold"));
                    w.update("batteries", bid, patch)?;
                }
            }
            ("battery", Some(id)) => {
                let mut patch = Map::new();
                patch.insert("status".into(), json!("sold"));
                w.update("batteries", &id, patch)?;
            }
            ("product", Some(id)) => {
                let mut mv = Map::new();
                mv.insert("product_id".into(), json!(id));
                mv.insert("quantity".into(), json!(-qty));
                mv.insert("reason".into(), json!("sale"));
                mv.insert("ref_type".into(), json!("sale"));
                mv.insert("ref_id".into(), json!(sale_id));
                w.create("stock_movements", mv)?;
            }
            _ => {}
        }
    }
    for wa in warrantable.into_iter().filter(|w| w.months > 0) {
        let terms_key = if wa.item_type == "bicycle" { "warranty_terms_bicycle" } else { "warranty_terms_battery" };
        let mut m = Map::new();
        m.insert("warranty_no".into(), json!(next_doc_no(&tx, "WAR")?));
        m.insert("sale_id".into(), json!(sale_id));
        m.insert("customer_id".into(), json!(a.customer_id));
        m.insert("item_type".into(), json!(wa.item_type));
        m.insert("item_id".into(), json!(wa.item_id));
        m.insert("serial".into(), json!(wa.serial));
        m.insert("description".into(), json!(wa.description));
        m.insert("start_date".into(), json!(sale_date));
        m.insert("end_date".into(), json!(add_months(&sale_date, wa.months).unwrap_or(sale_date.clone())));
        m.insert("terms".into(), json!(settings::get_setting(&tx, terms_key)?));
        m.insert("status".into(), json!("active"));
        w.create("warranties", m)?;
    }
    if let Some(pay) = a.payment.filter(|p| p.amount > 0) {
        ctx.require(Permission::PaymentsCreate)?;
        if pay.amount > total {
            return Err(ApiError::validation("payment.amount", "مبلغ پرداخت از مجموع فاکتور بیشتر است"));
        }
        super::payments::write_payment(&tx, &w, &a.customer_id, Some(&sale_id), pay.amount, &pay.method, &sale_date, pay.reference.as_deref(), None)?;
    }
    w.audit("sales.created", "sales", &sale_id, json!({ "invoice_no": invoice_no, "total": total }))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": sale_id }))
}

#[derive(Deserialize)]
struct VoidSale {
    id: String,
    reason: String,
}

pub fn void(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesVoid)?;
    let a: VoidSale = p(params)?;
    let reason = normalize_text(&a.reason);
    if reason.is_empty() {
        return Err(ApiError::validation("reason", "دلیل ابطال الزامی است"));
    }
    let sale = db::get_row(conn, "sales", &a.id)?.ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    if sale["status"] != json!("completed") {
        return Err(ApiError::business("این فاکتور قبلاً باطل شده است"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut patch = Map::new();
    patch.insert("status".into(), json!("voided"));
    patch.insert("void_reason".into(), json!(reason));
    w.update("sales", &a.id, patch)?;
    let items = db::query_json(&tx, "SELECT item_type, item_id, quantity FROM sale_items WHERE sale_id = ?1 AND deleted = 0", &[a.id.clone().into()], None)?;
    for it in items {
        let Some(item_id) = it["item_id"].as_str() else { continue };
        match it["item_type"].as_str() {
            Some("bicycle") => {
                let mut patch = Map::new();
                patch.insert("status".into(), json!("in_stock"));
                let bike = w.update("bicycles", item_id, patch)?;
                if let Some(bid) = bike["battery_id"].as_str() {
                    let mut patch = Map::new();
                    patch.insert("status".into(), json!("installed"));
                    w.update("batteries", bid, patch)?;
                }
            }
            Some("battery") => {
                let mut patch = Map::new();
                patch.insert("status".into(), json!("in_stock"));
                w.update("batteries", item_id, patch)?;
            }
            Some("product") => {
                let mut mv = Map::new();
                mv.insert("product_id".into(), json!(item_id));
                mv.insert("quantity".into(), json!(it["quantity"].as_i64().unwrap_or(0)));
                mv.insert("reason".into(), json!("sale_void"));
                mv.insert("ref_type".into(), json!("sale"));
                mv.insert("ref_id".into(), json!(a.id));
                w.create("stock_movements", mv)?;
            }
            _ => {}
        }
    }
    for wid in db::query_json(&tx, "SELECT id FROM warranties WHERE sale_id = ?1 AND status = 'active' AND deleted = 0", &[a.id.clone().into()], None)? {
        let mut patch = Map::new();
        patch.insert("status".into(), json!("void"));
        w.update("warranties", wid["id"].as_str().unwrap_or_default(), patch)?;
    }
    w.audit("sales.voided", "sales", &a.id, json!({ "invoice_no": sale["invoice_no"], "reason": reason }))?;
    tx.commit()?;
    let paid = db::scalar_i64(conn, "SELECT sum(amount) FROM payments WHERE sale_id = ?1 AND status = 'valid' AND deleted = 0", &[a.id.clone().into()])?;
    let mut out = get(conn, ctx, json!({ "id": a.id }))?;
    out["payments_remaining"] = json!(paid);
    Ok(out)
}
