//! Transactional writes to synchronized tables.
//!
//! Every local change goes through [`Writer`], which fills in metadata,
//! validates the full row with the shared rules, writes it and records it in
//! the sync outbox under one *group* so the server applies related changes
//! atomically.

use nano_shared::{entity, validate_row, EntityDef};
use rusqlite::{params, Transaction};
use serde_json::{json, Map, Value};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{new_id, now_ts};

pub struct Writer<'a, 't> {
    pub tx: &'a Transaction<'t>,
    pub ctx: &'a Ctx,
    pub group_id: String,
}

fn def(name: &str) -> ApiResult<&'static EntityDef> {
    entity(name).ok_or_else(|| ApiError::internal(format!("unknown entity {name}")))
}

/// Remove keys that callers may never set directly.
fn strip_meta(fields: &mut Map<String, Value>) {
    for k in ["version", "created_at", "updated_at", "created_by", "updated_by", "origin_device", "deleted"] {
        fields.remove(k);
    }
}

impl<'a, 't> Writer<'a, 't> {
    pub fn new(tx: &'a Transaction<'t>, ctx: &'a Ctx) -> Self {
        Self { tx, ctx, group_id: new_id() }
    }

    fn enqueue(&self, entity: &str, id: &str) -> ApiResult<()> {
        self.tx.execute(
            "INSERT INTO sync_outbox(group_id, entity, entity_id, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![self.group_id, entity, id, now_ts()],
        )?;
        Ok(())
    }

    /// Create a new row. Unknown fields are rejected by validation.
    pub fn create(&self, entity_name: &str, mut fields: Map<String, Value>) -> ApiResult<Map<String, Value>> {
        let def = def(entity_name)?;
        strip_meta(&mut fields);
        let id = match fields.get("id").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => new_id(),
        };
        if db::get_row(self.tx, entity_name, &id)?.is_some() {
            return Err(ApiError::business("این رکورد قبلاً ثبت شده است"));
        }
        let now = now_ts();
        fields.insert("id".into(), json!(id));
        fields.insert("version".into(), json!(0));
        fields.insert("created_at".into(), json!(now));
        fields.insert("updated_at".into(), json!(now));
        fields.insert("created_by".into(), json!(self.ctx.user_id));
        fields.insert("updated_by".into(), json!(self.ctx.user_id));
        fields.insert("origin_device".into(), json!(self.ctx.device_id));
        fields.insert("deleted".into(), json!(false));
        validate_row(entity_name, &Value::Object(fields.clone()))?;
        db::upsert_row(self.tx, def, &fields, "pending", None)?;
        self.enqueue(entity_name, &id)?;
        Ok(fields)
    }

    /// Update selected fields of an existing row.
    pub fn update(&self, entity_name: &str, id: &str, mut patch: Map<String, Value>) -> ApiResult<Map<String, Value>> {
        let def = def(entity_name)?;
        if def.insert_only {
            return Err(ApiError::business("این نوع رکورد قابل ویرایش نیست"));
        }
        strip_meta(&mut patch);
        patch.remove("id");
        let mut row = db::get_row(self.tx, entity_name, id)?.ok_or_else(|| ApiError::not_found("رکورد پیدا نشد"))?;
        if row.get("deleted").and_then(Value::as_bool) == Some(true) {
            return Err(ApiError::not_found("رکورد حذف شده است"));
        }
        let mut changed = false;
        for (k, v) in patch {
            if row.get(&k) != Some(&v) {
                row.insert(k, v);
                changed = true;
            }
        }
        if !changed {
            return Ok(row);
        }
        row.insert("updated_at".into(), json!(now_ts()));
        row.insert("updated_by".into(), json!(self.ctx.user_id));
        validate_row(entity_name, &Value::Object(row.clone()))?;
        db::upsert_row(self.tx, def, &row, "pending", None)?;
        self.enqueue(entity_name, id)?;
        Ok(row)
    }

    /// Soft delete (rows are never physically removed so history and
    /// synchronization stay consistent).
    pub fn soft_delete(&self, entity_name: &str, id: &str) -> ApiResult<()> {
        let def = def(entity_name)?;
        let mut row = db::get_row(self.tx, entity_name, id)?.ok_or_else(|| ApiError::not_found("رکورد پیدا نشد"))?;
        row.insert("deleted".into(), json!(true));
        row.insert("updated_at".into(), json!(now_ts()));
        row.insert("updated_by".into(), json!(self.ctx.user_id));
        db::upsert_row(self.tx, def, &row, "pending", None)?;
        self.enqueue(entity_name, id)
    }

    /// Append an audit log entry (synchronized to the server).
    pub fn audit(&self, action: &str, entity_name: &str, entity_id: &str, details: Value) -> ApiResult<()> {
        let mut m = Map::new();
        m.insert("user_id".into(), json!(self.ctx.user_id));
        m.insert("username".into(), json!(self.ctx.username));
        m.insert("action".into(), json!(action));
        m.insert("entity".into(), json!(entity_name));
        m.insert("entity_id".into(), json!(entity_id));
        m.insert("details".into(), json!(details.to_string()));
        self.create("audit_logs", m)?;
        Ok(())
    }
}

/// Write an audit entry in its own transaction (login events etc.).
pub fn audit_standalone(conn: &rusqlite::Connection, ctx: &Ctx, action: &str, details: Value) -> ApiResult<()> {
    let tx = conn.unchecked_transaction()?;
    Writer::new(&tx, ctx).audit(action, "", "", details)?;
    tx.commit()?;
    Ok(())
}
