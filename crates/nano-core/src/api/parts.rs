//! The parts catalog.
//!
//! One row of `parts` is one spare part the shop stocks. It deliberately
//! carries no quantity: the balance is the sum of the movements in the stock
//! ledger, so there is no number here a screen could overwrite.
//!
//! A part number (`sku`) and a barcode identify a part to the outside world —
//! a supplier's invoice, a scanner at the counter — so each may exist only
//! once. The check is made here, with a message pointing at the offending
//! field, and again by a unique index in SQLite and PostgreSQL, so a duplicate
//! created on a disconnected computer is refused when it reaches the server
//! instead of quietly becoming a second part.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

pub(crate) const FIELDS: &[&str] = &[
    "item_kind",
    "purpose",
    "sku",
    "name_fa",
    "name_en",
    "barcode",
    "category_id",
    "brand_id",
    "compatible_models",
    "description",
    "unit",
    "pack_qty",
    "min_stock",
    "storage_location",
    "last_cost",
    "sale_price",
    "wholesale_price",
    "active",
    "notes",
];

/// Part numbers and barcodes are compared and stored upper-cased: a scanner
/// and a hand-written note must find the same part.
const UPPER_FIELDS: &[&str] = &["sku", "barcode"];

/// Everything a list row shows, including the figures the store keeper judges
/// a part by. The balance is summed from the ledger on every read rather than
/// stored, which is what makes it impossible to have a quantity nobody can
/// explain.
const LIST_COLUMNS: &str = "
    p.id, p.code, p.item_kind, p.purpose, p.sku, p.name_fa, p.name_en, p.barcode,
    p.category_id, p.brand_id,
    p.compatible_models, p.unit, p.pack_qty, p.min_stock, p.storage_location, p.last_cost,
    p.sale_price, p.wholesale_price, p.active, p.sync_state, p.created_at,
    c.name_fa AS category_name, b.name AS brand_name,
    coalesce((SELECT sum(m.qty_delta) FROM stock_movements m
              WHERE m.part_id = p.id AND m.deleted = 0), 0) AS on_hand";

const JOINS: &str = "
    FROM parts p
    LEFT JOIN categories c ON c.id = p.category_id AND c.deleted = 0
    LEFT JOIN brands b ON b.id = p.brand_id AND b.deleted = 0";

