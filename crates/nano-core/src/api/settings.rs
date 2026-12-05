//! Store settings (synchronized between computers).

use nano_shared::Permission;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use super::Api;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

pub const DEFAULTS: &[(&str, &str)] = &[
    ("store_name", "NANO"),
    ("store_phone", ""),
    ("store_address", ""),
    ("invoice_footer", "از خرید شما سپاسگزاریم. لطفاً این فاکتور را برای استفاده از گرانتی نگهداری کنید."),
    (
        "warranty_terms_bicycle",
        "گرانتی شامل نقص فنی موتور، کنترولر و شاسی در شرایط استفاده عادی می‌باشد. آسیب ناشی از تصادف، آب، استفاده نادرست یا باز کردن توسط اشخاص غیرمجاز شامل گرانتی نمی‌شود.",
    ),
    (
        "warranty_terms_battery",
        "گرانتی بتری شامل نقص تولید و کاهش غیرعادی ظرفیت می‌باشد. شارژ با چارجر غیر اصلی، ضربه، آب‌خوردگی و باز کردن بتری گرانتی را باطل می‌کند.",
    ),
    ("session_timeout_minutes", "15"),
    ("currency_label", "افغانی"),
];

pub fn get_setting(conn: &Connection, key: &str) -> ApiResult<Option<String>> {
    let v: Option<Option<String>> = conn
        .query_row("SELECT value FROM settings WHERE id = ?1 AND deleted = 0", [key], |r| r.get(0))
        .optional()?;
    Ok(v.flatten().or_else(|| DEFAULTS.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())))
}

pub fn put(w: &Writer<'_, '_>, key: &str, value: &str) -> ApiResult<()> {
    let mut m = Map::new();
    m.insert("value".into(), json!(value));
    if db::get_row(w.tx, "settings", key)?.is_some() {
        w.update("settings", key, m)?;
    } else {
        m.insert("id".into(), json!(key));
        w.create("settings", m)?;
    }
    Ok(())
}

pub fn write_defaults(w: &Writer<'_, '_>) -> ApiResult<()> {
    for (k, v) in DEFAULTS {
        if db::get_row(w.tx, "settings", k)?.is_none() {
            put(w, k, v)?;
        }
    }
    Ok(())
}

pub fn get_all(conn: &Connection) -> ApiResult<Value> {
    let mut out = Map::new();
    for (k, v) in DEFAULTS {
        out.insert(k.to_string(), json!(v));
    }
    for row in db::query_json(conn, "SELECT id, value FROM settings WHERE deleted = 0", &[], None)? {
        if let (Some(k), v) = (row["id"].as_str(), row["value"].clone()) {
            out.insert(k.to_string(), if v.is_null() { json!("") } else { v });
        }
    }
    Ok(Value::Object(out))
}

pub fn save(api: &Api, conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SettingsManage)?;
    let values = params
        .get("values")
        .and_then(Value::as_object)
        .ok_or_else(|| ApiError::bad_request("values الزامی است"))?;
    if let Some(t) = values.get("session_timeout_minutes") {
        let ok = t.as_str().and_then(|s| s.parse::<u64>().ok()).is_some_and(|m| (1..=480).contains(&m));
        if !ok {
            return Err(ApiError::validation("session_timeout_minutes", "زمان خروج خودکار باید بین ۱ تا ۴۸۰ دقیقه باشد"));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    for (k, v) in values {
        if !DEFAULTS.iter().any(|(dk, _)| dk == k) {
            return Err(ApiError::validation(k.clone(), "تنظیم ناشناخته"));
        }
        let s = v.as_str().ok_or_else(|| ApiError::validation(k.clone(), "مقدار باید متن باشد"))?;
        put(&w, k, s)?;
    }
    w.audit("settings.updated", "settings", "", json!({ "keys": values.keys().collect::<Vec<_>>() }))?;
    tx.commit()?;
    api.apply_session_timeout(conn)?;
    get_all(conn)
}
