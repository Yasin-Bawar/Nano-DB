//! Encrypted backups and restore.
//!
//! * Manual backups are encrypted with a password chosen by the administrator,
//!   so they can be restored on any computer (disaster recovery).
//! * Automatic daily backups are encrypted with this computer's database key
//!   and kept in the `backups` folder (last 14 days).
//! * Restore never deletes the current database: it is moved aside first.

use std::path::{Path, PathBuf};

use nano_shared::Permission;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::Api;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::keystore::DB_KEY;
use crate::session::Ctx;
use crate::writer::audit_standalone;

pub const AUTO_KEEP: usize = 14;

fn check_backup_password(pw: &str) -> ApiResult<()> {
    if pw.chars().count() < 8 {
        return Err(ApiError::validation("password", "رمز نسخه پشتیبان باید حداقل ۸ حرف باشد"));
    }
    Ok(())
}

/// Export the open database into `dest`, encrypted with `key_sql` (either a
/// passphrase string or `x'hex'` raw key literal).
fn export_to(conn: &Connection, dest: &Path, key: &str, raw_key: bool) -> ApiResult<()> {
    if dest.exists() {
        return Err(ApiError::business("فایلی با این نام از قبل وجود دارد"));
    }
    let dest_str = dest.to_string_lossy().to_string();
    if raw_key {
        conn.execute_batch(&format!(
            "ATTACH DATABASE '{}' AS nano_backup KEY \"x'{}'\";",
            dest_str.replace('\'', "''"),
            key
        ))?;
    } else {
        conn.execute("ATTACH DATABASE ?1 AS nano_backup KEY ?2", params![dest_str, key])?;
    }
    let result = conn.query_row("SELECT sqlcipher_export('nano_backup')", [], |_| Ok(()));
    let user_version: i64 = conn.query_row("PRAGMA main.user_version", [], |r| r.get(0)).unwrap_or(0);
    let _ = conn.execute_batch(&format!("PRAGMA nano_backup.user_version = {user_version};"));
    conn.execute_batch("DETACH DATABASE nano_backup;")?;
    result?;
    Ok(())
}

#[derive(Deserialize)]
struct CreateParams {
    path: String,
    password: String,
}

pub fn create(api: &Api, conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::BackupManage)?;
    let a: CreateParams = crate::api::p_pub(params)?;
    check_backup_password(&a.password)?;
    let dest = PathBuf::from(&a.path);
    export_to(conn, &dest, &a.password, false)?;
    verify_backup(&dest, &a.password, false)?;
    audit_standalone(conn, ctx, "backup.created", json!({ "file": dest.file_name().map(|f| f.to_string_lossy().to_string()) }))?;
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let _ = api;
    Ok(json!({ "ok": true, "path": a.path, "size": size }))
}

/// Open a backup read-only and check its integrity. Returns its schema version.
pub fn verify_backup(path: &Path, key: &str, raw_key: bool) -> ApiResult<i64> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if raw_key {
        db::apply_key(&c, key)?;
    } else {
        c.pragma_update(None, "key", key)?;
    }
    let ok: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| ApiError::new("BACKUP_PASSWORD", "رمز نسخه پشتیبان نادرست است یا فایل خراب است"))?;
    if ok != "ok" {
        return Err(ApiError::new("BACKUP_CORRUPT", "فایل نسخه پشتیبان آسیب دیده است"));
    }
    let version = db::schema_version(&c)?;
    if version > db::SCHEMA_VERSION {
        return Err(ApiError::new("DB_VERSION", "این نسخه پشتیبان با نسخه جدیدتر برنامه ساخته شده است"));
    }
    Ok(version)
}

/// Daily automatic backup (called at startup). Keeps the newest `AUTO_KEEP`.
pub fn auto_backup(api: &Api) -> ApiResult<Option<PathBuf>> {
    let Some(paths) = &api.paths else { return Ok(None) };
    let name = format!("auto-{}.nanobak", chrono::Local::now().format("%Y-%m-%d"));
    let dest = paths.backups_dir.join(&name);
    if dest.exists() {
        return Ok(None);
    }
    let key = api.secrets.get(DB_KEY)?.ok_or_else(|| ApiError::internal("database key missing"))?;
    {
        let conn = api.conn.lock().unwrap();
        export_to(&conn, &dest, &key, true)?;
    }
    let mut autos: Vec<PathBuf> = std::fs::read_dir(&paths.backups_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("auto-")))
        .collect();
    autos.sort();
    while autos.len() > AUTO_KEEP {
        let old = autos.remove(0);
        let _ = std::fs::remove_file(old);
    }
    Ok(Some(dest))
}

pub fn list(api: &Api, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::BackupManage)?;
    let Some(paths) = &api.paths else { return Ok(json!([])) };
    let mut out = Vec::new();
    for e in std::fs::read_dir(&paths.backups_dir)?.flatten() {
        let meta = e.metadata()?;
        let modified = meta.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        out.push(json!({
            "name": e.file_name().to_string_lossy(),
            "path": e.path().to_string_lossy(),
            "size": meta.len(),
            "modified": modified,
            "automatic": e.file_name().to_string_lossy().starts_with("auto-"),
        }));
    }
    out.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
    Ok(json!(out))
}