/// Free-text search over everything written on or about a part: its Dari and
/// English names, its own number and barcode, the extra barcodes on its packs,
/// the shelf it sits on, and the models it fits.
const SEARCH: &str = "p.deleted = 0 AND (
       p.name_fa LIKE ?1 ESCAPE '\\'
    OR coalesce(p.name_en,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(p.sku,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(p.code,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(p.barcode,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(p.compatible_models,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(p.storage_location,'') LIKE ?1 ESCAPE '\\'
    OR EXISTS (SELECT 1 FROM part_barcodes pb
               WHERE pb.part_id = p.id AND pb.deleted = 0 AND pb.barcode LIKE ?1 ESCAPE '\\'))";

#[derive(serde::Deserialize, Default)]
struct Filters {
    #[serde(flatten)]
    list: ListParams,
    #[serde(default)]
    category_id: Option<String>,
    #[serde(default)]
    brand_id: Option<String>,
    /// `low` — at or below the minimum, `out` — nothing left, `in` — some in
    /// stock. The alerts the dashboard and the list share.
    #[serde(default)]
    stock_state: Option<String>,
    /// Hidden by default: a retired part should not clutter the list.
    #[serde(default)]
    include_inactive: bool,
    /// `assembly`, `shop` or `both`. The two parts screens pass the first two,
    /// and a part marked `both` appears on either — it is one part serving two
    /// purposes, not two rows.
    #[serde(default)]
    purpose: Option<String>,
    /// `part` or `motorcycle`. The parts screens pass `part`, so a finished
    /// motorcycle never appears among the components it is made of; the
    /// motorcycle list passes `motorcycle`.
    #[serde(default)]
    item_kind: Option<String>,
    /// A motorcycle or scooter model. Returns every part recorded as fitting
    /// it — the «جستجوی قطعات سازگار» the brief asks for.
    ///
    /// `compatible_models` is free text because the shop thinks in model names,
    /// not in a model table, so this is a contains-match rather than a join.
    /// Imprecise by nature: a part written as fitting «City 2000» is not found
    /// by «City2000». `parts.models` exists to stop that happening, by offering
    /// the spellings already used.
    #[serde(default)]
    model: Option<String>,
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    let f: Filters = p(params)?;
    let mut args: Vec<rusqlite::types::Value> = vec![f.list.q().into()];
    let mut where_sql = String::from(SEARCH);

    if !f.include_inactive {
        where_sql.push_str(" AND p.active = 1");
    }
    for (value, column) in [
        (&f.category_id, "p.category_id"),
        (&f.brand_id, "p.brand_id"),
        (&f.item_kind, "p.item_kind"),
    ] {
        if let Some(v) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(v.to_string().into());
            where_sql.push_str(&format!(" AND {column} = ?{}", args.len()));
        }
    }
    // `both` belongs to either screen, so asking for one purpose includes it.
    if let Some(v) = f.purpose.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "both") {
        args.push(v.to_string().into());
        where_sql.push_str(&format!(" AND (p.purpose = ?{} OR p.purpose = 'both')", args.len()));
    }
    if let Some(v) = f.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        args.push(crate::util::like_pattern(v).into());
        where_sql.push_str(&format!(" AND coalesce(p.compatible_models,'') LIKE ?{} ESCAPE '\\'", args.len()));
    }
    // The stock state is a property of the ledger, not of the part, so it is
    // compared against the same sum the list reports.
    let on_hand = "coalesce((SELECT sum(m.qty_delta) FROM stock_movements m WHERE m.part_id = p.id AND m.deleted = 0), 0)";
    // `low` and `out` are disjoint, and mean exactly what the badge on the row
    // means, so the dashboard can add the two counts without counting a part
    // that has run out twice.
    match f.stock_state.as_deref() {
        Some("out") => where_sql.push_str(&format!(" AND {on_hand} <= 0")),
        Some("low") => where_sql.push_str(&format!(" AND p.min_stock > 0 AND {on_hand} > 0 AND {on_hand} <= p.min_stock")),
        Some("in") => where_sql.push_str(&format!(" AND {on_hand} > 0")),
        _ => {}
    }

    let limit_i = args.len() + 1;
    let offset_i = args.len() + 2;
    let mut page = args.clone();
    page.push(f.list.limit().into());
    page.push(f.list.offset().into());

    let rows = db::query_json(
        conn,
        &format!("SELECT {LIST_COLUMNS} {JOINS} WHERE {where_sql} ORDER BY p.name_fa LIMIT ?{limit_i} OFFSET ?{offset_i}"),
        &page,
        None,
    )?;
    let total = db::scalar_i64(conn, &format!("SELECT count(*) {JOINS} WHERE {where_sql}"), &args)?;
    Ok(json!({ "rows": rows, "total": total }))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    let IdParam { id } = p(params)?;
    let part = db::query_one(
        conn,
        &format!("SELECT {LIST_COLUMNS}, p.description, p.notes {JOINS} WHERE p.id = ?1 AND p.deleted = 0"),
        &[id.clone().into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("قطعه پیدا نشد"))?;

    let barcodes = db::query_json(
        conn,
        "SELECT id, barcode, label FROM part_barcodes WHERE part_id = ?1 AND deleted = 0 ORDER BY created_at",
        &[id.clone().into()],
        None,
    )?;
    // Where the pieces are right now, warehouse and shop side by side.
    let by_location = db::query_json(
        conn,
        "SELECT l.id AS location_id, l.name AS location_name, l.kind,
                coalesce(sum(m.qty_delta), 0) AS on_hand
         FROM locations l
         LEFT JOIN stock_movements m ON m.location_id = l.id AND m.part_id = ?1 AND m.deleted = 0
         WHERE l.deleted = 0
         GROUP BY l.id ORDER BY l.kind DESC, l.code",
        &[id.clone().into()],
        None,
    )?;

    Ok(json!({
        "part": part,
        "barcodes": barcodes,
        "by_location": by_location,
        "attachments": super::attachments::list_for(conn, "parts", &id)?,
    }))
}

/// One part by the exact number on it: what a USB barcode scanner produces
/// when the store keeper points it at a box.
///
/// The motorcycle models already named on at least one part, with how many
/// parts name each.
///
/// `compatible_models` is free text, so the spellings fragment the moment two
/// people type the same model differently. Offering the ones already used is
/// the cheap fix: the search box and the part form both pick from this list, so
/// the second person writes it the way the first did.
pub fn models(conn: &Connection, ctx: &Ctx, _params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    let rows = db::query_json(
        conn,
        "SELECT compatible_models FROM parts
         WHERE deleted = 0 AND coalesce(compatible_models,'') <> ''",
        &[],
        None,
    )?;
    // Split in Rust rather than SQL: one part fits several models, written as
    // a list, and SQLite has no sane way to split a string into rows.
    let mut counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for r in &rows {
        for raw in r["compatible_models"]
            .as_str()
            .unwrap_or_default()
            .split(['،', ',', '\n', ';'])
        {
            let name = raw.trim();
            if !name.is_empty() {
                *counts.entry(name.to_string()).or_default() += 1;
            }
        }
    }
    let mut out: Vec<Value> = counts.into_iter().map(|(name, parts)| json!({ "name": name, "parts": parts })).collect();
    out.sort_by(|a, b| b["parts"].as_i64().cmp(&a["parts"].as_i64()).then_with(|| a["name"].as_str().cmp(&b["name"].as_str())));
    Ok(json!(out))
}

/// Matches the part's own barcode, any of its extra barcodes, its part number
/// or its internal code — the store keeper should not have to know which kind
/// of number he is holding.
pub fn lookup(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    #[derive(serde::Deserialize)]
    struct Q {
        q: String,
    }
    let Q { q } = p(params)?;
    let needle = crate::util::normalize_text(&q).to_uppercase();
    if needle.is_empty() {
        return Err(ApiError::validation("q", "شماره یا بارکد را وارد کنید"));
    }
    let found = db::query_one(
        conn,
        &format!(
            "SELECT {LIST_COLUMNS} {JOINS}
             WHERE p.deleted = 0 AND (
                   upper(coalesce(p.barcode,'')) = ?1
                OR upper(coalesce(p.sku,'')) = ?1
                OR upper(coalesce(p.code,'')) = ?1
                OR EXISTS (SELECT 1 FROM part_barcodes pb
                           WHERE pb.part_id = p.id AND pb.deleted = 0 AND upper(pb.barcode) = ?1))
             ORDER BY p.active DESC LIMIT 1"
        ),
        &[needle.clone().into()],
        None,
    )?;
    Ok(json!({ "part": found, "q": needle }))
}

/// Is this number already on another part?
///
/// Checked across `parts.sku`, `parts.barcode` and `part_barcodes.barcode`
/// together, because all three are scanned the same way: a pack barcode must
/// not collide with a piece barcode either.
fn number_taken(conn: &Connection, column: &str, value: &str, except_part: Option<&str>) -> ApiResult<bool> {
    let v: rusqlite::types::Value = value.trim().to_uppercase().into();
    let except: rusqlite::types::Value = except_part.map(str::to_string).into();
    let n = db::scalar_i64(
        conn,
        &format!(
            "SELECT count(*) FROM parts
             WHERE upper(coalesce({column},'')) = ?1 AND {column} IS NOT NULL AND deleted = 0
               AND (?2 IS NULL OR id <> ?2)"
        ),
        &[v.clone(), except.clone()],
    )?;
    if n > 0 {
        return Ok(true);
    }
    if column == "sku" {
        return Ok(false);
    }
    // A barcode must also be free among the extra barcodes.
    let n = db::scalar_i64(
        conn,
        "SELECT count(*) FROM part_barcodes
         WHERE upper(barcode) = ?1 AND deleted = 0 AND (?2 IS NULL OR part_id <> ?2)",
        &[v, except],
    )?;
    Ok(n > 0)
}

/// Reject a part number or barcode that another part already carries.
fn check_numbers(conn: &Connection, m: &serde_json::Map<String, Value>, except: Option<&str>) -> ApiResult<()> {
    for (column, label) in [("sku", "این کود پرزه قبلاً برای قطعه دیگری ثبت شده است"), ("barcode", "این بارکد قبلاً برای قطعه دیگری ثبت شده است")] {
        if let Some(v) = m.get(column).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            if number_taken(conn, column, v, except)? {
                return Err(ApiError::validation(column, label));
            }
        }
    }
    Ok(())
}

pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    for f in UPPER_FIELDS {
        if let Some(Value::String(s)) = m.get(*f) {
            let up = s.to_uppercase();
            m.insert((*f).into(), json!(up));
        }
    }
    // A part is counted in pieces unless told otherwise, and a piece is one
    // piece: the two fields that would otherwise break every conversion.
    m.entry("unit".to_string()).or_insert(json!("piece"));
    m.entry("pack_qty".to_string()).or_insert(json!(1));
    // A row is a part for the shop unless the screen says otherwise, which is
    // the common case and keeps the forms short.
    m.entry("item_kind".to_string()).or_insert(json!("part"));
    m.entry("purpose".to_string()).or_insert(json!("shop"));

    let id = input.get("id").and_then(Value::as_str);
    check_numbers(conn, &m, id)?;

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match id {
        Some(id) => {
            let r = w.update("parts", id, m)?;
            w.audit("parts.updated", "parts", id, json!({ "name": r["name_fa"], "sku": r["sku"] }))?;
            r
        }
        None => {
            m.insert("code".into(), json!(next_doc_no(&tx, "PRT")?));
            m.entry("active".to_string()).or_insert(json!(true));
            let r = w.create("parts", m)?;
            w.audit(
                "parts.created",
                "parts",
                r["id"].as_str().unwrap_or_default(),
                json!({ "name": r["name_fa"], "sku": r["sku"] }),
            )?;
            r
        }
    };
    tx.commit()?;
    Ok(Value::Object(row))
}

