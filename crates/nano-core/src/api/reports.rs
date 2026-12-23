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

/// The windows about to close, which is what the shop needs to see in the
/// morning: whoever is on this list can still be served for free today.
fn expiring(conn: &Connection, from: &str, to: &str) -> ApiResult<Value> {
    let args: Vec<rusqlite::types::Value> = vec![from.to_string().into(), to.to_string().into()];
    let cols = "i.id, i.invoice_no, i.mc_brand, i.mc_model, i.mc_chassis_no,
                o.full_name AS owner_name, o.phone AS owner_phone";
    let warranty = db::query_json(
        conn,
        &format!(
            "SELECT {cols}, i.bat_warranty_end AS end_date, i.bat_brand, i.bat_serial
             FROM invoices i LEFT JOIN customers o ON o.id = i.current_owner_id
             WHERE i.deleted = 0 AND i.status = 'completed'
               AND i.bat_warranty_end BETWEEN ?1 AND ?2
             ORDER BY end_date LIMIT 50"
        ),
        &args,
        None,
    )?;
    let free_service = db::query_json(
        conn,
        &format!(
            "SELECT {cols}, i.free_service_end AS end_date, i.free_service_visits,
                    coalesce((SELECT count(*) FROM free_service_visits v
                              WHERE v.invoice_id = i.id AND v.is_free = 1 AND v.deleted = 0), 0) AS free_used
             FROM invoices i LEFT JOIN customers o ON o.id = i.current_owner_id
             WHERE i.deleted = 0 AND i.status = 'completed' AND i.free_service_end BETWEEN ?1 AND ?2
             ORDER BY i.free_service_end LIMIT 50"
        ),
        &args,
        None,
    )?;
    Ok(json!({ "warranty": warranty, "free_service": free_service }))
}

