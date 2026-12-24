//! Suppliers and purchasing.
//!
//! Purchasing exists here only as a source of stock: what was ordered from
//! whom, what has arrived, and what went back. There is no invoicing, no
//! payment ledger and no supplier account — NANO Parts Manager tracks goods,
//! not money owed.
//!
//! Receiving does not touch stock itself. It posts a `receipt` document
//! through [`super::stock`], which is the only thing in the application that
//! writes the ledger, so a delivery recorded against a purchase is
//! indistinguishable from any other receipt as far as the stock figures are
//! concerned.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

// --------------------------------------------------------------- suppliers

pub fn suppliers(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingView)?;
    let a: ListParams = p(params)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT s.id, s.name, s.phone, s.address, s.notes, s.active, s.sync_state,
                coalesce((SELECT count(*) FROM purchases pu WHERE pu.supplier_id = s.id AND pu.deleted = 0), 0) AS purchase_count,
                (SELECT max(pu.purchase_date) FROM purchases pu WHERE pu.supplier_id = s.id AND pu.deleted = 0) AS last_purchase_date,
                -- What is still owed: the value of what arrived, less what has
                -- been paid. Repeats `accounts::supplier_balance` because it
                -- has to be one expression inside a list query; the two are
                -- checked against each other in `tests/accounting.rs`.
                coalesce((SELECT sum(i.qty_received * i.unit_cost)
                          FROM purchase_items i JOIN purchases pu ON pu.id = i.purchase_id
                          WHERE i.deleted = 0 AND pu.deleted = 0 AND pu.status <> 'cancelled'
                            AND pu.supplier_id = s.id), 0)
                - coalesce((SELECT sum(CASE WHEN pm.direction = 'out' THEN pm.amount ELSE -pm.amount END)
                            FROM payments pm WHERE pm.deleted = 0
                              AND pm.party_kind = 'supplier' AND pm.party_id = s.id), 0) AS balance
         FROM suppliers s
         WHERE s.deleted = 0 AND (s.name LIKE ?1 ESCAPE '\\' OR coalesce(s.phone,'') LIKE ?1 ESCAPE '\\')
         ORDER BY s.name",
        &[a.q().into()],
        None,
    )?))
}

