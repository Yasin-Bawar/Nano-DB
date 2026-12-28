//! Selling a part over the counter.
//!
//! A customer walks in, the clerk scans or picks the parts, and the goods
//! leave the shop. The buyer may be a recorded customer or just a name on the
//! receipt — but anything not paid at the till is a debt, so a sale that is not
//! settled in full demands a customer to owe it.
//!
//! A part carries two prices, retail and wholesale. Which one fills the lines
//! comes from the customer's kind, and the mode is written onto the sale so a
//! figure can be explained later without guessing at what the customer's kind
//! is today.
//!
//! The stock side is an ordinary `sale` document removing goods from the shop,
//! so a sale appears in the ledger beside every other reason stock moved and
//! cannot be made without leaving a movement behind.
//!
//! The total is stored as well as derivable. A receipt reprinted a year later
//! must show what the customer actually paid, even if a price has since been
//! corrected in the catalog.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

#[derive(serde::Deserialize)]
struct Line {
    part_id: String,
    qty: i64,
    /// What this customer was charged. Falls back to the catalog price, so the
    /// clerk only types it when haggling.
    #[serde(default)]
    unit_price: Option<i64>,
}

#[derive(serde::Deserialize)]
struct Create {
    #[serde(default)]
    sale_date: Option<String>,
    /// A recorded customer, when there is one. Required once any part of the
    /// sale is left unpaid.
    #[serde(default)]
    customer_id: Option<String>,
    #[serde(default)]
    customer_name: Option<String>,
    #[serde(default)]
    customer_phone: Option<String>,
    /// `retail` or `wholesale`. Omitted, it follows the customer's kind.
    #[serde(default)]
    price_mode: Option<String>,
    /// How the money came in. `credit` means it did not.
    #[serde(default)]
    payment_method: Option<String>,
    /// Taken at the till. Omitted, the sale is treated as settled in full —
    /// unless the method is `credit`, where nothing was taken.
    #[serde(default)]
    paid: Option<i64>,
    #[serde(default)]
    discount: Option<i64>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    location_id: Option<String>,
    #[serde(default)]
    lines: Vec<Line>,
}

/// The catalog price for one part in one price mode.
///
/// A part with no wholesale price falls back to the retail one rather than
/// refusing the sale: most parts are sold at one price, and only the ones a
/// reseller buys in quantity need the second figure typed.
fn catalog_price(part: &Map<String, Value>, mode: &str) -> Option<i64> {
    let retail = part["sale_price"].as_i64().filter(|p| *p > 0);
    if mode == "wholesale" {
        return part["wholesale_price"].as_i64().filter(|p| *p > 0).or(retail);
    }
    retail
}

pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    // `parts_sales.create` alone, deliberately. A sale moves stock out of the
    // shop, but demanding `stock.move` as well would mean the counter clerk
    // needed warehouse rights to serve a customer — which defeats the point of
    // having a counter role at all. Selling is its own permission; the ledger
    // row is a consequence of it, not a second decision.
    ctx.require(Permission::PartsSalesCreate)?;
    let a: Create = p(params)?;
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "حداقل یک قطعه را اضافه کنید"));
    }

    let location = match a.location_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => super::catalog::default_location(conn, "shop")?,
    };

    // The buyer, if one is on record. The name and phone are copied from the
    // customer when the clerk did not type them, so a reprinted receipt reads
    // correctly even after the customer is renamed.
    let customer = match a.customer_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => Some(
            db::get_row(conn, "customers", id)?
                .filter(|r| r["deleted"] != json!(true))
                .ok_or_else(|| ApiError::validation("customer_id", "مشتری پیدا نشد"))?,
        ),
        None => None,
    };

    // Which of the two prices this customer is asked. An explicit choice wins,
    // so the clerk can give a walk-in the wholesale price when the owner says
    // so; otherwise it follows the customer's kind.
    let mode = match a.price_mode.as_deref().filter(|s| !s.is_empty()) {
        Some(m) => {
            if !nano_shared::models::PRICE_MODES.contains(&m) {
                return Err(ApiError::validation("price_mode", "نوع قیمت معتبر نیست"));
            }
            m.to_string()
        }
        None => customer
            .as_ref()
            .and_then(|c| c["customer_kind"].as_str())
            .filter(|k| nano_shared::models::PRICE_MODES.contains(k))
            .unwrap_or("retail")
            .to_string(),
    };

    // Resolve the price of every line and add up, before anything is written.
    let mut priced: Vec<(String, i64, i64)> = Vec::new();
    let mut gross: i64 = 0;
    for (i, l) in a.lines.iter().enumerate() {
        if l.qty <= 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد باید مثبت باشد"));
        }
        let part = db::get_row(conn, "parts", &l.part_id)?
            .filter(|r| r["deleted"] != json!(true))
            .ok_or_else(|| ApiError::validation(format!("lines.{i}.part_id"), "قطعه پیدا نشد"))?;
        // Motorcycles are invoiced in NANO Sales, with a buyer, a chassis
        // number and a guarantee. Selling one over the parts counter would
        // lose all of that.
        if part["item_kind"] == json!("motorcycle") {
            return Err(ApiError::business(
                "موترسایکل از این بخش فروخته نمی‌شود؛ برای آن فاکتور در برنامه فروش ثبت کنید",
            ));
        }
        let price = match l.unit_price.filter(|p| *p > 0) {
            Some(p) => p,
            None => catalog_price(&part, &mode).ok_or_else(|| {
                ApiError::validation(
                    format!("lines.{i}.unit_price"),
                    format!(
                        "قیمت فروش «{}» ثبت نشده است؛ قیمت را وارد کنید",
                        part["name_fa"].as_str().unwrap_or("قطعه")
                    ),
                )
            })?,
        };
        gross = gross.saturating_add(price.saturating_mul(l.qty));
        priced.push((l.part_id.clone(), l.qty, price));
    }

    let discount = a.discount.unwrap_or(0).max(0);
    if discount > gross {
        return Err(ApiError::validation("discount", "تخفیف از مبلغ فروش بیشتر است"));
    }
    let total = gross - discount;

    // What was taken at the till, and what that leaves owing.
    let method = a.payment_method.as_deref().filter(|s| !s.is_empty()).unwrap_or("cash");
    if !nano_shared::models::PAYMENT_METHODS.contains(&method) {
        return Err(ApiError::validation("payment_method", "روش پرداخت معتبر نیست"));
    }
    let paid = match a.paid {
        Some(p) => p,
        // Nothing said: cash over the counter is paid in full, and a sale
        // marked `credit` is paid not at all.
        None if method == "credit" => 0,
        None => total,
    };
    if paid < 0 {
        return Err(ApiError::validation("paid", "مبلغ دریافتی نمی‌تواند منفی باشد"));
    }
    if paid > total {
        return Err(ApiError::validation("paid", "مبلغ دریافتی از مبلغ فروش بیشتر است"));
    }
    // A debt has to belong to somebody. Without this a shop ends up with a
    // list of money owed and no way to ask for it.
    if paid < total && customer.is_none() {
        return Err(ApiError::business(
            "برای فروش نسیه، مشتری باید از لیست مشتریان انتخاب شود",
        ));
    }

    // Collapse repeats, so the same part scanned twice cannot sell more than
    // the shop holds.
    let mut wanted: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for (part, qty, _) in &priced {
        *wanted.entry(part.clone()).or_default() += qty;
    }
    for (part_id, qty) in &wanted {
        let have = super::stock::balance_at(conn, part_id, &location)?;
        if *qty > have {
            let name = db::get_row(conn, "parts", part_id)?
                .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                .unwrap_or_else(|| "قطعه".into());
            return Err(ApiError::business(format!(
                "موجودی «{name}» در فروشگاه کافی نیست (موجودی: {have}، درخواست: {qty})"
            )));
        }
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut head = Map::new();
    head.insert("doc_no".into(), json!(next_doc_no(&tx, "PS")?));
    head.insert("sale_date".into(), json!(a.sale_date.clone().unwrap_or_else(crate::util::today)));
    head.insert("customer_id".into(), json!(a.customer_id));
    head.insert(
        "customer_name".into(),
        json!(a
            .customer_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| customer.as_ref().and_then(|c| c["full_name"].as_str().map(str::to_string)))),
    );
    head.insert(
        "customer_phone".into(),
        json!(a
            .customer_phone
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| customer.as_ref().and_then(|c| c["phone"].as_str().map(str::to_string)))),
    );
    head.insert("price_mode".into(), json!(mode));
    head.insert("payment_method".into(), json!(method));
    head.insert("paid".into(), json!(paid));
    head.insert("total".into(), json!(total));
    head.insert("discount".into(), json!(discount));
    head.insert("note".into(), json!(a.note));
    head.insert("location_id".into(), json!(location));
    head.insert("sold_by".into(), json!(ctx.user_id));
    normalize_fields(
        &mut head,
        &["doc_no", "sale_date", "location_id", "sold_by", "customer_id", "price_mode", "payment_method"],
    );
    let sale = w.create("sales", head)?;
    let sale_id = sale["id"].as_str().unwrap_or_default().to_string();

    for (seq, (part, qty, price)) in priced.iter().enumerate() {
        let mut m = Map::new();
        m.insert("sale_id".into(), json!(sale_id));
        m.insert("part_id".into(), json!(part));
        m.insert("qty".into(), json!(qty));
        m.insert("unit_price".into(), json!(price));
        m.insert("seq".into(), json!(seq as i64));
        w.create("sale_items", m)?;
    }

    // The goods leave the shop as their own document, pointing back at the
    // sale. Written through the same `Writer`, so the sale, its lines and the
    // ledger rows are one group: a sale can never exist without the stock
    // having moved, or the other way round.
    let doc_no = next_doc_no(&tx, "SAL")?;
    let mut doc = Map::new();
    doc.insert("doc_no".into(), json!(doc_no));
    doc.insert("kind".into(), json!("sale"));
    doc.insert("doc_date".into(), json!(sale["sale_date"]));
    doc.insert("from_location_id".into(), json!(location));
    doc.insert("ref_entity".into(), json!("sales"));
    doc.insert("ref_id".into(), json!(sale_id));
    doc.insert("note".into(), json!(sale["customer_name"]));
    let doc = w.create("stock_docs", doc)?;
    let doc_id = doc["id"].as_str().unwrap_or_default().to_string();
    for (seq, (part, qty, price)) in priced.iter().enumerate() {
        let mut m = Map::new();
        m.insert("doc_id".into(), json!(doc_id));
        m.insert("part_id".into(), json!(part));
        m.insert("location_id".into(), json!(location));
        m.insert("qty_delta".into(), json!(-qty));
        m.insert("unit_cost".into(), json!(price));
        m.insert("seq".into(), json!(seq as i64));
        w.create("stock_movements", m)?;
    }

    w.audit(
        "parts_sales.created",
        "sales",
        &sale_id,
        json!({
            "doc_no": sale["doc_no"],
            "total": total,
            "paid": paid,
            "price_mode": mode,
            "lines": priced.len(),
        }),
    )?;
    tx.commit()?;

    // What the customer now owes, and whether that is past the credit the
    // owner allowed. Reported rather than refused: the owner may still say
    // yes, and refusing at the counter with a customer waiting is worse than
    // telling the clerk.
    let (owed, over_limit) = match customer.as_ref() {
        Some(c) => {
            let id = c["id"].as_str().unwrap_or_default();
            let owed = super::accounts::customer_balance(conn, id)?;
            let limit = c["credit_limit"].as_i64().unwrap_or(0);
            (owed, limit > 0 && owed > limit)
        }
        None => (0, false),
    };
    Ok(json!({ "sale": sale, "doc_id": doc_id, "customer_owes": owed, "over_credit_limit": over_limit }))
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsSalesView)?;
    let a: ListParams = p(params)?;
    let rows = db::query_json(
        conn,
        "SELECT s.id, s.doc_no, s.sale_date, s.customer_id, s.customer_name, s.customer_phone,
                s.total, s.discount, s.paid, s.price_mode, s.payment_method,
                s.total - coalesce(s.paid, 0) AS owed,
                s.note, s.sync_state, s.created_at, u.full_name AS sold_by_name,
                coalesce((SELECT count(*) FROM sale_items i WHERE i.sale_id = s.id AND i.deleted = 0), 0) AS line_count,
                coalesce((SELECT sum(i.qty) FROM sale_items i WHERE i.sale_id = s.id AND i.deleted = 0), 0) AS total_qty
         FROM sales s LEFT JOIN users u ON u.id = s.sold_by
         WHERE s.deleted = 0 AND s.sale_date BETWEEN ?2 AND ?3
           AND (coalesce(s.customer_name,'') LIKE ?1 ESCAPE '\\' OR s.doc_no LIKE ?1 ESCAPE '\\'
                OR coalesce(s.customer_phone,'') LIKE ?1 ESCAPE '\\')
         ORDER BY s.sale_date DESC, s.created_at DESC LIMIT ?4 OFFSET ?5",
        &[a.q().into(), a.from().into(), a.to().into(), a.limit().into(), a.offset().into()],
        None,
    )?;
    let totals = db::query_one(
        conn,
        "SELECT coalesce(sum(total), 0) AS revenue, count(*) AS sale_count,
                coalesce(sum(coalesce(paid, 0)), 0) AS collected,
                coalesce(sum(total - coalesce(paid, 0)), 0) AS outstanding
         FROM sales WHERE deleted = 0 AND sale_date BETWEEN ?1 AND ?2",
        &[a.from().into(), a.to().into()],
        None,
    )?
    .unwrap_or(json!({}));
    Ok(json!({
        "rows": rows,
        "revenue": totals["revenue"],
        "sale_count": totals["sale_count"],
        "collected": totals["collected"],
        "outstanding": totals["outstanding"],
        "from": a.from(),
        "to": a.to(),
    }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsSalesView)?;
    let IdParam { id } = p(params)?;
    let sale = db::query_one(
        conn,
        "SELECT s.*, u.full_name AS sold_by_name, l.name AS location_name
         FROM sales s LEFT JOIN users u ON u.id = s.sold_by
         LEFT JOIN locations l ON l.id = s.location_id
         WHERE s.id = ?1 AND s.deleted = 0",
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("فروش پیدا نشد"))?;
    let lines = db::query_json(
        conn,
        "SELECT i.id, i.part_id, i.qty, i.unit_price, i.seq,
                p.name_fa AS part_name, p.name_en, p.sku, p.unit
         FROM sale_items i JOIN parts p ON p.id = i.part_id
         WHERE i.sale_id = ?1 AND i.deleted = 0 ORDER BY i.seq",
        &[id.clone().into()],
        None,
    )?;
    // Money taken after the sale itself. The balance is the total less what
    // was taken at the till less these, so a part payment needs no second
    // writable figure anywhere.
    let settlements = db::query_json(
        conn,
        "SELECT id, doc_no, payment_date, amount, method, note FROM payments
         WHERE deleted = 0 AND ref_entity = 'sales' AND ref_id = ?1
         ORDER BY payment_date, created_at",
        &[id.clone().into()],
        None,
    )?;
    let settled: i64 = settlements.iter().filter_map(|r| r["amount"].as_i64()).sum();
    let owed = sale["total"].as_i64().unwrap_or(0) - sale["paid"].as_i64().unwrap_or(0) - settled;
    Ok(json!({
        "sale": sale,
        "lines": lines,
        "settlements": settlements,
        "settled_later": settled,
        "owed": owed.max(0),
    }))
}

