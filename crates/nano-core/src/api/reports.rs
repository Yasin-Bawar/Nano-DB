//! Dashboard and reports (computed from the local database, so they work
//! offline and include every change received from other computers).

use nano_shared::Permission;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{p, Api};
use crate::db;
use crate::error::ApiResult;
use crate::session::Ctx;
use crate::util::today;

fn i(conn: &Connection, sql: &str, args: &[rusqlite::types::Value]) -> ApiResult<i64> {
    db::scalar_i64(conn, sql, args)
}

fn days_ago(n: i64) -> String {
    (chrono::Local::now().date_naive() - chrono::Duration::days(n)).format("%Y-%m-%d").to_string()
}

fn days_ahead(n: i64) -> String {
    (chrono::Local::now().date_naive() + chrono::Duration::days(n)).format("%Y-%m-%d").to_string()
}

pub fn dashboard(api: &Api, conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    let t = today();
    let month_start = format!("{}-01", &t[..7]);
    let mut out = json!({ "today": t });
    if ctx.can(Permission::SalesView) {
        out["sales_today"] = json!(i(conn, "SELECT sum(total) FROM sales WHERE status = 'completed' AND deleted = 0 AND sale_date = ?1", &[t.clone().into()])?);
        out["sales_today_count"] = json!(i(conn, "SELECT count(*) FROM sales WHERE status = 'completed' AND deleted = 0 AND sale_date = ?1", &[t.clone().into()])?);
        out["sales_month"] = json!(i(conn, "SELECT sum(total) FROM sales WHERE status = 'completed' AND deleted = 0 AND sale_date >= ?1", &[month_start.clone().into()])?);
        out["sales_month_count"] = json!(i(conn, "SELECT count(*) FROM sales WHERE status = 'completed' AND deleted = 0 AND sale_date >= ?1", &[month_start.into()])?);
        out["recent_sales"] = json!(db::query_json(conn,
            "SELECT s.id, s.invoice_no, s.sale_date, s.total, s.status, c.full_name AS customer_name
             FROM sales s JOIN customers c ON c.id = s.customer_id WHERE s.deleted = 0 ORDER BY s.created_at DESC LIMIT 6", &[], None)?);
        out["sales_series"] = json!(db::query_json(conn,
            "SELECT sale_date AS date, sum(total) AS total, count(*) AS count FROM sales
             WHERE status = 'completed' AND deleted = 0 AND sale_date >= ?1 GROUP BY sale_date ORDER BY sale_date",
            &[days_ago(13).into()], None)?);
    }
    if ctx.can(Permission::PaymentsView) {
        out["payments_today"] = json!(i(conn, "SELECT sum(amount) FROM payments WHERE status = 'valid' AND deleted = 0 AND payment_date = ?1", &[t.clone().into()])?);
        let sales_total = i(conn, "SELECT sum(total) FROM sales WHERE status = 'completed' AND deleted = 0", &[])?;
        let paid_total = i(conn, "SELECT sum(amount) FROM payments WHERE status = 'valid' AND deleted = 0", &[])?;
        out["receivables"] = json!(sales_total - paid_total);
    }
    if ctx.can(Permission::InventoryView) {
        out["bicycles_in_stock"] = json!(i(conn, "SELECT count(*) FROM bicycles WHERE status IN ('in_stock','reserved') AND deleted = 0", &[])?);
        out["batteries_in_stock"] = json!(i(conn, "SELECT count(*) FROM batteries WHERE status = 'in_stock' AND deleted = 0", &[])?);
        out["low_stock_products"] = json!(i(conn,
            "SELECT count(*) FROM (SELECT pr.min_stock, coalesce((SELECT sum(quantity) FROM stock_movements m WHERE m.product_id = pr.id AND m.deleted = 0), 0) AS stock
             FROM products pr WHERE pr.deleted = 0 AND pr.active = 1) WHERE stock <= coalesce(min_stock, 0)", &[])?);
    }
    if ctx.can(Permission::ServiceView) {
        out["open_services"] = json!(i(conn, "SELECT count(*) FROM service_orders WHERE status NOT IN ('delivered','cancelled') AND deleted = 0", &[])?);
        out["ready_services"] = json!(i(conn, "SELECT count(*) FROM service_orders WHERE status = 'ready' AND deleted = 0", &[])?);
    }
    if ctx.can(Permission::WarrantiesView) {
        out["warranties_expiring"] = json!(i(conn,
            "SELECT count(*) FROM warranties WHERE status = 'active' AND deleted = 0 AND end_date BETWEEN ?1 AND ?2",
            &[t.clone().into(), days_ahead(30).into()])?);
    }
    out["sync"] = super::system::sync_status(api, conn)?;
    Ok(out)
}

#[derive(Deserialize)]
pub struct Range {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

impl Range {
    fn bounds(&self) -> (String, String) {
        (
            self.from.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| days_ago(29)),
            self.to.clone().filter(|s| !s.is_empty()).unwrap_or_else(today),
        )
    }
}

pub fn sales(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let r: Range = p(params)?;
    let (from, to) = r.bounds();
    let args: Vec<rusqlite::types::Value> = vec![from.clone().into(), to.clone().into()];
    let summary = db::query_one(conn,
        "SELECT count(*) AS count, coalesce(sum(subtotal),0) AS subtotal, coalesce(sum(discount),0) AS discount, coalesce(sum(total),0) AS total
         FROM sales WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2", &args, None)?;
    let voided = i(conn, "SELECT count(*) FROM sales WHERE status = 'voided' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2", &args)?;
    let payments = i(conn, "SELECT sum(amount) FROM payments WHERE status = 'valid' AND deleted = 0 AND payment_date BETWEEN ?1 AND ?2", &args)?;
    let by_day = db::query_json(conn,
        "SELECT sale_date AS date, count(*) AS count, sum(total) AS total FROM sales
         WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2 GROUP BY sale_date ORDER BY sale_date", &args, None)?;
    let by_seller = db::query_json(conn,
        "SELECT coalesce(u.full_name, '-') AS seller, count(*) AS count, sum(s.total) AS total FROM sales s LEFT JOIN users u ON u.id = s.seller_id
         WHERE s.status = 'completed' AND s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2 GROUP BY s.seller_id ORDER BY total DESC", &args, None)?;
    let by_type = db::query_json(conn,
        "SELECT i.item_type, sum(i.quantity) AS quantity, sum(i.line_total) AS total FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'completed' AND s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2 GROUP BY i.item_type ORDER BY total DESC", &args, None)?;
    let top_models = db::query_json(conn,
        "SELECT b.brand || ' ' || b.model AS model, count(*) AS count, sum(i.line_total) AS total
         FROM sale_items i JOIN sales s ON s.id = i.sale_id JOIN bicycles b ON b.id = i.item_id
         WHERE i.item_type = 'bicycle' AND s.status = 'completed' AND s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2
         GROUP BY b.brand, b.model ORDER BY count DESC LIMIT 10", &args, None)?;
    let mut out = json!({
        "from": from, "to": to, "summary": summary, "voided_count": voided, "payments_received": payments,
        "by_day": by_day, "by_seller": by_seller, "by_type": by_type, "top_models": top_models,
    });
    if ctx.can(Permission::InventoryViewCost) {
        let cost = i(conn,
            "SELECT sum(CASE i.item_type
                 WHEN 'bicycle' THEN coalesce((SELECT purchase_price FROM bicycles WHERE id = i.item_id), 0)
                   + coalesce((SELECT purchase_price FROM batteries WHERE bicycle_id = i.item_id AND deleted = 0), 0)
                 WHEN 'battery' THEN coalesce((SELECT purchase_price FROM batteries WHERE id = i.item_id), 0)
                 WHEN 'product' THEN i.quantity * coalesce((SELECT purchase_price FROM products WHERE id = i.item_id), 0)
                 ELSE 0 END)
             FROM sale_items i JOIN sales s ON s.id = i.sale_id
             WHERE s.status = 'completed' AND s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2", &args)?;
        let revenue = out["summary"]["total"].as_i64().unwrap_or(0);
        out["cost_of_goods"] = json!(cost);
        out["gross_profit"] = json!(revenue - cost);
    }
    Ok(out)
}

pub fn receivables(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let rows = db::query_json(conn,
        "SELECT * FROM (
           SELECT c.id, c.code, c.full_name, c.phone,
             coalesce((SELECT sum(total) FROM sales s WHERE s.customer_id = c.id AND s.status = 'completed' AND s.deleted = 0), 0) AS total_sales,
             coalesce((SELECT sum(amount) FROM payments p WHERE p.customer_id = c.id AND p.status = 'valid' AND p.deleted = 0), 0) AS total_paid,
             (SELECT max(sale_date) FROM sales s WHERE s.customer_id = c.id AND s.status = 'completed' AND s.deleted = 0) AS last_sale_date,
             (SELECT max(payment_date) FROM payments p WHERE p.customer_id = c.id AND p.status = 'valid' AND p.deleted = 0) AS last_payment_date
           FROM customers c WHERE c.deleted = 0)
         WHERE total_sales - total_paid > 0 ORDER BY total_sales - total_paid DESC", &[], None)?;
    let rows: Vec<Value> = rows.into_iter().map(|mut r| {
        r["balance"] = json!(r["total_sales"].as_i64().unwrap_or(0) - r["total_paid"].as_i64().unwrap_or(0));
        r
    }).collect();
    let total: i64 = rows.iter().filter_map(|r| r["balance"].as_i64()).sum();
    Ok(json!({ "rows": rows, "total": total }))
}

pub fn inventory(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let bicycles_by_status = db::query_json(conn, "SELECT status, count(*) AS count FROM bicycles WHERE deleted = 0 GROUP BY status", &[], None)?;
    let batteries_by_status = db::query_json(conn, "SELECT status, count(*) AS count FROM batteries WHERE deleted = 0 GROUP BY status", &[], None)?;
    let bicycles_by_model = db::query_json(conn,
        "SELECT brand || ' ' || model AS model, count(*) AS count, sum(sale_price) AS sale_value FROM bicycles
         WHERE deleted = 0 AND status IN ('in_stock','reserved') GROUP BY brand, model ORDER BY count DESC", &[], None)?;
    let products = db::query_json(conn,
        "SELECT * FROM (SELECT pr.id, pr.sku, pr.name, pr.category, pr.unit, pr.min_stock, pr.sale_price, pr.purchase_price,
            coalesce((SELECT sum(quantity) FROM stock_movements m WHERE m.product_id = pr.id AND m.deleted = 0), 0) AS stock
          FROM products pr WHERE pr.deleted = 0 AND pr.active = 1) ORDER BY (stock <= coalesce(min_stock,0)) DESC, name", &[], None)?;
    let sale_value = i(conn, "SELECT sum(sale_price) FROM bicycles WHERE deleted = 0 AND status IN ('in_stock','reserved')", &[])?
        + i(conn, "SELECT sum(sale_price) FROM batteries WHERE deleted = 0 AND status = 'in_stock'", &[])?
        + products.iter().map(|p| p["stock"].as_i64().unwrap_or(0).max(0) * p["sale_price"].as_i64().unwrap_or(0)).sum::<i64>();
    let mut out = json!({
        "bicycles_by_status": bicycles_by_status, "batteries_by_status": batteries_by_status,
        "bicycles_by_model": bicycles_by_model, "products": products, "stock_sale_value": sale_value,
    });
    if ctx.can(Permission::InventoryViewCost) {
        let cost = i(conn, "SELECT sum(purchase_price) FROM bicycles WHERE deleted = 0 AND status IN ('in_stock','reserved')", &[])?
            + i(conn, "SELECT sum(purchase_price) FROM batteries WHERE deleted = 0 AND status IN ('in_stock','installed') AND (bicycle_id IS NULL OR bicycle_id IN (SELECT id FROM bicycles WHERE status IN ('in_stock','reserved')))", &[])?
            + out["products"].as_array().unwrap().iter().map(|p| p["stock"].as_i64().unwrap_or(0).max(0) * p["purchase_price"].as_i64().unwrap_or(0)).sum::<i64>();
        out["stock_cost_value"] = json!(cost);
    } else if let Some(arr) = out["products"].as_array_mut() {
        for p in arr {
            p.as_object_mut().map(|o| o.remove("purchase_price"));
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct Days {
    #[serde(default)]
    days: Option<i64>,
}

pub fn warranties(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let d: Days = p(params)?;
    let days = d.days.unwrap_or(30).clamp(1, 365);
    let t = today();
    let active = i(conn, "SELECT count(*) FROM warranties WHERE status = 'active' AND end_date >= ?1 AND deleted = 0", &[t.clone().into()])?;
    let expired = i(conn, "SELECT count(*) FROM warranties WHERE (status = 'expired' OR (status = 'active' AND end_date < ?1)) AND deleted = 0", &[t.clone().into()])?;
    let voided = i(conn, "SELECT count(*) FROM warranties WHERE status = 'void' AND deleted = 0", &[])?;
    let claims = i(conn, "SELECT count(*) FROM service_orders WHERE is_warranty_claim = 1 AND deleted = 0", &[])?;
    let expiring = db::query_json(conn,
        "SELECT w.id, w.warranty_no, w.item_type, w.serial, w.end_date, c.full_name AS customer_name, c.phone AS customer_phone
         FROM warranties w JOIN customers c ON c.id = w.customer_id
         WHERE w.status = 'active' AND w.deleted = 0 AND w.end_date BETWEEN ?1 AND ?2 ORDER BY w.end_date",
        &[t.into(), days_ahead(days).into()], None)?;
    Ok(json!({ "active": active, "expired": expired, "voided": voided, "claims": claims, "expiring": expiring, "days": days }))
}

pub fn service(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let r: Range = p(params)?;
    let (from, to) = r.bounds();
    let args: Vec<rusqlite::types::Value> = vec![from.clone().into(), to.clone().into()];
    let by_status = db::query_json(conn,
        "SELECT status, count(*) AS count FROM service_orders WHERE deleted = 0 AND received_date BETWEEN ?1 AND ?2 GROUP BY status", &args, None)?;
    let summary = db::query_one(conn,
        "SELECT count(*) AS count, coalesce(sum(CASE WHEN status = 'delivered' THEN total END), 0) AS revenue,
                coalesce(sum(is_warranty_claim), 0) AS warranty_claims,
                avg(CASE WHEN delivered_date IS NOT NULL THEN julianday(delivered_date) - julianday(received_date) END) AS avg_days
         FROM service_orders WHERE deleted = 0 AND received_date BETWEEN ?1 AND ?2", &args, None)?;
    let by_technician = db::query_json(conn,
        "SELECT coalesce(u.full_name, '-') AS technician, count(*) AS count, coalesce(sum(o.total), 0) AS total
         FROM service_orders o LEFT JOIN users u ON u.id = o.technician_id
         WHERE o.deleted = 0 AND o.received_date BETWEEN ?1 AND ?2 GROUP BY o.technician_id ORDER BY count DESC", &args, None)?;
    Ok(json!({ "from": from, "to": to, "by_status": by_status, "summary": summary, "by_technician": by_technician }))
}
