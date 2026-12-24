//! Store settings (synchronized between computers).

use nano_shared::Permission;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use super::Api;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

/// Settings both applications have.
pub const SHARED_DEFAULTS: &[(&str, &str)] = &[
    ("store_name", "NANO"),
    ("store_phone", ""),
    ("store_address", ""),
    ("session_timeout_minutes", "15"),
    // Which card reader this computer uses, by the name Windows gives it.
    // Empty means "the only one attached", which is every shop with one
    // reader -- the setting exists for the counter that has two.
    ("nfc_reader", ""),
    ("currency_label", "افغانی"),
];

/// Settings only NANO Parts Manager has.
pub const STOCK_DEFAULTS: &[(&str, &str)] = &[
    // Printed at the bottom of the slip the worker signs when he carries parts
    // from the store house to the shop.
    ("dispatch_note_footer", "جنس‌های فوق را تحویل گرفتم."),
];

/// Settings only NANO Sales has.
pub const SALES_DEFAULTS: &[(&str, &str)] = &[
    (
        "warranty_terms_motorcycle",
        "گرانتی شامل نقص فنی موتور، کنترولر و شاسی در شرایط استفاده عادی می‌باشد. آسیب ناشی از تصادف، آب، استفاده نادرست یا باز کردن توسط اشخاص غیرمجاز شامل گرانتی نمی‌شود.",
    ),
    (
        "warranty_terms_battery",
        "گرانتی باتری شامل نقص تولید و کاهش غیرعادی ظرفیت می‌باشد. شارژ با چارجر غیر اصلی، ضربه، آب‌خوردگی و باز کردن باتری گرانتی را باطل می‌کند.",
    ),
    (
        "free_service_terms",
        "آچارکشی رایگان شامل تنظیم بندها، ترمز، زنجیر و بررسی عمومی می‌باشد. تبدیل پرزه و ترمیم خرابی شامل آن نمی‌شود.",
    ),
    // How long the free tune-ups last and how many visits they cover. Used as
    // the default on a new invoice, where the clerk may still change them.
    ("free_service_months", "12"),
    ("free_service_visits", "3"),
];

/// The settings one application recognizes: the shared ones plus its own.
/// `settings` is a shared entity, so without this filter the warehouse would
/// store — and synchronize — the warranty wording it has no screen for.
pub fn defaults(app: nano_shared::Domain) -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    // Two slices rather than one, so a build serving everything recognizes both
    // lists. Keys are unique across all three (a unit test enforces it), so
    // chaining them cannot shadow a setting.
    let (sales, stock) = match app {
        nano_shared::Domain::Stock => (&[][..], STOCK_DEFAULTS),
        nano_shared::Domain::Sales => (SALES_DEFAULTS, &[][..]),
        nano_shared::Domain::All => (SALES_DEFAULTS, STOCK_DEFAULTS),
        nano_shared::Domain::Shared => (&[][..], &[][..]),
    };
    SHARED_DEFAULTS.iter().chain(sales.iter()).chain(stock.iter())
}

/// One key, looked up across every application's defaults. Keys are unique
/// across the three lists (a unit test enforces it), so a name is enough — the
/// caller does not have to know which application owns the setting.
pub fn get_setting(conn: &Connection, key: &str) -> ApiResult<Option<String>> {
    let v: Option<Option<String>> = conn
        .query_row("SELECT value FROM settings WHERE id = ?1 AND deleted = 0", [key], |r| r.get(0))
        .optional()?;
    let fallback = || {
        SHARED_DEFAULTS
            .iter()
            .chain(SALES_DEFAULTS)
            .chain(STOCK_DEFAULTS)
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.to_string())
    };
    Ok(v.flatten().or_else(fallback))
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

pub fn write_defaults(w: &Writer<'_, '_>, app: nano_shared::Domain) -> ApiResult<()> {
    for (k, v) in defaults(app) {
        if db::get_row(w.tx, "settings", k)?.is_none() {
            put(w, k, v)?;
        }
    }
    Ok(())
}

pub fn get_all(conn: &Connection, app: nano_shared::Domain) -> ApiResult<Value> {
    let mut out = Map::new();
    for (k, v) in defaults(app) {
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
    // These two become invoice columns, so they are checked against the same
    // ranges `validate_row` enforces there.
    for (key, max, label) in [
        ("free_service_months", 120, "مدت آچارکشی رایگان"),
        ("free_service_visits", 50, "تعداد مراجعه رایگان"),
    ] {
        if let Some(v) = values.get(key) {
            let ok = v.as_str().and_then(|s| s.trim().parse::<i64>().ok()).is_some_and(|n| (0..=max).contains(&n));
            if !ok {
                return Err(ApiError::validation(key, format!("{label} باید عددی بین ۰ و {max} باشد")));
            }
        }
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    for (k, v) in values {
        // A setting the other application owns is as unknown as one that does
        // not exist: this application has no screen for it.
        if !defaults(api.domain).any(|(dk, _)| dk == k) {
            return Err(ApiError::validation(k.clone(), "تنظیم ناشناخته"));
        }
        let s = v.as_str().ok_or_else(|| ApiError::validation(k.clone(), "مقدار باید متن باشد"))?;
        put(&w, k, s)?;
    }
    w.audit("settings.updated", "settings", "", json!({ "keys": values.keys().collect::<Vec<_>>() }))?;
    tx.commit()?;
    api.apply_session_timeout(conn)?;
    get_all(conn, api.domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `get_setting` resolves a default by name alone, so a key must not appear
    /// in two applications' lists with different values.
    #[test]
    fn setting_keys_are_unique_across_applications() {
        let mut seen = std::collections::HashSet::new();
        for (k, _) in SHARED_DEFAULTS.iter().chain(SALES_DEFAULTS).chain(STOCK_DEFAULTS) {
            assert!(seen.insert(*k), "setting `{k}` is declared twice");
        }
    }

    #[test]
    fn each_application_gets_the_shared_settings_and_only_its_own() {
        let keys = |app| defaults(app).map(|(k, _)| *k).collect::<Vec<_>>();
        let stock = keys(nano_shared::Domain::Stock);
        let sales = keys(nano_shared::Domain::Sales);

        assert!(stock.contains(&"store_name") && sales.contains(&"store_name"));
        assert!(stock.contains(&"dispatch_note_footer"));
        assert!(!stock.contains(&"warranty_terms_battery"));
        assert!(sales.contains(&"warranty_terms_battery"));
        assert!(!sales.contains(&"dispatch_note_footer"));
    }
}
