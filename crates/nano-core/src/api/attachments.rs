//! Images attached to a customer or an invoice.
//!
//! The customer photo taken on the webcam at the counter, the scan of his
//! tazkira, the scan of the signed paper invoice, and later his fingerprint.
//!
//! The bytes live as base64 inside the encrypted database rather than as loose
//! files. A backup is a SQLCipher export of `nano.db` alone, so files beside it
//! would be missing from every backup and restore; and the sync protocol moves
//! rows as JSON, with no channel for binary. Keeping the image in the row gets
//! encryption, backup and synchronization for free, at the price of a hard size
//! limit — see `nano_shared::MAX_ATTACHMENT_BASE64`, enforced in validation and
//! again by the capture code in the user interface.

use nano_shared::{Permission, MAX_ATTACHMENT_BASE64};
use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{p, IdParam};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::normalize_text;
use crate::writer::Writer;

/// Every column except the image itself. Lists must never carry the bytes.
const META_SQL: &str = "SELECT id, owner_entity, owner_id, kind, mime, bytes, width, height, note,
                               created_at, created_by, sync_state
                        FROM attachments";

/// One picture per customer per kind — a second photo replaces the first. Only
/// the paper invoice may repeat, because a factor can run to several pages.
const REPEATABLE: &[&str] = &["invoice_paper"];

#[derive(Deserialize)]
struct PutInput {
    owner_entity: String,
    owner_id: String,
    kind: String,
    mime: String,
    /// Base64 image data. A `data:` URL prefix is accepted and stripped.
    data: String,
    #[serde(default)]
    width: Option<i64>,
    #[serde(default)]
    height: Option<i64>,
    #[serde(default)]
    note: Option<String>,
}

/// Strip an optional `data:<mime>;base64,` prefix and check the payload really
/// is base64, so nothing else can end up in the column.
fn clean_base64(data: &str) -> ApiResult<String> {
    let body = match data.find(";base64,") {
        Some(i) => &data[i + ";base64,".len()..],
        None => data,
    };
    let body: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    if body.is_empty() {
        return Err(ApiError::validation("data", "تصویر خالی است"));
    }
    if body.len() > MAX_ATTACHMENT_BASE64 {
        return Err(ApiError::validation("data", "حجم تصویر زیاد است؛ تصویر کوچکتری بگیرید"));
    }
    if !body.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=') {
        return Err(ApiError::validation("data", "فایل تصویر معتبر نیست"));
    }
    Ok(body)
}

/// Decoded size, derived here rather than trusted from the request.
fn decoded_bytes(base64: &str) -> i64 {
    let padding = base64.chars().rev().take_while(|c| *c == '=').count();
    (base64.len() as i64 * 3 / 4) - padding as i64
}

pub fn put(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let a: PutInput = p(params)?;
    let data = clean_base64(&a.data)?;

    // The owner must exist, or an orphan image would sit in the database and be
    // rejected by the server's foreign keys at the next push.
    let owner_table = match a.owner_entity.as_str() {
        "customers" => "customers",
        "invoices" => "invoices",
        _ => return Err(ApiError::validation("owner_entity", "نوع مالک معتبر نیست")),
    };
    if db::get_row(conn, owner_table, &a.owner_id)?.is_none() {
        return Err(ApiError::validation("owner_id", "رکورد مربوطه پیدا نشد"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    if !REPEATABLE.contains(&a.kind.as_str()) {
        let previous: Vec<String> = db::query_json(
            &tx,
            "SELECT id FROM attachments WHERE owner_entity = ?1 AND owner_id = ?2 AND kind = ?3 AND deleted = 0",
            &[a.owner_entity.clone().into(), a.owner_id.clone().into(), a.kind.clone().into()],
            None,
        )?
        .iter()
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect();
        for id in previous {
            w.soft_delete("attachments", &id)?;
        }
    }

    let mut m = Map::new();
    m.insert("owner_entity".into(), json!(a.owner_entity));
    m.insert("owner_id".into(), json!(a.owner_id));
    m.insert("kind".into(), json!(a.kind));
    m.insert("mime".into(), json!(a.mime));
    m.insert("bytes".into(), json!(decoded_bytes(&data)));
    m.insert("width".into(), json!(a.width));
    m.insert("height".into(), json!(a.height));
    m.insert("note".into(), json!(a.note.as_deref().map(normalize_text).filter(|s| !s.is_empty())));
    // Inserted last and never passed through text normalisation, which would
    // rewrite digits and Arabic letters and corrupt the payload.
    m.insert("data".into(), json!(data));

    let row = w.create("attachments", m)?;
    let id = row["id"].as_str().unwrap_or_default().to_string();
    w.audit(
        "attachments.saved",
        "attachments",
        &id,
        json!({ "owner_entity": row["owner_entity"], "owner_id": row["owner_id"], "kind": row["kind"] }),
    )?;
    tx.commit()?;

    // Return the metadata only; the caller already has the image.
    Ok(db::query_one(conn, &format!("{META_SQL} WHERE id = ?1"), &[id.into()], None)?.unwrap_or(Value::Null))
}

/// Attachment metadata of one owner, for embedding in another response.
pub fn list_for(conn: &Connection, owner_entity: &str, owner_id: &str) -> ApiResult<Vec<Value>> {
    let args: Vec<SqlValue> = vec![owner_entity.to_string().into(), owner_id.to_string().into()];
    db::query_json(
        conn,
        &format!("{META_SQL} WHERE owner_entity = ?1 AND owner_id = ?2 AND deleted = 0 ORDER BY kind, created_at"),
        &args,
        None,
    )
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    #[derive(Deserialize)]
    struct Input {
        owner_entity: String,
        owner_id: String,
    }
    let Input { owner_entity, owner_id } = p(params)?;
    Ok(json!({ "rows": list_for(conn, &owner_entity, &owner_id)? }))
}

/// The one call that returns image bytes, so a single picture is fetched only
/// when it is actually shown.
pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    let IdParam { id } = p(params)?;
    db::query_one(
        conn,
        "SELECT id, owner_entity, owner_id, kind, mime, data, bytes, width, height, note
         FROM attachments WHERE id = ?1 AND deleted = 0",
        &[id.into()],
        None,
    )?
    .ok_or_else(|| ApiError::not_found("تصویر پیدا نشد"))
}

pub fn delete(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let IdParam { id } = p(params)?;
    if db::get_row(conn, "attachments", &id)?.is_none() {
        return Err(ApiError::not_found("تصویر پیدا نشد"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("attachments", &id)?;
    w.audit("attachments.deleted", "attachments", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_data_url_and_rejects_rubbish() {
        assert_eq!(clean_base64("data:image/jpeg;base64,AAEC").unwrap(), "AAEC");
        assert_eq!(clean_base64("AAEC").unwrap(), "AAEC");
        // Whitespace from a wrapped payload is harmless.
        assert_eq!(clean_base64("AA\nEC").unwrap(), "AAEC");
        assert_eq!(clean_base64("").unwrap_err().field.as_deref(), Some("data"));
        assert_eq!(clean_base64("نه").unwrap_err().field.as_deref(), Some("data"));
        let huge = "A".repeat(MAX_ATTACHMENT_BASE64 + 1);
        assert_eq!(clean_base64(&huge).unwrap_err().field.as_deref(), Some("data"));
    }

    #[test]
    fn reports_the_decoded_size() {
        assert_eq!(decoded_bytes("AAAA"), 3);
        assert_eq!(decoded_bytes("AAA="), 2);
        assert_eq!(decoded_bytes("AA=="), 1);
    }
}