pub fn save_supplier(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SuppliersEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, &["name", "phone", "address", "notes", "active"]);
    normalize_fields(&mut m, &[]);
    let id = input.get("id").and_then(Value::as_str);
    if let Some(name) = m.get("name").and_then(Value::as_str) {
        let dup = db::scalar_i64(
            conn,
            "SELECT count(*) FROM suppliers WHERE lower(name) = lower(?1) AND deleted = 0 AND (?2 IS NULL OR id <> ?2)",
            &[name.trim().to_string().into(), id.map(str::to_string).into()],
        )?;
        if dup > 0 {
            return Err(ApiError::validation("name", "این تأمین‌کننده قبلاً ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match id {
        Some(id) => w.update("suppliers", id, m)?,
        None => {
            m.entry("active".to_string()).or_insert(json!(true));
            w.create("suppliers", m)?
        }
    };
    w.audit("suppliers.saved", "suppliers", row["id"].as_str().unwrap_or_default(), json!({ "name": row["name"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete_supplier(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SuppliersEdit)?;
    let IdParam { id } = p(params)?;
    let used = db::scalar_i64(
        conn,
        "SELECT (SELECT count(*) FROM purchases WHERE supplier_id = ?1 AND deleted = 0)
              + (SELECT count(*) FROM stock_docs WHERE supplier_id = ?1 AND deleted = 0)",
        &[id.clone().into()],
    )?;
    if used > 0 {
        return Err(ApiError::business("این تأمین‌کننده در خرید یا رسید ثبت است و حذف نمی‌شود؛ آن را غیرفعال کنید"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("suppliers", &id)?;
    w.audit("suppliers.saved", "suppliers", &id, json!({ "deleted": true }))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

// --------------------------------------------------------------- purchases

/// The status a purchase has, given how much of it has arrived.
///
/// Derived rather than chosen, so the list can never disagree with the items.
fn status_for(ordered: i64, received: i64, cancelled: bool) -> &'static str {
    if cancelled {
        "cancelled"
    } else if received == 0 {
        "open"
    } else if received < ordered {
        "partial"
    } else {
        "closed"
    }
}

fn totals(conn: &Connection, purchase_id: &str) -> ApiResult<(i64, i64, i64)> {
    let row = db::query_one(
        conn,
        "SELECT coalesce(sum(qty_ordered), 0) AS ordered,
                coalesce(sum(qty_received), 0) AS received,
                coalesce(sum(qty_ordered * coalesce(unit_cost, 0)), 0) AS value
         FROM purchase_items WHERE purchase_id = ?1 AND deleted = 0",
        &[purchase_id.to_string().into()],
        None,
    )?
    .unwrap_or(json!({}));
    Ok((
        row["ordered"].as_i64().unwrap_or(0),
        row["received"].as_i64().unwrap_or(0),
        row["value"].as_i64().unwrap_or(0),
    ))
}

pub fn purchases(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingView)?;
    #[derive(serde::Deserialize, Default)]
    struct Q {
        #[serde(flatten)]
        list: ListParams,
        #[serde(default)]
        supplier_id: Option<String>,
    }
    let q: Q = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![q.list.q().into(), q.list.from().into(), q.list.to().into()];
    let mut filter = String::from(
        "pu.deleted = 0 AND pu.purchase_date BETWEEN ?2 AND ?3
         AND (pu.doc_no LIKE ?1 ESCAPE '\\' OR coalesce(pu.supplier_ref,'') LIKE ?1 ESCAPE '\\'
              OR coalesce(s.name,'') LIKE ?1 ESCAPE '\\' OR coalesce(pu.notes,'') LIKE ?1 ESCAPE '\\')",
    );
    if let Some(status) = q.list.status.as_deref().filter(|s| !s.is_empty()) {
        args.push(status.to_string().into());
        filter.push_str(&format!(" AND pu.status = ?{}", args.len()));
    }
    if let Some(sup) = q.supplier_id.as_deref().filter(|s| !s.is_empty()) {
        args.push(sup.to_string().into());
        filter.push_str(&format!(" AND pu.supplier_id = ?{}", args.len()));
    }
    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(q.list.limit().into());
    page.push(q.list.offset().into());

    let rows = db::query_json(
        conn,
        &format!(
            "SELECT pu.id, pu.doc_no, pu.purchase_date, pu.status, pu.supplier_ref, pu.notes, pu.sync_state,
                    s.name AS supplier_name,
                    coalesce((SELECT sum(i.qty_ordered) FROM purchase_items i WHERE i.purchase_id = pu.id AND i.deleted = 0), 0) AS qty_ordered,
                    coalesce((SELECT sum(i.qty_received) FROM purchase_items i WHERE i.purchase_id = pu.id AND i.deleted = 0), 0) AS qty_received,
                    coalesce((SELECT sum(i.qty_ordered * coalesce(i.unit_cost, 0)) FROM purchase_items i
                              WHERE i.purchase_id = pu.id AND i.deleted = 0), 0) AS total
             FROM purchases pu LEFT JOIN suppliers s ON s.id = pu.supplier_id
             WHERE {filter} ORDER BY pu.purchase_date DESC, pu.created_at DESC LIMIT ?{limit_i} OFFSET ?{offset_i}"
        ),
        &page,
        None,
    )?;
    let total = db::scalar_i64(
        conn,
        &format!("SELECT count(*) FROM purchases pu LEFT JOIN suppliers s ON s.id = pu.supplier_id WHERE {filter}"),
        &args,
    )?;
    Ok(json!({ "rows": rows, "total": total }))
}

pub fn purchase(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingView)?;
    let IdParam { id } = p(params)?;
    let pu = db::query_one(
        conn,
        "SELECT pu.*, s.name AS supplier_name, s.phone AS supplier_phone
         FROM purchases pu LEFT JOIN suppliers s ON s.id = pu.supplier_id
         WHERE pu.id = ?1 AND pu.deleted = 0",
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("خرید پیدا نشد"))?;
    let items = db::query_json(
        conn,
        "SELECT i.id, i.part_id, i.qty_ordered, i.qty_received, i.unit_cost, i.seq,
                p.name_fa AS part_name, p.name_en, p.sku, p.unit
         FROM purchase_items i JOIN parts p ON p.id = i.part_id
         WHERE i.purchase_id = ?1 AND i.deleted = 0 ORDER BY i.seq",
        &[id.clone().into()],
        None,
    )?;
    // The receipts this purchase produced, so the deliveries can be read back.
    let receipts = db::query_json(
        conn,
        "SELECT d.id, d.doc_no, d.doc_date, d.note,
                coalesce((SELECT sum(m.qty_delta) FROM stock_movements m WHERE m.doc_id = d.id AND m.deleted = 0 AND m.qty_delta > 0), 0) AS qty
         FROM stock_docs d
         WHERE d.ref_entity = 'purchases' AND d.ref_id = ?1 AND d.deleted = 0
         ORDER BY d.doc_date, d.created_at",
        &[id.clone().into()],
        None,
    )?;
    Ok(json!({ "purchase": pu, "items": items, "receipts": receipts }))
}

#[derive(serde::Deserialize)]
struct PurchaseItemIn {
    part_id: String,
    qty_ordered: i64,
    #[serde(default)]
    unit_cost: Option<i64>,
}

#[derive(serde::Deserialize)]
struct SavePurchase {
    #[serde(default)]
    id: Option<String>,
    supplier_id: String,
    #[serde(default)]
    purchase_date: Option<String>,
    #[serde(default)]
    supplier_ref: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    items: Vec<PurchaseItemIn>,
}

/// Create or re-state a purchase order and its items.
///
/// Editing replaces the item list, which is safe because received quantities
/// live on the items and are carried over: a line that has already had a
/// delivery keeps it, and cannot be ordered below what arrived.
pub fn save_purchase(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingEdit)?;
    let a: SavePurchase = p(params)?;
    if a.items.is_empty() {
        return Err(ApiError::validation("items", "حداقل یک قطعه را اضافه کنید"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    // What has already arrived against each part on this order.
    let mut received: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut existing: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Some(id) = &a.id {
        for row in db::query_json(
            &tx,
            "SELECT id, part_id, qty_received FROM purchase_items WHERE purchase_id = ?1 AND deleted = 0",
            &[id.clone().into()],
            None,
        )? {
            let part = row["part_id"].as_str().unwrap_or_default().to_string();
            received.insert(part.clone(), row["qty_received"].as_i64().unwrap_or(0));
            existing.insert(part, row["id"].as_str().unwrap_or_default().to_string());
        }
    }

    let mut head = Map::new();
    head.insert("supplier_id".into(), json!(a.supplier_id));
    head.insert("purchase_date".into(), json!(a.purchase_date.clone().unwrap_or_else(crate::util::today)));
    head.insert("supplier_ref".into(), json!(a.supplier_ref));
    head.insert("notes".into(), json!(a.notes));
    normalize_fields(&mut head, &["purchase_date"]);

    let pu = match &a.id {
        Some(id) => w.update("purchases", id, head)?,
        None => {
            head.insert("doc_no".into(), json!(next_doc_no(&tx, "PO")?));
            head.insert("status".into(), json!("open"));
            w.create("purchases", head)?
        }
    };
    let purchase_id = pu["id"].as_str().unwrap_or_default().to_string();

    let mut seq = 0i64;
    let mut kept: Vec<String> = Vec::new();
    for item in &a.items {
        let already = received.get(&item.part_id).copied().unwrap_or(0);
        if item.qty_ordered < already {
            let name = db::get_row(&tx, "parts", &item.part_id)?
                .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                .unwrap_or_else(|| "قطعه".into());
            return Err(ApiError::business(format!(
                "از «{name}» {already} عدد رسیده است؛ تعداد سفارش کمتر از آن نمی‌شود"
            )));
        }
        let mut m = Map::new();
        m.insert("purchase_id".into(), json!(purchase_id));
        m.insert("part_id".into(), json!(item.part_id));
        m.insert("qty_ordered".into(), json!(item.qty_ordered));
        m.insert("qty_received".into(), json!(already));
        m.insert("unit_cost".into(), json!(item.unit_cost));
        m.insert("seq".into(), json!(seq));
        seq += 1;
        match existing.get(&item.part_id) {
            Some(item_id) => {
                w.update("purchase_items", item_id, m)?;
                kept.push(item_id.clone());
            }
            None => {
                let r = w.create("purchase_items", m)?;
                kept.push(r["id"].as_str().unwrap_or_default().to_string());
            }
        }
    }
    // Lines removed from the order go, unless something already arrived on
    // them — that delivery happened and the paperwork must still show it.
    for (part, item_id) in &existing {
        if kept.contains(item_id) {
            continue;
        }
        if received.get(part).copied().unwrap_or(0) > 0 {
            return Err(ApiError::business("سطری که جنس آن رسیده است حذف نمی‌شود"));
        }
        w.soft_delete("purchase_items", item_id)?;
    }

    refresh_status(&w, &purchase_id)?;
    w.audit(
        if a.id.is_some() { "purchases.updated" } else { "purchases.created" },
        "purchases",
        &purchase_id,
        json!({ "doc_no": pu["doc_no"], "items": a.items.len() }),
    )?;
    tx.commit()?;
    Ok(json!({ "id": purchase_id, "doc_no": pu["doc_no"] }))
}

/// Recompute and store the status from the items.
fn refresh_status(w: &Writer<'_, '_>, purchase_id: &str) -> ApiResult<()> {
    let (ordered, received, _) = totals(w.tx, purchase_id)?;
    let current = db::get_row(w.tx, "purchases", purchase_id)?
        .and_then(|r| r["status"].as_str().map(str::to_string))
        .unwrap_or_default();
    let next = status_for(ordered, received, current == "cancelled");
    if next != current {
        let mut m = Map::new();
        m.insert("status".into(), json!(next));
        w.update("purchases", purchase_id, m)?;
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct ReceiveLine {
    part_id: String,
    qty: i64,
}

#[derive(serde::Deserialize)]
struct ReceiveAgainst {
    purchase_id: String,
    #[serde(default)]
    doc_date: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    lines: Vec<ReceiveLine>,
}

/// Record a delivery against a purchase.
///
/// Partial deliveries are the normal case: send only the lines that arrived,
/// with the quantity that arrived. The stock itself is written by a `receipt`
/// document, so the ledger shows the goods exactly as it would for any other
/// receipt, with the purchase as the reason.
pub fn receive_purchase(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingEdit)?;
    ctx.require(Permission::StockMove)?;
    let a: ReceiveAgainst = p(params)?;
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "حداقل یک قطعه را اضافه کنید"));
    }

    // Check against what is still outstanding before writing anything.
    let items = db::query_json(
        conn,
        "SELECT id, part_id, qty_ordered, qty_received, unit_cost FROM purchase_items
         WHERE purchase_id = ?1 AND deleted = 0",
        &[a.purchase_id.clone().into()],
        None,
    )?;
    let mut outstanding: std::collections::HashMap<String, (String, i64, Option<i64>)> = std::collections::HashMap::new();
    for i in &items {
        outstanding.insert(
            i["part_id"].as_str().unwrap_or_default().to_string(),
            (
                i["id"].as_str().unwrap_or_default().to_string(),
                i["qty_ordered"].as_i64().unwrap_or(0) - i["qty_received"].as_i64().unwrap_or(0),
                i["unit_cost"].as_i64(),
            ),
        );
    }

    let mut receipt_lines = Vec::new();
    for (n, line) in a.lines.iter().enumerate() {
        if line.qty <= 0 {
            return Err(ApiError::validation(format!("lines.{n}.qty"), "تعداد باید مثبت باشد"));
        }
        let Some((_, left, cost)) = outstanding.get(&line.part_id) else {
            return Err(ApiError::validation(format!("lines.{n}.part_id"), "این قطعه در این خرید نیست"));
        };
        if line.qty > *left {
            let name = db::get_row(conn, "parts", &line.part_id)?
                .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                .unwrap_or_else(|| "قطعه".into());
            return Err(ApiError::business(format!(
                "از «{name}» فقط {left} عدد باقی مانده است؛ بیشتر از آن رسید نمی‌شود"
            )));
        }
        receipt_lines.push(json!({ "part_id": line.part_id, "qty": line.qty, "unit_cost": cost }));
    }

    // One group: the receipt document, its ledger rows, and the updated
    // received quantities all arrive at the server together.
    let doc = super::stock::post_for(
        conn,
        ctx,
        "receipt",
        json!({
            "doc_date": a.doc_date,
            "note": a.note,
            "ref_entity": "purchases",
            "ref_id": a.purchase_id,
            "supplier_id": db::get_row(conn, "purchases", &a.purchase_id)?
                .and_then(|r| r["supplier_id"].as_str().map(str::to_string)),
            "lines": receipt_lines,
        }),
        |w, _doc_id| {
            for line in &a.lines {
                let (item_id, _, _) = &outstanding[&line.part_id];
                let before = items
                    .iter()
                    .find(|i| i["id"] == json!(item_id))
                    .and_then(|i| i["qty_received"].as_i64())
                    .unwrap_or(0);
                let mut m = Map::new();
                m.insert("qty_received".into(), json!(before + line.qty));
                w.update("purchase_items", item_id, m)?;
            }
            refresh_status(w, &a.purchase_id)?;
            w.audit(
                "purchases.received",
                "purchases",
                &a.purchase_id,
                json!({ "lines": a.lines.len() }),
            )?;
            Ok(())
        },
    )?;
    Ok(json!({ "doc": doc }))
}

/// Send goods back to the supplier.
pub fn return_purchase(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PurchasingEdit)?;
    super::stock::post_kind(conn, ctx, "purchase_return", params)
}