/// What the counter sold over a period, and which parts move.
pub fn report(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockReportsView)?;
    let a: ListParams = p(params)?;
    let args: Vec<rusqlite::types::Value> = vec![a.from().into(), a.to().into()];
    let parts = db::query_json(
        conn,
        "SELECT p.id, p.name_fa, p.sku, p.unit,
                sum(i.qty) AS qty_sold,
                sum(i.qty * i.unit_price) AS revenue,
                count(DISTINCT s.id) AS sale_count
         FROM sales s JOIN sale_items i ON i.sale_id = s.id AND i.deleted = 0
         JOIN parts p ON p.id = i.part_id
         WHERE s.deleted = 0 AND s.sale_date BETWEEN ?1 AND ?2
         GROUP BY p.id ORDER BY sum(i.qty * i.unit_price) DESC LIMIT 50",
        &args,
        None,
    )?;
    let daily = db::query_json(
        conn,
        "SELECT sale_date AS day, count(*) AS sale_count, coalesce(sum(total), 0) AS revenue
         FROM sales WHERE deleted = 0 AND sale_date BETWEEN ?1 AND ?2
         GROUP BY sale_date ORDER BY sale_date",
        &args,
        None,
    )?;
    let totals = db::query_one(
        conn,
        "SELECT coalesce(sum(total), 0) AS revenue, coalesce(sum(discount), 0) AS discount, count(*) AS sale_count
         FROM sales WHERE deleted = 0 AND sale_date BETWEEN ?1 AND ?2",
        &args,
        None,
    )?
    .unwrap_or(json!({}));
    Ok(json!({ "parts": parts, "daily": daily, "totals": totals, "from": a.from(), "to": a.to() }))
}
