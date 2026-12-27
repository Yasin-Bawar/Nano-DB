//! The stock ledger: what the store house holds, and every reason it changed.
//!
//! # Why there is no quantity column
//!
//! A balance is always `sum(qty_delta)` over `stock_movements`. Nothing stores
//! a quantity, so nothing can overwrite one: every change to stock is a row in
//! an append-only ledger, which is what makes the figures answerable. A
//! mistake is corrected by posting the opposite movement, never by editing
//! history — `stock_movements` is `insert_only` in the registry, so the
//! `Writer` and the server both refuse an update.
//!
//! # One document, one group
//!
//! A document (`stock_docs`) is one thing a person did: goods arrived, a shop
//! worker took parts away, something was found broken. Its lines are the
//! ledger rows it produced. The document and all of its lines are written
//! through a single `Writer`, so they share one sync group and the server
//! applies them atomically or not at all — a half-arrived dispatch is
//! impossible.
//!
//! Moving stock between two places writes **two** rows per line: negative
//! where it left, positive where it arrived. The two always add up, so the
//! total held across all locations is unchanged by a move.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

/// Which legs a kind of document writes.
///
/// `signed` kinds carry the direction in the quantity itself, because a
/// correction can go either way; every other kind takes a positive quantity
/// and derives the signs from the legs.
struct Legs {
    from: bool,
    to: bool,
    signed: bool,
}

fn legs(kind: &str) -> ApiResult<Legs> {
    Ok(match kind {
        // Stock arrives from outside.
        "receipt" | "opening" => Legs { from: false, to: true, signed: false },
        // Stock moves between two of our own places.
        "dispatch" | "return_to_warehouse" | "transfer" => Legs { from: true, to: true, signed: false },
        // Stock leaves for good.
        "purchase_return" | "damage" | "loss" => Legs { from: true, to: false, signed: false },
        // A correction at one place, in either direction.
        "adjustment" | "count" => Legs { from: false, to: true, signed: true },
        other => return Err(ApiError::validation("kind", format!("نوع سند ناشناخته: {other}"))),
    })
}

#[derive(serde::Deserialize)]
struct Line {
    part_id: String,
    /// Pieces. Positive for every kind but `adjustment` and `count`, where the
    /// sign says whether the correction adds or removes.
    qty: i64,
    #[serde(default)]
    unit_cost: Option<i64>,
}

#[derive(serde::Deserialize)]
struct PostDoc {
    /// Each entry point below sets this itself, so the caller never has to —
    /// except `stock.adjust`, where the store keeper really is choosing
    /// between a correction, damage and a loss.
    #[serde(default)]
    kind: String,
    #[serde(default)]
    doc_date: Option<String>,
    #[serde(default)]
    from_location_id: Option<String>,
    #[serde(default)]
    to_location_id: Option<String>,
    #[serde(default)]
    worker_name: Option<String>,
    #[serde(default)]
    supplier_id: Option<String>,
    #[serde(default)]
    ref_entity: Option<String>,
    #[serde(default)]
    ref_id: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    lines: Vec<Line>,
}

/// The document-number prefix each kind is filed under, so a store keeper can
/// tell what a number refers to by looking at it.
fn prefix(kind: &str) -> &'static str {
    match kind {
        "receipt" => "RCV",
        "dispatch" => "DSP",
        "return_to_warehouse" => "RET",
        "purchase_return" => "PRT-RET",
        "adjustment" => "ADJ",
        "production" => "PRD",
        "sale" => "SAL",
        "damage" => "DMG",
        "loss" => "LOS",
        "count" => "CNT",
        "transfer" => "TRF",
        _ => "STK",
    }
}

/// How many pieces of a part are at a location right now.
pub fn balance_at(conn: &Connection, part_id: &str, location_id: &str) -> ApiResult<i64> {
    db::scalar_i64(
        conn,
        "SELECT sum(qty_delta) FROM stock_movements
         WHERE part_id = ?1 AND location_id = ?2 AND deleted = 0",
        &[part_id.to_string().into(), location_id.to_string().into()],
    )
}

