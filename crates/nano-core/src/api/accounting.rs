//! Real profit, and the daily and monthly figures.
//!
//! «سود واقعی» means takings less what the goods cost less what the shop cost
//! to run — not the margin on a price list. So:
//!
//! ```text
//! gross profit = sales revenue − cost of the goods sold
//! net profit   = gross profit  − expenses
//! ```
//!
//! The cost of goods sold is the weighted average of the receipts for each part
//! at the time of reporting, from `stock_reports::weighted_average_cost`. That
//! is an approximation — a true per-sale cost would need the ledger replayed
//! sale by sale — and it is **named as one**: every figure that rests on a part
//! with no priced receipt is reported in `unpriced_parts` rather than counted
//! as free stock, so the total is never quietly wrong.

use std::collections::HashMap;

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{p, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;

/// Cost of goods sold over a period, with the parts whose cost is unknown
/// listed rather than treated as zero.
fn cost_of_goods(conn: &Connection, from: &str, to: &str) -> ApiResult<(i64, Vec<Value>)> {
    let sold = db::query_json(
        conn,
        "SELECT i.part_id, p.name_fa, p.sku, sum(i.qty) AS qty
         FROM sales s JOIN sale_items i ON i.sale_id = s.id AND i.deleted = 0
         JOIN parts p ON p.id = i.part_id
         WHERE s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2
         GROUP BY i.part_id",
        &[from.to_string().into(), to.to_string().into()],
        None,
    )?;
    let mut cost: i64 = 0;
    let mut unpriced = Vec::new();
    let mut cache: HashMap<String, Option<i64>> = HashMap::new();
    for row in &sold {
        let id = row["part_id"].as_str().unwrap_or_default().to_string();
        let qty = row["qty"].as_i64().unwrap_or(0);
        let wac = match cache.get(&id) {
            Some(v) => *v,
            None => {
                let v = super::stock_reports::weighted_average_cost(conn, &id)?;
                cache.insert(id.clone(), v);
                v
            }
        };
        match wac {
            Some(unit) => cost = cost.saturating_add(unit.saturating_mul(qty)),
            None => unpriced.push(json!({
                "id": id,
                "name_fa": row["name_fa"],
                "sku": row["sku"],
                "qty": qty,
            })),
        }
    }
    Ok((cost, unpriced))
}

/// The profit and loss for a period.
pub fn profit(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AccountingView)?;
    let a: ListParams = p(params)?;
    let sales = db::query_one(
        conn,
        "SELECT coalesce(sum(total), 0) AS revenue,
                coalesce(sum(discount), 0) AS discount,
                coalesce(sum(coalesce(paid, 0)), 0) AS collected,
                count(*) AS sale_count
         FROM sales WHERE deleted = 0 AND sale_date BETWEEN ?1 AND ?2",
        &[a.from().into(), a.to().into()],
        None,
    )?
    .unwrap_or(json!({}));
    let expense_rows = db::query_json(
        conn,
        "SELECT category, sum(amount) AS amount FROM expenses
         WHERE deleted = 0 AND expense_date BETWEEN ?1 AND ?2
         GROUP BY category ORDER BY sum(amount) DESC",
        &[a.from().into(), a.to().into()],
        None,
    )?;
    let expenses: i64 = expense_rows.iter().filter_map(|r| r["amount"].as_i64()).sum();
    let (cogs, unpriced) = cost_of_goods(conn, &a.from(), &a.to())?;

    let revenue = sales["revenue"].as_i64().unwrap_or(0);
    let gross = revenue - cogs;
    Ok(json!({
        "from": a.from(),
        "to": a.to(),
        "revenue": revenue,
        "discount": sales["discount"],
        "collected": sales["collected"],
        "sale_count": sales["sale_count"],
        "cost_of_goods": cogs,
        "gross_profit": gross,
        "expenses": expenses,
        "expenses_by_category": expense_rows,
        "net_profit": gross - expenses,
        // Parts sold whose purchase price was never recorded. Their cost is
        // missing from `cost_of_goods`, so the profit above is optimistic by
        // however much they cost — which is why they are listed.
        "unpriced_parts": unpriced,
    }))
}

