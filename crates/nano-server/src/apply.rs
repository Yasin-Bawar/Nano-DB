//! Server-side application of change groups.
//!
//! Each group runs inside a savepoint: every row is validated with the shared
//! rules, the author's permission is checked, optimistic concurrency is
//! enforced with `version`, business rules are re-checked against the central
//! data, and deferred foreign keys are verified. If anything fails, the
//! savepoint is rolled back and nothing from that group is stored.

use std::collections::HashMap;

use nano_shared::permissions::has_permission;
use nano_shared::sync::{AppliedRow, ChangeGroup, GroupResult, GroupStatus, ServerRow};
use nano_shared::{entity, validate_row, EntityDef, Permission};
use serde_json::{json, Value};
use tokio_postgres::Transaction;

use crate::auth::Device;

fn cols(def: &EntityDef) -> String {
    def.all_columns().map(|c| c.name).chain(std::iter::once("server_seq")).collect::<Vec<_>>().join(", ")
}

async fn current_row(tx: &Transaction<'_>, def: &EntityDef, id: &str) -> Result<Option<(Value, i64, i64)>, tokio_postgres::Error> {
    let sql = format!("SELECT row_to_json(t)::jsonb - 'server_seq', t.version, t.server_seq FROM {} t WHERE t.id::text = $1 FOR UPDATE", def.table());
    Ok(tx.query_opt(&sql, &[&id]).await?.map(|r| (r.get::<_, Value>(0), r.get::<_, i64>(1), r.get::<_, i64>(2))))
}

async fn server_copy(tx: &Transaction<'_>, entity_name: &str, id: &str) -> Option<ServerRow> {
    let def = entity(entity_name)?;
    current_row(tx, def, id).await.ok().flatten().map(|(row, _, seq)| ServerRow { entity: entity_name.into(), server_seq: seq, row })
}

/// Look up the permissions of the user who authored a change.
async fn author_can(tx: &Transaction<'_>, device: &Device, author: &str, entity_name: &str, perm: Permission) -> Result<bool, tokio_postgres::Error> {
    if perm == Permission::None {
        return Ok(true);
    }
    if author == "system" {
        // Only the bootstrap computer may create the initial administrator and settings.
        return Ok(device.bootstrap && matches!(entity_name, "users" | "settings"));
    }
    let row = tx
        .query_opt("SELECT role, permissions FROM users WHERE id::text = $1 AND active AND NOT deleted", &[&author])
        .await?;
    Ok(match row {
        Some(r) => has_permission(r.get::<_, &str>(0), r.get::<_, Option<&str>>(1), perm),
        None => false,
    })
}

fn friendly_db_error(e: &tokio_postgres::Error) -> String {
    if let Some(db) = e.as_db_error() {
        let c = db.constraint().unwrap_or("");
        return match c {
            "invoices_chassis_uq" => "برای این شماره شاسی در سرور قبلاً فاکتور صادر شده است".into(),
            "users_username_uq" => "این نام کاربری در سرور قبلاً ثبت شده است".into(),
            "invoices_invoice_no_uq" => "شماره فاکتور تکراری است (کد دستگاه را بررسی کنید)".into(),
            _ if db.code().code().starts_with("23") => format!("قواعد یکپارچگی داده رعایت نشده است ({c})"),
            _ => format!("خطای پایگاه داده: {}", db.message()),
        };
    }
    format!("خطای پایگاه داده: {e}")
}

/// Business rules that need the central data set.
async fn check_business_rules(tx: &Transaction<'_>, group: &ChangeGroup) -> Result<Option<String>, tokio_postgres::Error> {
    for c in &group.changes {
        // An attachment names its owner by id but cannot carry a foreign key,
        // because the owner is either a customer or an invoice. Checking it
        // here keeps orphan images out of the central database.
        if c.entity == "attachments" {
            let owner_entity = c.row.get("owner_entity").and_then(Value::as_str).unwrap_or("");
            let owner_id = c.row.get("owner_id").and_then(Value::as_str).unwrap_or("");
            let sql = match owner_entity {
                "customers" => "SELECT count(*) FROM customers WHERE id::text = $1",
                "invoices" => "SELECT count(*) FROM invoices WHERE id::text = $1",
                _ => return Ok(Some("نوع مالک تصویر معتبر نیست".into())),
            };
            let n: i64 = tx.query_one(sql, &[&owner_id]).await?.get(0);
            if n == 0 {
                return Ok(Some("رکورد مربوط به این تصویر در سرور پیدا نشد".into()));
            }
        }
        if c.entity == "users" {
            let admins: i64 = tx
                .query_one("SELECT count(*) FROM users WHERE role = 'admin' AND active AND NOT deleted", &[])
                .await?
                .get(0);
            if admins == 0 {
                return Ok(Some("حداقل یک مدیر فعال باید باقی بماند".into()));
            }
        }
    }
    Ok(None)
}

enum Outcome {
    Applied(Vec<AppliedRow>),
    Conflict(String, Vec<(String, String)>),
    Rejected(String, Vec<(String, String)>),
}