/// Write a document and its ledger rows in one group.
///
/// This is the only way stock ever changes. Receiving, dispatching, returning
/// and correcting all come through here, which is why none of them can forget
/// to leave a movement behind.
///
/// `extra` runs inside the same `Writer`, so rows another module needs to
/// change alongside the goods — the received quantities on a purchase, the
/// status of a count — land in the same sync group and reach the server
/// atomically with the movements they belong to.
fn post_with(
    conn: &Connection,
    ctx: &Ctx,
    a: PostDoc,
    extra: impl FnOnce(&Writer<'_, '_>, &str) -> ApiResult<()>,
) -> ApiResult<Value> {
    ctx.require(Permission::StockMove)?;
    let l = legs(&a.kind)?;
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "حداقل یک قطعه را اضافه کنید"));
    }

    // Resolve the places. With one store house there is nothing to choose, so
    // the caller may leave them out and get the obvious answer.
    let from = match (l.from, a.from_location_id.as_deref().filter(|s| !s.is_empty())) {
        (false, _) => None,
        (true, Some(id)) => Some(id.to_string()),
        (true, None) => Some(super::catalog::default_location(
            conn,
            if a.kind == "return_to_warehouse" { "shop" } else { "warehouse" },
        )?),
    };
    let to = match (l.to, a.to_location_id.as_deref().filter(|s| !s.is_empty())) {
        (false, _) => None,
        (true, Some(id)) => Some(id.to_string()),
        (true, None) => Some(super::catalog::default_location(
            conn,
            if a.kind == "dispatch" { "shop" } else { "warehouse" },
        )?),
    };

    // Collapse repeated parts before checking stock, so the same part twice on
    // one dispatch cannot take more than the shelf holds.
    let mut wanted: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for (i, line) in a.lines.iter().enumerate() {
        if line.qty == 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد نمی‌تواند صفر باشد"));
        }
        if !l.signed && line.qty < 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد باید مثبت باشد"));
        }
        let part = db::get_row(conn, "parts", &line.part_id)?
            .filter(|r| r["deleted"] != json!(true))
            .ok_or_else(|| ApiError::validation(format!("lines.{i}.part_id"), "قطعه پیدا نشد"))?;
        let _ = part;
        *wanted.entry(line.part_id.clone()).or_default() += line.qty;
    }

    // Never let a place go negative. Two computers working offline can still
    // both promise the same piece; the server refuses the second one, which is
    // why the local check is a courtesy and not the guarantee.
    if let Some(src) = &from {
        for (part_id, qty) in &wanted {
            // On a signed correction the source leg is not used.
            let taking = if l.signed { 0 } else { *qty };
            if taking <= 0 {
                continue;
            }
            let have = balance_at(conn, part_id, src)?;
            if taking > have {
                let name = db::get_row(conn, "parts", part_id)?
                    .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "قطعه".into());
                return Err(ApiError::business(format!(
                    "موجودی «{name}» کافی نیست (موجودی: {have}، درخواست: {taking})"
                )));
            }
        }
    }
    // A signed correction may not drive a place below zero either.
    if l.signed {
        if let Some(place) = &to {
            for (part_id, qty) in &wanted {
                if *qty >= 0 {
                    continue;
                }
                let have = balance_at(conn, part_id, place)?;
                if have + qty < 0 {
                    let name = db::get_row(conn, "parts", part_id)?
                        .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                        .unwrap_or_else(|| "قطعه".into());
                    return Err(ApiError::business(format!(
                        "تصحیح «{name}» موجودی را منفی می‌کند (موجودی: {have})"
                    )));
                }
            }
        }
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    let mut doc = Map::new();
    doc.insert("doc_no".into(), json!(next_doc_no(&tx, prefix(&a.kind))?));
    doc.insert("kind".into(), json!(a.kind));
    doc.insert("doc_date".into(), json!(a.doc_date.clone().unwrap_or_else(crate::util::today)));
    doc.insert("from_location_id".into(), json!(from));
    doc.insert("to_location_id".into(), json!(to));
    doc.insert("worker_name".into(), json!(a.worker_name));
    doc.insert("supplier_id".into(), json!(a.supplier_id));
    doc.insert("ref_entity".into(), json!(a.ref_entity));
    doc.insert("ref_id".into(), json!(a.ref_id));
    doc.insert("note".into(), json!(a.note));
    normalize_fields(&mut doc, &["doc_no", "kind", "doc_date"]);
    let doc = w.create("stock_docs", doc)?;
    let doc_id = doc["id"].as_str().unwrap_or_default().to_string();

    let mut seq = 0i64;
    for line in &a.lines {
        // Out of the source, into the destination. On a signed correction the
        // quantity already carries its direction.
        if let Some(src) = &from {
            movement(&w, &doc_id, &line.part_id, src, -line.qty, line.unit_cost, seq)?;
            seq += 1;
        }
        if let Some(dst) = &to {
            movement(&w, &doc_id, &line.part_id, dst, line.qty, line.unit_cost, seq)?;
            seq += 1;
        }
        // A receipt is the only place a real purchase price is learnt, so it is
        // also where the suggestion shown next time is refreshed.
        if matches!(a.kind.as_str(), "receipt" | "opening") {
            if let Some(cost) = line.unit_cost.filter(|c| *c > 0) {
                let mut patch = Map::new();
                patch.insert("last_cost".into(), json!(cost));
                w.update("parts", &line.part_id, patch)?;
            }
        }
    }

    extra(&w, &doc_id)?;
    w.audit(
        audit_action(&a.kind),
        "stock_docs",
        &doc_id,
        json!({ "doc_no": doc["doc_no"], "kind": a.kind, "lines": a.lines.len(), "worker": a.worker_name }),
    )?;
    tx.commit()?;
    Ok(Value::Object(doc))
}