pub fn dashboard(api: &Api, conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    let t = today();
    let month_start = format!("{}-01", &t[..7]);
    let mut out = json!({ "today": t });
    if ctx.can(Permission::SalesView) {
        const DONE: &str = "status = 'completed' AND deleted = 0";
        out["amount_today"] = json!(i(conn, &format!("SELECT sum(amount) FROM invoices WHERE {DONE} AND sale_date = ?1"), &[t.clone().into()])?);
        out["count_today"] = json!(i(conn, &format!("SELECT count(*) FROM invoices WHERE {DONE} AND sale_date = ?1"), &[t.clone().into()])?);
        out["amount_month"] = json!(i(conn, &format!("SELECT sum(amount) FROM invoices WHERE {DONE} AND sale_date >= ?1"), &[month_start.clone().into()])?);
        out["count_month"] = json!(i(conn, &format!("SELECT count(*) FROM invoices WHERE {DONE} AND sale_date >= ?1"), &[month_start.into()])?);
        out["recent"] = json!(db::query_json(
            conn,
            "SELECT i.id, i.invoice_no, i.sale_date, i.amount, i.status, i.mc_brand, i.mc_model, i.mc_chassis_no,
                    c.full_name AS owner_name
             FROM invoices i LEFT JOIN customers c ON c.id = i.current_owner_id
             WHERE i.deleted = 0 ORDER BY i.created_at DESC LIMIT 6",
            &[],
            None,
        )?);
        out["series"] = json!(db::query_json(
            conn,
            &format!(
                "SELECT sale_date AS date, sum(amount) AS total, count(*) AS count FROM invoices
                 WHERE {DONE} AND sale_date >= ?1 GROUP BY sale_date ORDER BY sale_date"
            ),
            &[days_ago(13).into()],
            None,
        )?);
        out["expiring"] = expiring(conn, &t, &days_ahead(30))?;
    }
    if ctx.can(Permission::CustomersView) {
        out["customer_count"] = json!(i(conn, "SELECT count(*) FROM customers WHERE deleted = 0", &[])?);
    }
    if ctx.can(Permission::ServiceView) {
        out["visits_month"] = json!(i(
            conn,
            "SELECT count(*) FROM free_service_visits WHERE deleted = 0 AND visit_date >= ?1",
            &[format!("{}-01", &t[..7]).into()]
        )?);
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

/// What was sold in a period, and what it was: the only report the shop needs
/// now that there is no stock, no receivable and no separate service ledger.
pub fn invoices(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let r: Range = p(params)?;
    let (from, to) = r.bounds();
    let args: Vec<rusqlite::types::Value> = vec![from.clone().into(), to.clone().into()];

    let summary = db::query_one(
        conn,
        "SELECT count(*) AS count, coalesce(sum(amount), 0) AS amount,
                coalesce(sum(amount_usd), 0) AS amount_usd
         FROM invoices WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2",
        &args,
        None,
    )?;
    let voided = i(
        conn,
        "SELECT count(*) FROM invoices WHERE status = 'voided' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2",
        &args,
    )?;
    let transfers = i(
        conn,
        "SELECT count(*) FROM ownership_transfers WHERE deleted = 0 AND transfer_date BETWEEN ?1 AND ?2",
        &args,
    )?;
    let by_day = db::query_json(
        conn,
        "SELECT sale_date AS date, count(*) AS count, sum(amount) AS total FROM invoices
         WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2
         GROUP BY sale_date ORDER BY sale_date",
        &args,
        None,
    )?;
    let by_seller = db::query_json(
        conn,
        "SELECT coalesce(u.full_name, '-') AS seller, count(*) AS count, sum(i.amount) AS total
         FROM invoices i LEFT JOIN users u ON u.id = i.seller_id
         WHERE i.status = 'completed' AND i.deleted = 0 AND i.sale_date BETWEEN ?1 AND ?2
         GROUP BY i.seller_id ORDER BY total DESC",
        &args,
        None,
    )?;
    let by_model = db::query_json(
        conn,
        "SELECT coalesce(mc_brand,'-') || ' ' || coalesce(mc_model,'') AS model, count(*) AS count, sum(amount) AS total
         FROM invoices WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2
         GROUP BY mc_brand, mc_model ORDER BY count DESC LIMIT 15",
        &args,
        None,
    )?;
    let by_battery = db::query_json(
        conn,
        "SELECT coalesce(bat_brand,'-') AS brand, coalesce(bat_chemistry,'-') AS chemistry, count(*) AS count
         FROM invoices WHERE status = 'completed' AND deleted = 0 AND sale_date BETWEEN ?1 AND ?2
         GROUP BY bat_brand, bat_chemistry ORDER BY count DESC LIMIT 15",
        &args,
        None,
    )?;
    let visits = db::query_one(
        conn,
        "SELECT count(*) AS count, coalesce(sum(is_free), 0) AS free_count, coalesce(sum(charge), 0) AS charged
         FROM free_service_visits WHERE deleted = 0 AND visit_date BETWEEN ?1 AND ?2",
        &args,
        None,
    )?;

    Ok(json!({
        "from": from, "to": to, "summary": summary, "voided_count": voided, "transfer_count": transfers,
        "by_day": by_day, "by_seller": by_seller, "by_model": by_model, "by_battery": by_battery,
        "visits": visits,
    }))
}

#[derive(Deserialize)]
pub struct Days {
    #[serde(default)]
    days: Option<i64>,
}

/// Warranty and free-service windows closing within `days`.
pub fn windows(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ReportsView)?;
    let d: Days = p(params)?;
    let days = d.days.unwrap_or(30).clamp(1, 365);
    let t = today();
    let active = i(
        conn,
        "SELECT count(*) FROM invoices WHERE deleted = 0 AND status = 'completed'
         AND bat_warranty_end >= ?1",
        &[t.clone().into()],
    )?;
    let free_active = i(
        conn,
        "SELECT count(*) FROM invoices i WHERE i.deleted = 0 AND i.status = 'completed' AND i.free_service_end >= ?1
         AND i.free_service_visits > coalesce((SELECT count(*) FROM free_service_visits v
             WHERE v.invoice_id = i.id AND v.is_free = 1 AND v.deleted = 0), 0)",
        &[t.clone().into()],
    )?;
    Ok(json!({
        "days": days,
        "warranty_active": active,
        "free_service_active": free_active,
        "expiring": expiring(conn, &t, &days_ahead(days))?,
    }))
}