async fn apply_inner(
    tx: &Transaction<'_>,
    device: &Device,
    group: &ChangeGroup,
    chain: &mut HashMap<(String, String), (i64, i64)>,
) -> Result<Outcome, tokio_postgres::Error> {
    let touched: Vec<(String, String)> = group.changes.iter().map(|c| (c.entity.clone(), c.id.clone())).collect();
    let mut applied = Vec::new();
    let mut local_chain = Vec::new();
    for c in &group.changes {
        // An entity this server does not serve is as unknown as one that does
        // not exist: the registry knows the warehouse tables, but this database
        // has none of them, so accepting the row would fail the whole request
        // instead of rejecting one group.
        let def = match entity(&c.entity) {
            Some(def) if def.domain.belongs_to(crate::routes::SERVES) => def,
            _ => return Ok(Outcome::Rejected(format!("نوع رکورد ناشناخته: {}", c.entity), touched)),
        };
        let Some(obj) = c.row.as_object() else {
            return Ok(Outcome::Rejected("رکورد نامعتبر".into(), touched));
        };
        if obj.get("id").and_then(Value::as_str) != Some(c.id.as_str()) {
            return Ok(Outcome::Rejected("شناسه رکورد مطابقت ندارد".into(), touched));
        }
        // Only registry columns are accepted.
        let mut row: serde_json::Map<String, Value> =
            obj.iter().filter(|(k, _)| def.column(k).is_some()).map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Err(e) = validate_row(&c.entity, &Value::Object(row.clone())) {
            return Ok(Outcome::Rejected(format!("{}: {}", e.field, e.message), touched));
        }
        let author = row.get("updated_by").and_then(Value::as_str).unwrap_or("").to_string();
        if !author_can(tx, device, &author, &c.entity, def.write_permission).await? {
            return Ok(Outcome::Rejected(format!("کاربر صلاحیت ثبت این تغییر را ندارد ({})", c.entity), touched));
        }

        let key = (c.entity.clone(), c.id.clone());
        let base = match chain.get(&key) {
            Some((orig, new)) if *orig == c.base_version => *new,
            _ => c.base_version,
        };
        let current = current_row(tx, def, &c.id).await?;
        let seq: i64 = tx.query_one("SELECT nextval('nano_change_seq')", &[]).await?.get(0);
        let new_version = match &current {
            None if base == 0 => {
                row.insert("version".into(), json!(1));
                row.insert("origin_device".into(), json!(device.id.to_string()));
                row.insert("server_seq".into(), json!(seq));
                let sql = format!(
                    "INSERT INTO {t} ({c}) SELECT {c} FROM json_populate_record(null::{t}, $1::json)",
                    t = def.table(),
                    c = cols(def)
                );
                tx.execute(&sql, &[&Value::Object(row)]).await?;
                1
            }
            None => return Ok(Outcome::Rejected("این رکورد در سرور وجود ندارد".into(), touched)),
            Some((_, v, _)) if *v != base => {
                return Ok(Outcome::Conflict(
                    "این رکورد در کمپیوتر دیگری تغییر کرده است".into(),
                    touched,
                ))
            }
            Some((cur, v, _)) => {
                if def.insert_only {
                    // Append-only rows are immutable; an identical re-send is accepted.
                    applied.push(AppliedRow { entity: c.entity.clone(), id: c.id.clone(), version: *v, server_seq: current.as_ref().unwrap().2 });
                    let _ = cur;
                    continue;
                }
                let nv = v + 1;
                // Creation metadata can never be changed by a client.
                for k in ["created_at", "created_by", "origin_device"] {
                    row.insert(k.into(), cur.get(k).cloned().unwrap_or(Value::Null));
                }
                row.insert("version".into(), json!(nv));
                row.insert("server_seq".into(), json!(seq));
                let sql = format!(
                    "UPDATE {t} SET ({c}) = (SELECT {c} FROM json_populate_record(null::{t}, $1::json)) WHERE id::text = $2",
                    t = def.table(),
                    c = cols(def)
                );
                tx.execute(&sql, &[&Value::Object(row), &c.id]).await?;
                nv
            }
        };
        local_chain.push((key, c.base_version, new_version));
        applied.push(AppliedRow { entity: c.entity.clone(), id: c.id.clone(), version: new_version, server_seq: seq });
    }
    tx.batch_execute("SET CONSTRAINTS ALL IMMEDIATE").await?;
    tx.batch_execute("SET CONSTRAINTS ALL DEFERRED").await?;
    if let Some(msg) = check_business_rules(tx, group).await? {
        return Ok(Outcome::Rejected(msg, touched));
    }
    for (key, orig, new) in local_chain {
        chain.insert(key, (orig, new));
    }
    Ok(Outcome::Applied(applied))
}

/// Apply one group atomically within the caller's transaction.
pub async fn apply_group(
    tx: &mut Transaction<'_>,
    device: &Device,
    group: &ChangeGroup,
    chain: &mut HashMap<(String, String), (i64, i64)>,
) -> Result<GroupResult, tokio_postgres::Error> {
    let sp = tx.savepoint("nano_group").await?;
    let outcome = apply_inner(&sp, device, group, chain).await;
    let (status, message, applied, touched) = match outcome {
        Ok(Outcome::Applied(applied)) => {
            sp.commit().await?;
            return Ok(GroupResult { group_id: group.group_id.clone(), status: GroupStatus::Applied, message: None, applied, server_rows: vec![] });
        }
        Ok(Outcome::Conflict(m, t)) => (GroupStatus::Conflict, m, vec![], t),
        Ok(Outcome::Rejected(m, t)) => (GroupStatus::Rejected, m, vec![], t),
        Err(e) => {
            let msg = friendly_db_error(&e);
            tracing::warn!(group = %group.group_id, "group rejected: {e}");
            let t = group.changes.iter().map(|c| (c.entity.clone(), c.id.clone())).collect();
            (GroupStatus::Rejected, msg, vec![], t)
        }
    };
    sp.rollback().await?;
    // Current server copies of every touched row, so the device can show both versions.
    let mut server_rows = Vec::new();
    for (ent, id) in touched {
        if let Some(r) = server_copy(tx, &ent, &id).await {
            server_rows.push(r);
        }
    }
    let _: Vec<AppliedRow> = applied;
    Ok(GroupResult { group_id: group.group_id.clone(), status, message: Some(message), applied: vec![], server_rows })
}