fn post(conn: &Connection, ctx: &Ctx, a: PostDoc) -> ApiResult<Value> {
    Ok(json!({ "doc": post_with(conn, ctx, a, |_, _| Ok(()))? }))
}

/// Post a document of a fixed kind, writing more rows in the same group.
///
/// The closure receives the new document's id, so a purchase can record what
/// arrived and a count can point at the correction it produced — all inside
/// one sync group, so the goods and the paperwork can never disagree.
pub fn post_for(
    conn: &Connection,
    ctx: &Ctx,
    kind: &str,
    params: Value,
    extra: impl FnOnce(&Writer<'_, '_>, &str) -> ApiResult<()>,
) -> ApiResult<Value> {
    let mut a: PostDoc = p(params)?;
    a.kind = kind.to_string();
    post_with(conn, ctx, a, extra)
}

/// Post a document of a fixed kind, with the caller supplying only the lines.
pub fn post_kind(conn: &Connection, ctx: &Ctx, kind: &str, params: Value) -> ApiResult<Value> {
    Ok(json!({ "doc": post_for(conn, ctx, kind, params, |_, _| Ok(()))? }))
}

#[derive(serde::Deserialize)]
struct SignedLine {
    part_id: String,
    /// Already signed, and already addressed to a place.
    qty: i64,
    location_id: String,
    #[serde(default)]
    unit_cost: Option<i64>,
}

#[derive(serde::Deserialize)]
struct SignedDoc {
    #[serde(default)]
    doc_date: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    worker_name: Option<String>,
    #[serde(default)]
    ref_entity: Option<String>,
    #[serde(default)]
    ref_id: Option<String>,
    #[serde(default)]
    motorcycles_built: Option<i64>,
    #[serde(default)]
    motorcycle_part_id: Option<String>,
    lines: Vec<SignedLine>,
}