pub fn info(api: &Api, conn: &Connection, ctx: &Ctx) -> ApiResult<Value> {
    ctx.require(Permission::BackupManage)?;
    Ok(json!({
        "data_dir": api.paths.as_ref().map(|p| p.data_dir.to_string_lossy().to_string()),
        "backups_dir": api.paths.as_ref().map(|p| p.backups_dir.to_string_lossy().to_string()),
        "pending_sync_groups": crate::sync::pending_count(conn)?,
    }))
}

#[derive(Deserialize)]
struct RestoreParams {
    path: String,
    /// Password for manual backups; omitted for automatic backups.
    #[serde(default)]
    password: Option<String>,
    /// Must be true when this computer still has changes that were not uploaded.
    #[serde(default)]
    confirm_unsynced: bool,
}

pub fn restore(api: &Api, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::BackupManage)?;
    let a: RestoreParams = crate::api::p_pub(params)?;
    let paths = api.paths.as_ref().ok_or_else(|| ApiError::internal("no data directory"))?;
    let src = PathBuf::from(&a.path);
    let device_key = api.secrets.get(DB_KEY)?.ok_or_else(|| ApiError::internal("database key missing"))?;
    let (src_key, raw) = match a.password.as_deref().filter(|s| !s.is_empty()) {
        Some(pw) => (pw.to_string(), false),
        None => (device_key.clone(), true),
    };
    verify_backup(&src, &src_key, raw)?;

    let mut conn = api.conn.lock().unwrap();
    let pending = crate::sync::pending_count(&conn)?;
    if pending > 0 && !a.confirm_unsynced {
        return Err(ApiError::new(
            "UNSYNCED_DATA",
            format!("این کمپیوتر {pending} تغییر ارسال‌نشده دارد. قبل از بازیابی همگام‌سازی کنید یا بازیابی را تأیید کنید (پایگاه داده فعلی حذف نمی‌شود و نگهداری می‌گردد)."),
        ));
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    // 1. Copy the backup and re-encrypt the copy with this computer's key.
    let tmp = paths.data_dir.join(format!("restore-{stamp}.tmp"));
    std::fs::copy(&src, &tmp)?;
    {
        let rekey = || -> ApiResult<()> {
            let c = Connection::open(&tmp)?;
            if raw {
                db::apply_key(&c, &src_key)?;
            } else {
                c.pragma_update(None, "key", &src_key)?;
            }
            c.execute_batch("PRAGMA journal_mode = DELETE;")?;
            c.execute_batch(&format!("PRAGMA rekey = \"x'{device_key}'\";"))?;
            Ok(())
        };
        if let Err(e) = rekey() {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    // 2. Switch to an in-memory connection so the database file can be moved.
    let old = std::mem::replace(&mut *conn, db::open_memory(api.domain)?);
    let _ = old.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    drop(old);
    let kept = paths.data_dir.join(format!("nano.db.before-restore-{stamp}"));
    std::fs::rename(&paths.db_path, &kept)?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{}", paths.db_path.display(), ext));
        if side.exists() {
            let _ = std::fs::rename(&side, PathBuf::from(format!("{}{}", kept.display(), ext)));
        }
    }
    std::fs::rename(&tmp, &paths.db_path)?;
    // 3. Reopen. The device identity of this computer is preserved.
    let new_conn = match db::open(&paths.db_path, &device_key, api.domain) {
        Ok(c) => c,
        Err(e) => {
            // Roll back to the previous database.
            let _ = std::fs::rename(&paths.db_path, paths.data_dir.join(format!("restore-failed-{stamp}.db")));
            std::fs::rename(&kept, &paths.db_path)?;
            *conn = db::open(&paths.db_path, &device_key, api.domain)?;
            return Err(e);
        }
    };
    *conn = new_conn;
    let device_id = crate::api::ensure_device_pub(&conn)?;
    if device_id != api.device_id {
        // Backup came from another computer: keep this computer's identity.
        conn.execute("UPDATE device SET id = ?1, registered = 0", [&api.device_id])?;
    }
    // Every device-local counter must stay ahead of documents already issued.
    api.sessions.revoke_all();
    drop(conn);
    let conn = api.conn.lock().unwrap();
    let sys = Ctx::system(&api.device_id);
    audit_standalone(&conn, &Ctx { username: ctx.username.clone(), user_id: ctx.user_id.clone(), ..sys }, "backup.restored", json!({ "file": src.file_name().map(|f| f.to_string_lossy().to_string()), "previous_database": kept.file_name().map(|f| f.to_string_lossy().to_string()) }))?;
    Ok(json!({ "ok": true, "previous_database": kept.to_string_lossy(), "relogin": true }))
}
