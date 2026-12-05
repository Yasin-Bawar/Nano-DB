//! Audit log viewer.

use nano_shared::Permission;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{p, ListParams};
use crate::db;
use crate::error::ApiResult;
use crate::session::Ctx;

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::AuditView)?;
    let a: ListParams = p(params)?;
    let from = format!("{}T00:00:00", a.from());
    let to = format!("{}T23:59:59.999Z", a.to());
    Ok(json!(db::query_json(
        conn,
        "SELECT a.id, a.created_at, a.username, a.action, a.entity, a.entity_id, a.details, a.origin_device
         FROM audit_logs a
         WHERE a.created_at BETWEEN ?2 AND ?3
           AND (a.action LIKE ?1 ESCAPE '\\' OR coalesce(a.username,'') LIKE ?1 ESCAPE '\\' OR coalesce(a.details,'') LIKE ?1 ESCAPE '\\')
         ORDER BY a.created_at DESC LIMIT ?4 OFFSET ?5",
        &[a.q().into(), from.into(), to.into(), a.limit().into(), a.offset().into()],
        None,
    )?))
}