/// Post a document whose lines already carry their own place and direction.
///
/// The usual path derives the two legs from the document's route, which fits
/// everything that moves one set of goods from A to B. A day's assembly does
/// not: parts leave the assembly store and *different* goods — the finished
/// machines — arrive in the main store house. So those lines say where they
/// belong individually.
///
/// Availability is still checked for every line that removes stock, and the
/// whole document is still one group.
pub fn post_signed(conn: &Connection, ctx: &Ctx, kind: &str, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockMove)?;
    let a: SignedDoc = p(params)?;
    if a.lines.is_empty() {
        return Err(ApiError::validation("lines", "حداقل یک قطعه را اضافه کنید"));
    }

    // Collapse per part *and* place before checking, so the same part twice on
    // one document cannot take more than the shelf holds.
    let mut wanted: std::collections::BTreeMap<(String, String), i64> = std::collections::BTreeMap::new();
    for (i, l) in a.lines.iter().enumerate() {
        if l.qty == 0 {
            return Err(ApiError::validation(format!("lines.{i}.qty"), "تعداد نمی‌تواند صفر باشد"));
        }
        if db::get_row(conn, "parts", &l.part_id)?.filter(|r| r["deleted"] != json!(true)).is_none() {
            return Err(ApiError::validation(format!("lines.{i}.part_id"), "قطعه پیدا نشد"));
        }
        *wanted.entry((l.part_id.clone(), l.location_id.clone())).or_default() += l.qty;
    }
    for ((part_id, location_id), delta) in &wanted {
        if *delta >= 0 {
            continue;
        }
        let have = balance_at(conn, part_id, location_id)?;
        if have + delta < 0 {
            let name = db::get_row(conn, "parts", part_id)?
                .and_then(|r| r["name_fa"].as_str().map(str::to_string))
                .unwrap_or_else(|| "قطعه".into());
            return Err(ApiError::business(format!(
                "موجودی «{name}» کافی نیست (موجودی: {have}، مصرف: {})",
                -delta
            )));
        }
    }

    // The document still records a route, because a stock document that moves
    // nothing from nowhere to nowhere is not a document.
    let from = a.lines.iter().find(|l| l.qty < 0).map(|l| l.location_id.clone());
    let to = a.lines.iter().find(|l| l.qty > 0).map(|l| l.location_id.clone());

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut doc = Map::new();
    doc.insert("doc_no".into(), json!(next_doc_no(&tx, prefix(kind))?));
    doc.insert("kind".into(), json!(kind));
    doc.insert("doc_date".into(), json!(a.doc_date.clone().unwrap_or_else(crate::util::today)));
    doc.insert("from_location_id".into(), json!(from));
    doc.insert("to_location_id".into(), json!(to));
    doc.insert("worker_name".into(), json!(a.worker_name));
    doc.insert("ref_entity".into(), json!(a.ref_entity));
    doc.insert("ref_id".into(), json!(a.ref_id));
    doc.insert("note".into(), json!(a.note));
    doc.insert("motorcycles_built".into(), json!(a.motorcycles_built));
    doc.insert("motorcycle_part_id".into(), json!(a.motorcycle_part_id));
    normalize_fields(&mut doc, &["doc_no", "kind", "doc_date"]);
    let doc = w.create("stock_docs", doc)?;
    let doc_id = doc["id"].as_str().unwrap_or_default().to_string();

    for (seq, l) in a.lines.iter().enumerate() {
        movement(&w, &doc_id, &l.part_id, &l.location_id, l.qty, l.unit_cost, seq as i64)?;
    }
    w.audit(
        audit_action(kind),
        "stock_docs",
        &doc_id,
        json!({ "doc_no": doc["doc_no"], "kind": kind, "lines": a.lines.len(),
                "motorcycles_built": a.motorcycles_built }),
    )?;
    tx.commit()?;
    Ok(Value::Object(doc))
}

fn movement(
    w: &Writer<'_, '_>,
    doc_id: &str,
    part_id: &str,
    location_id: &str,
    qty_delta: i64,
    unit_cost: Option<i64>,
    seq: i64,
) -> ApiResult<()> {
    let mut m = Map::new();
    m.insert("doc_id".into(), json!(doc_id));
    m.insert("part_id".into(), json!(part_id));
    m.insert("location_id".into(), json!(location_id));
    m.insert("qty_delta".into(), json!(qty_delta));
    m.insert("unit_cost".into(), json!(unit_cost));
    m.insert("seq".into(), json!(seq));
    w.create("stock_movements", m)?;
    Ok(())
}

fn audit_action(kind: &str) -> &'static str {
    match kind {
        "receipt" | "opening" => "stock.received",
        "dispatch" => "stock.dispatched",
        "return_to_warehouse" => "stock.returned",
        "production" => "production.recorded",
        "sale" => "parts_sales.created",
        _ => "stock.adjusted",
    }
}

