//! The small lists a part is filed under: categories, brands, and the places
//! stock can sit.
//!
//! All three are short, hand-maintained lists. They are kept apart from
//! `parts.rs` because they are configuration rather than inventory: a part is
//! created many times a week, a brand once a month, a location once.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{normalize_fields, p, pick, row_param, IdParam};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

/// The three places stock sits, created on first run.
///
/// The motorcycles arrive from China in pieces, so the store house keeps two
/// kinds of stock that must not be confused: parts set aside for the workers
/// to build with, and parts for the shop to sell or repair with. They are
/// separate places rather than a label, so "how many brake pads are reserved
/// for assembly" is a question with an answer.
///
/// More can be added later without a schema change — the ledger already
/// records a location per movement.
pub const DEFAULT_LOCATIONS: &[(&str, &str, &str)] = &[
    ("WH", "انبار مرکزی", "warehouse"),
    ("ASM", "گدام مونتاژ", "assembly"),
    ("SHOP", "فروشگاه", "shop"),
];

/// Create the warehouse and the shop. Called once, during set-up.
pub fn write_default_locations(w: &Writer<'_, '_>) -> ApiResult<()> {
    for (code, name, kind) in DEFAULT_LOCATIONS {
        let taken = db::scalar_i64(
            w.tx,
            "SELECT count(*) FROM locations WHERE lower(code) = lower(?1) AND deleted = 0",
            &[code.to_string().into()],
        )?;
        if taken > 0 {
            continue;
        }
        let mut m = serde_json::Map::new();
        m.insert("code".into(), json!(code));
        m.insert("name".into(), json!(name));
        m.insert("kind".into(), json!(kind));
        m.insert("active".into(), json!(true));
        w.create("locations", m)?;
    }
    Ok(())
}

/// The id of the one warehouse, and of the one shop.
///
/// Every stock document needs them, and with a single store house there is
/// nothing to choose, so the core resolves them rather than making the screen
/// pass them. With a second warehouse the caller passes the location instead
/// and this stays as the default.
// Used by the stock documents in `stock.rs`.
#[allow(dead_code)]
pub fn default_location(conn: &Connection, kind: &str) -> ApiResult<String> {
    db::query_one(
        conn,
        "SELECT id FROM locations WHERE kind = ?1 AND active = 1 AND deleted = 0 ORDER BY code LIMIT 1",
        &[kind.to_string().into()],
        None,
    )?
    .and_then(|r| r["id"].as_str().map(str::to_string))
    .ok_or_else(|| ApiError::business(format!("محل نگهداری «{kind}» تعریف نشده است")))
}

pub fn locations(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::StockView)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT id, code, name, kind, active, sync_state FROM locations WHERE deleted = 0 ORDER BY kind DESC, code",
        &[],
        nano_shared::entity("locations"),
    )?))
}

pub fn save_location(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SettingsManage)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, &["code", "name", "kind", "active"]);
    normalize_fields(&mut m, &[]);
    let id = input.get("id").and_then(Value::as_str);
    if let Some(code) = m.get("code").and_then(Value::as_str) {
        if code_taken(conn, "locations", code, id)? {
            return Err(ApiError::validation("code", "این کد محل قبلاً ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match id {
        Some(id) => w.update("locations", id, m)?,
        None => {
            m.entry("active".to_string()).or_insert(json!(true));
            w.create("locations", m)?
        }
    };
    w.audit("locations.saved", "locations", row["id"].as_str().unwrap_or_default(), json!({ "name": row["name"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

/// How many parts a category or brand is used by. The screens show it, and
/// `delete` refuses while it is not zero.
fn usage(conn: &Connection, column: &str, id: &str) -> ApiResult<i64> {
    db::scalar_i64(
        conn,
        &format!("SELECT count(*) FROM parts WHERE {column} = ?1 AND deleted = 0"),
        &[id.to_string().into()],
    )
}

pub fn categories(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT c.id, c.name_fa, c.name_en, c.active, c.sync_state,
                coalesce((SELECT count(*) FROM parts p WHERE p.category_id = c.id AND p.deleted = 0), 0) AS part_count
         FROM categories c WHERE c.deleted = 0 ORDER BY c.name_fa",
        &[],
        None,
    )?))
}

pub fn save_category(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, &["name_fa", "name_en", "active"]);
    normalize_fields(&mut m, &[]);
    let id = input.get("id").and_then(Value::as_str);
    if let Some(name) = m.get("name_fa").and_then(Value::as_str) {
        if name_taken(conn, "categories", "name_fa", name, id)? {
            return Err(ApiError::validation("name_fa", "این دسته‌بندی قبلاً ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match id {
        Some(id) => w.update("categories", id, m)?,
        None => {
            m.entry("active".to_string()).or_insert(json!(true));
            w.create("categories", m)?
        }
    };
    w.audit("categories.saved", "categories", row["id"].as_str().unwrap_or_default(), json!({ "name": row["name_fa"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete_category(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let IdParam { id } = p(params)?;
    if usage(conn, "category_id", &id)? > 0 {
        return Err(ApiError::business("این دسته‌بندی روی قطعاتی ثبت است و حذف نمی‌شود"));
    }
    soft_delete(conn, ctx, "categories", &id)
}

pub fn brands(conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    Ok(json!(db::query_json(
        conn,
        "SELECT b.id, b.name, b.active, b.sync_state,
                coalesce((SELECT count(*) FROM parts p WHERE p.brand_id = b.id AND p.deleted = 0), 0) AS part_count
         FROM brands b WHERE b.deleted = 0 ORDER BY b.name",
        &[],
        None,
    )?))
}

pub fn save_brand(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, &["name", "active"]);
    normalize_fields(&mut m, &[]);
    let id = input.get("id").and_then(Value::as_str);
    if let Some(name) = m.get("name").and_then(Value::as_str) {
        if name_taken(conn, "brands", "name", name, id)? {
            return Err(ApiError::validation("name", "این برند قبلاً ثبت شده است"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match id {
        Some(id) => w.update("brands", id, m)?,
        None => {
            m.entry("active".to_string()).or_insert(json!(true));
            w.create("brands", m)?
        }
    };
    w.audit("brands.saved", "brands", row["id"].as_str().unwrap_or_default(), json!({ "name": row["name"] }))?;
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete_brand(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsEdit)?;
    let IdParam { id } = p(params)?;
    if usage(conn, "brand_id", &id)? > 0 {
        return Err(ApiError::business("این برند روی قطعاتی ثبت است و حذف نمی‌شود"));
    }
    soft_delete(conn, ctx, "brands", &id)
}

fn soft_delete(conn: &Connection, ctx: &Ctx, entity: &str, id: &str) -> ApiResult<Value> {
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete(entity, id)?;
    w.audit(&format!("{entity}.saved"), entity, id, json!({ "deleted": true }))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

/// Case-insensitive duplicate check on a name, ignoring the row being edited.
fn name_taken(conn: &Connection, table: &str, column: &str, value: &str, except: Option<&str>) -> ApiResult<bool> {
    let n = db::scalar_i64(
        conn,
        &format!(
            "SELECT count(*) FROM {table}
             WHERE lower({column}) = lower(?1) AND deleted = 0 AND (?2 IS NULL OR id <> ?2)"
        ),
        &[value.trim().to_string().into(), except.map(str::to_string).into()],
    )?;
    Ok(n > 0)
}

fn code_taken(conn: &Connection, table: &str, value: &str, except: Option<&str>) -> ApiResult<bool> {
    name_taken(conn, table, "code", value, except)
}