/// One day, in full: what was sold, taken, spent and built. The «گزارش روزانه»
/// the owner reads at closing time.
pub fn daily(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AccountingView)?;
    #[derive(serde::Deserialize)]
    struct Args {
        #[serde(default)]
        date: Option<String>,
    }
    let a: Args = p(params)?;
    let day = a.date.filter(|s| !s.is_empty()).unwrap_or_else(crate::util::today);
    let args: Vec<rusqlite::types::Value> = vec![day.clone().into()];

    let sales = db::query_one(
        conn,
        "SELECT coalesce(sum(total), 0) AS revenue, coalesce(sum(coalesce(paid, 0)), 0) AS collected,
                coalesce(sum(total - coalesce(paid, 0)), 0) AS on_credit, count(*) AS sale_count
         FROM sales WHERE deleted = 0 AND sale_date = ?1",
        &args,
        None,
    )?
    .unwrap_or(json!({}));
    let payments = db::query_one(
        conn,
        "SELECT coalesce(sum(CASE WHEN direction = 'in' THEN amount ELSE 0 END), 0) AS received,
                coalesce(sum(CASE WHEN direction = 'out' THEN amount ELSE 0 END), 0) AS paid
         FROM payments WHERE deleted = 0 AND payment_date = ?1",
        &args,
        None,
    )?
    .unwrap_or(json!({}));
    let expenses = db::query_one(
        conn,
        "SELECT coalesce(sum(amount), 0) AS total, count(*) AS entries FROM expenses
         WHERE deleted = 0 AND expense_date = ?1",
        &args,
        None,
    )?
    .unwrap_or(json!({}));
    let production = db::query_one(
        conn,
        "SELECT coalesce(motorcycles_built, 0) AS built, doc_no FROM stock_docs
         WHERE deleted = 0 AND kind = 'production' AND doc_date = ?1",
        &args,
        None,
    )?;
    let top = db::query_json(
        conn,
        "SELECT p.name_fa, p.sku, sum(i.qty) AS qty, sum(i.qty * i.unit_price) AS revenue
         FROM sales s JOIN sale_items i ON i.sale_id = s.id AND i.deleted = 0
         JOIN parts p ON p.id = i.part_id
         WHERE s.deleted = 0 AND s.sale_date = ?1
         GROUP BY p.id ORDER BY sum(i.qty * i.unit_price) DESC LIMIT 10",
        &args,
        None,
    )?;
    let (cogs, unpriced) = cost_of_goods(conn, &day, &day)?;
    let revenue = sales["revenue"].as_i64().unwrap_or(0);
    let spent = expenses["total"].as_i64().unwrap_or(0);

    // What the till should hold: cash taken on sales, plus money collected
    // from customers, less what went out to suppliers and on expenses.
    let cash_in = sales["collected"].as_i64().unwrap_or(0) + payments["received"].as_i64().unwrap_or(0);
    let cash_out = payments["paid"].as_i64().unwrap_or(0) + spent;
    Ok(json!({
        "date": day,
        "sales": sales,
        "payments": payments,
        "expenses": expenses,
        "production": production,
        "top_parts": top,
        "cost_of_goods": cogs,
        "gross_profit": revenue - cogs,
        "net_profit": revenue - cogs - spent,
        "cash_in": cash_in,
        "cash_out": cash_out,
        "cash_net": cash_in - cash_out,
        "unpriced_parts": unpriced,
    }))
}

/// Month by month: revenue, expenses and net profit, for the chart and the
/// «گزارش ماهانه».
pub fn monthly(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AccountingView)?;
    let a: ListParams = p(params)?;
    let args: Vec<rusqlite::types::Value> = vec![a.from().into(), a.to().into()];
    let revenue = db::query_json(
        conn,
        "SELECT substr(sale_date, 1, 7) AS month, sum(total) AS revenue,
                sum(coalesce(paid, 0)) AS collected, count(*) AS sale_count
         FROM sales WHERE deleted = 0 AND sale_date BETWEEN ?1 AND ?2
         GROUP BY month",
        &args,
        None,
    )?;
    let spend = db::query_json(
        conn,
        "SELECT substr(expense_date, 1, 7) AS month, sum(amount) AS expenses FROM expenses
         WHERE deleted = 0 AND expense_date BETWEEN ?1 AND ?2 GROUP BY month",
        &args,
        None,
    )?;
    let built = db::query_json(
        conn,
        "SELECT substr(doc_date, 1, 7) AS month, sum(coalesce(motorcycles_built, 0)) AS built
         FROM stock_docs WHERE deleted = 0 AND kind = 'production' AND doc_date BETWEEN ?1 AND ?2
         GROUP BY month",
        &args,
        None,
    )?;

    // Stitch the three series into one row per month. A month with expenses
    // but no sales must still appear, or a bad month looks like no month.
    let mut months: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    let key = |r: &Value| r["month"].as_str().unwrap_or_default().to_string();
    for r in &revenue {
        months.insert(
            key(r),
            json!({
                "month": r["month"],
                "revenue": r["revenue"],
                "collected": r["collected"],
                "sale_count": r["sale_count"],
                "expenses": 0,
                "built": 0,
            }),
        );
    }
    for r in &spend {
        let m = key(r);
        let entry = months.entry(m.clone()).or_insert_with(|| {
            json!({ "month": m, "revenue": 0, "collected": 0, "sale_count": 0, "expenses": 0, "built": 0 })
        });
        entry["expenses"] = r["expenses"].clone();
    }
    for r in &built {
        let m = key(r);
        let entry = months.entry(m.clone()).or_insert_with(|| {
            json!({ "month": m, "revenue": 0, "collected": 0, "sale_count": 0, "expenses": 0, "built": 0 })
        });
        entry["built"] = r["built"].clone();
    }

    let rows: Vec<Value> = months
        .into_values()
        .map(|mut r| {
            let rev = r["revenue"].as_i64().unwrap_or(0);
            let exp = r["expenses"].as_i64().unwrap_or(0);
            // No cost of goods per month here: it would mean replaying the
            // weighted average for every part in every month, and the figure
            // the owner wants from this chart is the shape of the trade. The
            // profit page gives the honest one for a chosen period.
            r["margin"] = json!(rev - exp);
            r
        })
        .collect();
    Ok(json!({ "rows": rows, "from": a.from(), "to": a.to() }))
}

pub fn dispatch(conn: &Connection, ctx: &Ctx, method: &str, params: Value) -> ApiResult<Value> {
    match method {
        "accounting.profit" => profit(conn, ctx, params),
        "accounting.daily" => daily(conn, ctx, params),
        "accounting.monthly" => monthly(conn, ctx, params),
        _ => Err(ApiError::not_found(format!("عملیات ناشناخته: {method}"))),
    }
}