// ----------------------------------------------------------------- writes

/// Goods arrived at the store house.
pub fn receive(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    let mut a: PostDoc = p(params)?;
    if a.kind.is_empty() {
        a.kind = "receipt".into();
    }
    if !matches!(a.kind.as_str(), "receipt" | "opening") {
        return Err(ApiError::validation("kind", "نوع سند برای رسید معتبر نیست"));
    }
    post(conn, ctx, a)
}

/// Send goods to the shop directly, without a request.
///
/// Goods normally reach the shop through `transfers.*`: the manager asks, the
/// owner approves, the manager posts. The point of that is that the person
/// sending the goods is not the person who agreed to it — so this shortcut
/// needs the approving permission. Someone who could have approved the request
/// is not evading anything by skipping it; the store keeper is.
pub fn dispatch(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    if !ctx.can(Permission::StockApprove) {
        return Err(ApiError::new(
            "FORBIDDEN",
            "ارسال به فروشگاه باید از طریق «درخواست ارسال» و تأیید مالک انجام شود",
        ));
    }
    let mut a: PostDoc = p(params)?;
    a.kind = "dispatch".into();
    if a.worker_name.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return Err(ApiError::validation("worker_name", "نام کارگری که جنس را می‌برد الزامی است"));
    }
    post(conn, ctx, a)
}

/// The shop sent parts back: unsold, the wrong part, or damaged.
pub fn return_to_warehouse(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    let mut a: PostDoc = p(params)?;
    a.kind = "return_to_warehouse".into();
    post(conn, ctx, a)
}

/// A correction, or stock written off as damaged or lost.
pub fn adjust(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    let a: PostDoc = p(params)?;
    if !matches!(a.kind.as_str(), "adjustment" | "damage" | "loss") {
        return Err(ApiError::validation("kind", "نوع سند برای تصحیح معتبر نیست"));
    }
    // A figure changed without a reason is the thing this application exists
    // to prevent, so the reason is not optional.
    if a.note.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return Err(ApiError::validation("note", "دلیل تصحیح را بنویسید"));
    }
    post(conn, ctx, a)
}

// ------------------------------------------------------------------ reads

/// Current stock, one row per part, with the warehouse and shop figures split
/// out. The list the store keeper looks at to decide what to order.
pub fn balances(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    #[derive(serde::Deserialize, Default)]
    struct Q {
        #[serde(flatten)]
        list: ListParams,
        #[serde(default)]
        location_id: Option<String>,
        #[serde(default)]
        stock_state: Option<String>,
    }
    let q: Q = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![q.list.q().into()];
    let mut filter = String::from(
        "p.deleted = 0 AND (p.name_fa LIKE ?1 ESCAPE '\\' OR coalesce(p.name_en,'') LIKE ?1 ESCAPE '\\'
         OR coalesce(p.sku,'') LIKE ?1 ESCAPE '\\' OR coalesce(p.barcode,'') LIKE ?1 ESCAPE '\\'
         OR coalesce(p.storage_location,'') LIKE ?1 ESCAPE '\\')",
    );
    if let Some(loc) = q.location_id.as_deref().filter(|s| !s.is_empty()) {
        args.push(loc.to_string().into());
        filter.push_str(&format!(
            " AND coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                            WHERE m.part_id = p.id AND m.location_id = ?{} AND m.deleted = 0), 0) <> 0",
            args.len()
        ));
    }
    let total_on_hand = "coalesce((SELECT sum(m.qty_delta) FROM stock_movements m WHERE m.part_id = p.id AND m.deleted = 0), 0)";
    match q.stock_state.as_deref() {
        Some("out") => filter.push_str(&format!(" AND {total_on_hand} <= 0")),
        Some("low") => filter.push_str(&format!(
            " AND p.min_stock > 0 AND {total_on_hand} > 0 AND {total_on_hand} <= p.min_stock"
        )),
        Some("in") => filter.push_str(&format!(" AND {total_on_hand} > 0")),
        _ => {}
    }

    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(q.list.limit().into());
    page.push(q.list.offset().into());

    let rows = db::query_json(
        conn,
        &format!(
            "SELECT p.id, p.code, p.sku, p.name_fa, p.name_en, p.unit, p.min_stock, p.storage_location,
                    p.last_cost, p.active, c.name_fa AS category_name, b.name AS brand_name,
                    {total_on_hand} AS on_hand,
                    coalesce((SELECT sum(m.qty_delta) FROM stock_movements m JOIN locations l ON l.id = m.location_id
                              WHERE m.part_id = p.id AND l.kind = 'warehouse' AND m.deleted = 0), 0) AS in_warehouse,
                    coalesce((SELECT sum(m.qty_delta) FROM stock_movements m JOIN locations l ON l.id = m.location_id
                              WHERE m.part_id = p.id AND l.kind = 'shop' AND m.deleted = 0), 0) AS in_shop
             FROM parts p
             LEFT JOIN categories c ON c.id = p.category_id AND c.deleted = 0
             LEFT JOIN brands b ON b.id = p.brand_id AND b.deleted = 0
             WHERE {filter} ORDER BY p.name_fa LIMIT ?{limit_i} OFFSET ?{offset_i}"
        ),
        &page,
        None,
    )?;
    let total = db::scalar_i64(conn, &format!("SELECT count(*) FROM parts p WHERE {filter}"), &args)?;
    Ok(json!({ "rows": rows, "total": total }))
}