/// Add or remove one of a part's extra barcodes (a pack, a supplier's label).
pub fn save_barcode(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, &["part_id", "barcode", "label"]);
    normalize_fields(&mut m, &[]);
    if let Some(Value::String(s)) = m.get("barcode") {
        let up = s.to_uppercase();
        m.insert("barcode".into(), json!(up));
    }
    let part_id = m
        .get("part_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::validation("part_id", "قطعه انتخاب نشده است"))?
        .to_string();
    if let Some(bc) = m.get("barcode").and_then(Value::as_str) {
        if number_taken(conn, "barcode", bc, Some(&part_id))? {
            return Err(ApiError::validation("barcode", "این بارکد قبلاً برای قطعه دیگری ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match input.get("id").and_then(Value::as_str) {
        Some(id) => w.update("part_barcodes", id, m)?,
        None => w.create("part_barcodes", m)?,
    };
    w.audit("parts.updated", "parts", &part_id, json!({ "barcode": row["barcode"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete_barcode(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let IdParam { id } = p(params)?;
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("part_barcodes", &id)?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

/// Remove a part from the catalog.
///
/// Refused once the part has any stock history: the ledger is the record of
/// what the shop owned and when, and a row pointing at a part nobody can name
/// is worse than a retired part in the list. Those are deactivated instead.
pub fn delete(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let IdParam { id } = p(params)?;
    let movements = db::scalar_i64(
        conn,
        "SELECT count(*) FROM stock_movements WHERE part_id = ?1",
        &[id.clone().into()],
    )?;
    if movements > 0 {
        return Err(ApiError::business(
            "این قطعه سابقه حرکت انبار دارد و حذف نمی‌شود؛ آن را غیرفعال کنید",
        ));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    for b in db::query_json(
        &tx,
        "SELECT id FROM part_barcodes WHERE part_id = ?1 AND deleted = 0",
        &[id.clone().into()],
        None,
    )? {
        if let Some(bid) = b["id"].as_str() {
            w.soft_delete("part_barcodes", bid)?;
        }
    }
    for a in super::attachments::list_for(&tx, "parts", &id)? {
        if let Some(aid) = a["id"].as_str() {
            w.soft_delete("attachments", aid)?;
        }
    }
    w.soft_delete("parts", &id)?;
    w.audit("parts.deleted", "parts", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}