/// Every stock movement, newest first, with the document that caused it.
/// This is the permanent history: nothing is ever removed from it.
pub fn movements(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    #[derive(serde::Deserialize, Default)]
    struct Q {
        #[serde(flatten)]
        list: ListParams,
        #[serde(default)]
        part_id: Option<String>,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        location_id: Option<String>,
        #[serde(default)]
        worker_name: Option<String>,
    }
    let q: Q = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![q.list.q().into(), q.list.from().into(), q.list.to().into()];
    let mut filter = String::from(
        "m.deleted = 0 AND d.doc_date BETWEEN ?2 AND ?3
         AND (p.name_fa LIKE ?1 ESCAPE '\\' OR coalesce(p.sku,'') LIKE ?1 ESCAPE '\\'
              OR d.doc_no LIKE ?1 ESCAPE '\\' OR coalesce(d.worker_name,'') LIKE ?1 ESCAPE '\\'
              OR coalesce(d.note,'') LIKE ?1 ESCAPE '\\')",
    );
    for (value, column) in [
        (&q.part_id, "m.part_id"),
        (&q.kind, "d.kind"),
        (&q.location_id, "m.location_id"),
        (&q.worker_name, "d.worker_name"),
    ] {
        if let Some(v) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(v.to_string().into());
            filter.push_str(&format!(" AND {column} = ?{}", args.len()));
        }
    }
    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(q.list.limit().into());
    page.push(q.list.offset().into());

    let rows = db::query_json(
        conn,
        &format!(
            "SELECT m.id, m.qty_delta, m.unit_cost, m.seq, m.part_id, m.location_id, m.sync_state,
                    d.id AS doc_id, d.doc_no, d.kind, d.doc_date, d.worker_name, d.note, d.created_at,
                    p.name_fa AS part_name, p.sku, p.unit,
                    l.name AS location_name, l.kind AS location_kind
             FROM stock_movements m
             JOIN stock_docs d ON d.id = m.doc_id
             JOIN parts p ON p.id = m.part_id
             LEFT JOIN locations l ON l.id = m.location_id
             WHERE {filter}
             ORDER BY d.doc_date DESC, d.created_at DESC, m.seq LIMIT ?{limit_i} OFFSET ?{offset_i}"
        ),
        &page,
        None,
    )?;
    let total = db::scalar_i64(
        conn,
        &format!(
            "SELECT count(*) FROM stock_movements m
             JOIN stock_docs d ON d.id = m.doc_id JOIN parts p ON p.id = m.part_id WHERE {filter}"
        ),
        &args,
    )?;
    Ok(json!({ "rows": rows, "total": total }))
}

/// The documents themselves: one row per thing that happened, for the list the
/// store keeper scrolls and for reprinting a handover slip.
pub fn docs(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    #[derive(serde::Deserialize, Default)]
    struct Q {
        #[serde(flatten)]
        list: ListParams,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        worker_name: Option<String>,
    }
    let q: Q = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![q.list.q().into(), q.list.from().into(), q.list.to().into()];
    let mut filter = String::from(
        "d.deleted = 0 AND d.doc_date BETWEEN ?2 AND ?3
         AND (d.doc_no LIKE ?1 ESCAPE '\\' OR coalesce(d.worker_name,'') LIKE ?1 ESCAPE '\\'
              OR coalesce(d.note,'') LIKE ?1 ESCAPE '\\')",
    );
    for (value, column) in [(&q.kind, "d.kind"), (&q.worker_name, "d.worker_name")] {
        if let Some(v) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(v.to_string().into());
            filter.push_str(&format!(" AND {column} = ?{}", args.len()));
        }
    }
    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(q.list.limit().into());
    page.push(q.list.offset().into());

    let rows = db::query_json(
        conn,
        &format!(
            "SELECT d.id, d.doc_no, d.kind, d.doc_date, d.worker_name, d.note, d.created_at, d.sync_state,
                    f.name AS from_name, t.name AS to_name, s.name AS supplier_name,
                    (SELECT count(DISTINCT m.part_id) FROM stock_movements m WHERE m.doc_id = d.id AND m.deleted = 0) AS part_count,
                    coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
                              WHERE m.doc_id = d.id AND m.deleted = 0 AND m.qty_delta > 0), 0) AS total_qty
             FROM stock_docs d
             LEFT JOIN locations f ON f.id = d.from_location_id
             LEFT JOIN locations t ON t.id = d.to_location_id
             LEFT JOIN suppliers s ON s.id = d.supplier_id
             WHERE {filter} ORDER BY d.doc_date DESC, d.created_at DESC LIMIT ?{limit_i} OFFSET ?{offset_i}"
        ),
        &page,
        None,
    )?;
    let total = db::scalar_i64(conn, &format!("SELECT count(*) FROM stock_docs d WHERE {filter}"), &args)?;
    Ok(json!({ "rows": rows, "total": total }))
}

/// One document with its lines, for the detail view and the printed slip.
pub fn doc(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    let super::IdParam { id } = p(params)?;
    let d = db::query_one(
        conn,
        "SELECT d.*, f.name AS from_name, t.name AS to_name, s.name AS supplier_name, s.phone AS supplier_phone
         FROM stock_docs d
         LEFT JOIN locations f ON f.id = d.from_location_id
         LEFT JOIN locations t ON t.id = d.to_location_id
         LEFT JOIN suppliers s ON s.id = d.supplier_id
         WHERE d.id = ?1 AND d.deleted = 0",
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("سند انبار پیدا نشد"))?;

    // One row per part, not per ledger leg: a move writes two legs and the
    // slip shows one line.
    let lines = db::query_json(
        conn,
        "SELECT m.part_id, p.name_fa AS part_name, p.name_en, p.sku, p.unit, p.storage_location,
                max(abs(m.qty_delta)) AS qty, max(m.unit_cost) AS unit_cost, min(m.seq) AS seq
         FROM stock_movements m JOIN parts p ON p.id = m.part_id
         WHERE m.doc_id = ?1 AND m.deleted = 0
         GROUP BY m.part_id ORDER BY min(m.seq)",
        &[id.clone().into()],
        None,
    )?;

    Ok(json!({ "doc": d, "lines": lines }))
}

/// The names already typed on earlier dispatches.
///
/// The men who collect parts have no accounts in this system, so the name is
/// free text. Offering what was typed before keeps one worker from becoming
/// three spellings and the per-worker report from fragmenting.
pub fn workers(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT worker_name AS name, count(*) AS dispatch_count, max(doc_date) AS last_date
         FROM stock_docs
         WHERE deleted = 0 AND worker_name IS NOT NULL AND trim(worker_name) <> ''
         GROUP BY worker_name ORDER BY max(doc_date) DESC, count(*) DESC LIMIT 200",
        &[],
        None,
    )?))
}
