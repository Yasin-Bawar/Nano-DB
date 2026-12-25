//! Invoices.
//!
//! One invoice row is one complete sale: the buyer, the electric motorcycle,
//! the battery that went with it, the money taken, and the warranty and free
//! tune-up (آچارکشی) windows that start the moment it is saved. The goods are
//! typed onto the invoice, so nothing is picked out of a stock list.
//!
//! An invoice follows the machine, not the buyer. `customer_id` stays the
//! original buyer forever; `current_owner_id` moves with every ownership
//! transfer, and `ownership_transfers` keeps the whole chain.

use nano_shared::Permission;
use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, settings, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{add_months, like_pattern, normalize_text, today};
use crate::writer::Writer;

/// Fields the user interface may set. Everything else on an invoice — the
/// number, the dates, the owner, the status — is decided here.
const FIELDS: &[&str] = &[
    "sale_date",
    "amount",
    "amount_usd",
    "exchange_rate",
    "notes",
    "mc_brand",
    "mc_model",
    "mc_color",
    "mc_chassis_no",
    "mc_motor_no",
    "mc_motor_power_w",
    "nfc_uid",
    "nfc_uid2",
    "mc_notes",
    "bat_brand",
    "bat_model",
    "bat_serial",
    "bat_chemistry",
    "bat_voltage",
    "bat_capacity_ah",
    "bat_count",
    "bat_warranty_months",
    "bat_notes",
    "free_service_months",
    "free_service_visits",
];

/// Identifiers are stored upper-cased so a lookup never depends on how the
/// clerk typed them.
const UPPER_FIELDS: &[&str] = &["mc_chassis_no", "mc_motor_no", "bat_serial"];

const VISIT_FIELDS: &[&str] = &["visit_date", "work_done", "charge", "technician", "notes"];

// ---------------------------------------------------------------- list / read

/// Columns every invoice view returns, including the joined owner names and the
/// derived warranty and free-service state. `?1` is today's date.
const SELECT_SQL: &str = "
SELECT i.id, i.invoice_no, i.sale_date, i.amount, i.amount_usd, i.exchange_rate,
       i.status, i.void_reason, i.notes,
       i.sync_state, i.created_at, i.updated_at, i.customer_id, i.current_owner_id, i.seller_id,
       i.mc_brand, i.mc_model, i.mc_color, i.mc_chassis_no, i.mc_motor_no,
       i.mc_motor_power_w, i.nfc_uid, i.nfc_uid2, i.mc_notes,
       i.bat_brand, i.bat_model, i.bat_serial, i.bat_chemistry, i.bat_voltage, i.bat_capacity_ah,
       i.bat_count, i.bat_warranty_months, i.bat_warranty_end, i.bat_notes,
       i.free_service_months, i.free_service_visits, i.free_service_end,
       b.full_name AS buyer_name, b.phone AS buyer_phone,
       o.full_name AS owner_name, o.phone AS owner_phone, o.national_id AS owner_national_id,
       u.full_name AS seller_name,
       (i.current_owner_id <> i.customer_id) AS is_transferred,
       coalesce((SELECT count(*) FROM ownership_transfers t WHERE t.invoice_id = i.id AND t.deleted = 0), 0) AS transfer_count,
       coalesce((SELECT count(*) FROM free_service_visits v
                 WHERE v.invoice_id = i.id AND v.is_free = 1 AND v.deleted = 0), 0) AS free_used,
       CASE WHEN i.bat_warranty_end IS NULL THEN 'none'
            WHEN i.bat_warranty_end < ?1 THEN 'expired' ELSE 'active' END AS bat_warranty_state
FROM invoices i
LEFT JOIN customers b ON b.id = i.customer_id
LEFT JOIN customers o ON o.id = i.current_owner_id
LEFT JOIN users u ON u.id = i.seller_id";

/// Derive the free tune-up state, which depends on both the window and how many
/// visits have been used. Done here rather than in SQL so the rule lives in one
/// place next to `add_visit`.
fn add_free_state(row: &mut Value, today: &str) {
    let allowed = row["free_service_visits"].as_i64().unwrap_or(0);
    let used = row["free_used"].as_i64().unwrap_or(0);
    let remaining = (allowed - used).max(0);
    let end = row["free_service_end"].as_str().unwrap_or("");
    let state = if allowed == 0 || end.is_empty() {
        "none"
    } else if end < today {
        "expired"
    } else if remaining == 0 {
        "used_up"
    } else {
        "available"
    };
    row["free_remaining"] = json!(remaining);
    row["free_service_state"] = json!(state);
}

#[derive(Deserialize)]
struct Filters {
    #[serde(flatten)]
    list: ListParams,
    #[serde(default)]
    chassis_no: Option<String>,
    #[serde(default)]
    bat_serial: Option<String>,
    #[serde(default)]
    mc_brand: Option<String>,
    /// `active` or `expired`: the battery warranty.
    #[serde(default)]
    warranty_state: Option<String>,
    /// `available`, `expired` or `used_up`.
    #[serde(default)]
    free_service_state: Option<String>,
    /// `yes` or `no`.
    #[serde(default)]
    transferred: Option<String>,
    #[serde(default)]
    customer_id: Option<String>,
}

fn trimmed(o: &Option<String>) -> Option<String> {
    o.as_deref().map(normalize_text).filter(|s| !s.is_empty())
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesView)?;
    let f: Filters = p(params)?;
    let a = &f.list;
    let now = today();

    // ?1 is today (used by the derived columns), the rest are appended as we go.
    let mut args: Vec<SqlValue> = vec![now.clone().into()];
    let mut where_sql = String::from("i.deleted = 0");
    let next = |args: &mut Vec<SqlValue>, v: SqlValue| {
        args.push(v);
        args.len()
    };

    let q = a.q();
    if q != "%%" {
        let n = next(&mut args, q.into());
        // A card reader types the number with whatever separators its firmware
        // uses, and the stored one has none, so the typed text is stripped to
        // match it. The filter bar then finds a card as readily as it finds a
        // plate, and the clerk does not have to know which box to use.
        let c = next(&mut args, card_like(a.q_raw()).into());
        where_sql.push_str(&format!(
            " AND (i.invoice_no LIKE ?{n} ESCAPE '\\'
              OR coalesce(i.mc_chassis_no,'') LIKE ?{n} ESCAPE '\\' OR coalesce(i.mc_motor_no,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(i.bat_serial,'') LIKE ?{n} ESCAPE '\\' OR coalesce(i.mc_brand,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(i.mc_model,'') LIKE ?{n} ESCAPE '\\' OR coalesce(i.bat_brand,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(b.full_name,'') LIKE ?{n} ESCAPE '\\' OR coalesce(b.phone,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(b.national_id,'') LIKE ?{n} ESCAPE '\\' OR coalesce(o.full_name,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(o.phone,'') LIKE ?{n} ESCAPE '\\' OR coalesce(o.national_id,'') LIKE ?{n} ESCAPE '\\'
              OR (?{c} <> '' AND (upper(coalesce(i.nfc_uid,'')) LIKE ?{c} ESCAPE '\\'
                               OR upper(coalesce(i.nfc_uid2,'')) LIKE ?{c} ESCAPE '\\')))"
        ));
    }

    for (value, column) in [
        (trimmed(&f.chassis_no), "i.mc_chassis_no"),
        (trimmed(&f.bat_serial), "i.bat_serial"),
    ] {
        if let Some(v) = value {
            let n = next(&mut args, like_pattern(&v).into());
            where_sql.push_str(&format!(" AND coalesce({column},'') LIKE ?{n} ESCAPE '\\'"));
        }
    }
    if let Some(brand) = trimmed(&f.mc_brand) {
        let n = next(&mut args, brand.into());
        where_sql.push_str(&format!(" AND i.mc_brand = ?{n}"));
    }
    // Everything this person ever had to do with the machine: he bought it, he
    // owns it now, or it passed through his hands.
    if let Some(id) = trimmed(&f.customer_id) {
        let n = next(&mut args, id.into());
        where_sql.push_str(&format!(
            " AND (i.customer_id = ?{n} OR i.current_owner_id = ?{n}
              OR EXISTS (SELECT 1 FROM ownership_transfers t WHERE t.invoice_id = i.id AND t.deleted = 0
                         AND (t.from_customer_id = ?{n} OR t.to_customer_id = ?{n})))"
        ));
    }
    if let Some(status) = a.status.as_deref().filter(|s| !s.is_empty()) {
        let n = next(&mut args, status.to_string().into());
        where_sql.push_str(&format!(" AND i.status = ?{n}"));
    }
    match f.transferred.as_deref() {
        Some("yes") => where_sql.push_str(" AND i.current_owner_id <> i.customer_id"),
        Some("no") => where_sql.push_str(" AND i.current_owner_id = i.customer_id"),
        _ => {}
    }
    // The guarantee belongs to the battery; the motorcycle has none.
    match f.warranty_state.as_deref() {
        Some("active") => where_sql.push_str(" AND i.bat_warranty_end >= ?1"),
        // A battery that never had a guarantee reports `none`, not `expired`,
        // so it belongs in neither bucket.
        Some("expired") => where_sql.push_str(" AND i.bat_warranty_end IS NOT NULL AND i.bat_warranty_end < ?1"),
        _ => {}
    }
    {
        let from = next(&mut args, a.from().into());
        let to = next(&mut args, a.to().into());
        where_sql.push_str(&format!(" AND i.sale_date BETWEEN ?{from} AND ?{to}"));
    }

    let limit = next(&mut args, a.limit().into());
    let offset = next(&mut args, a.offset().into());
    let sql = format!(
        "{SELECT_SQL} WHERE {where_sql} ORDER BY i.sale_date DESC, i.created_at DESC LIMIT ?{limit} OFFSET ?{offset}"
    );
    let mut rows = db::query_json(conn, &sql, &args, None)?;
    for r in rows.iter_mut() {
        add_free_state(r, &now);
    }
    // The free-service state mixes a date with a visit count, so it is filtered
    // after the derived columns exist rather than duplicated in SQL.
    if let Some(want) = f.free_service_state.as_deref().filter(|s| !s.is_empty()) {
        rows.retain(|r| r["free_service_state"] == json!(want));
    }

    let total = db::scalar_i64(
        conn,
        &format!(
            "SELECT count(*) FROM invoices i
             LEFT JOIN customers b ON b.id = i.customer_id
             LEFT JOIN customers o ON o.id = i.current_owner_id WHERE {where_sql}"
        ),
        &args[..args.len() - 2],
    )?;
    let done = || rows.iter().filter(|r| r["status"] == json!("completed"));
    let sum: i64 = done().filter_map(|r| r["amount"].as_i64()).sum();
    let sum_usd: f64 = done().filter_map(|r| r["amount_usd"].as_f64()).sum();
    Ok(json!({ "rows": rows, "total": total, "amount_sum": sum, "amount_usd_sum": sum_usd }))
}

fn load(conn: &Connection, id: &str, now: &str) -> ApiResult<Value> {
    let sql = format!("{SELECT_SQL} WHERE i.id = ?2 AND i.deleted = 0");
    let mut row = db::query_one(conn, &sql, &[now.to_string().into(), id.to_string().into()], None)?
        .ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    add_free_state(&mut row, now);
    Ok(row)
}

/// A customer with the metadata of the images attached to him.
fn customer_with_media(conn: &Connection, id: Option<&str>) -> ApiResult<Value> {
    let Some(id) = id else { return Ok(Value::Null) };
    let Some(mut c) = db::query_one(
        conn,
        "SELECT * FROM customers WHERE id = ?1 AND deleted = 0",
        &[id.to_string().into()],
        nano_shared::entity("customers"),
    )?
    else {
        return Ok(Value::Null);
    };
    c["attachments"] = json!(super::attachments::list_for(conn, "customers", id)?);
    Ok(c)
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesView)?;
    let IdParam { id } = p(params)?;
    let now = today();
    let invoice = load(conn, &id, &now)?;
    let idv: Vec<SqlValue> = vec![id.clone().into()];

    let transfers = db::query_json(
        conn,
        "SELECT t.id, t.transfer_date, t.note, t.from_customer_id, t.to_customer_id, t.created_at,
                f.full_name AS from_name, f.phone AS from_phone,
                u.full_name AS to_name, u.phone AS to_phone, u.national_id AS to_national_id
         FROM ownership_transfers t
         LEFT JOIN customers f ON f.id = t.from_customer_id
         LEFT JOIN customers u ON u.id = t.to_customer_id
         WHERE t.invoice_id = ?1 AND t.deleted = 0
         ORDER BY t.transfer_date, t.created_at",
        &idv,
        None,
    )?;

    let visits = if ctx.can(Permission::ServiceView) {
        json!(db::query_json(
            conn,
            "SELECT v.id, v.visit_date, v.work_done, v.is_free, v.charge, v.technician, v.notes,
                    v.customer_id, c.full_name AS customer_name
             FROM free_service_visits v LEFT JOIN customers c ON c.id = v.customer_id
             WHERE v.invoice_id = ?1 AND v.deleted = 0
             ORDER BY v.visit_date DESC, v.created_at DESC",
            &idv,
            None,
        )?)
    } else {
        json!([])
    };

    Ok(json!({
        "invoice": invoice,
        "buyer": customer_with_media(conn, invoice["customer_id"].as_str())?,
        "owner": customer_with_media(conn, invoice["current_owner_id"].as_str())?,
        "transfers": transfers,
        "visits": visits,
        "attachments": super::attachments::list_for(conn, "invoices", &id)?,
        "store": settings::get_all(conn, nano_shared::Domain::Sales)?,
    }))
}

/// Counter lookup: one identifier in, the matching invoices out. Used when a
/// customer walks in and the clerk needs to know whether anything is still free.
pub fn lookup(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesView)?;
    #[derive(Deserialize)]
    struct Q {
        q: String,
    }
    let Q { q } = p(params)?;
    let needle = normalize_text(&q);
    if needle.chars().count() < 3 {
        return Err(ApiError::validation("q", "حداقل ۳ حرف یا عدد وارد کنید"));
    }
    let now = today();
    let upper = needle.to_uppercase();
    // A card reader types the uid with whatever separators its firmware uses,
    // and the clerk scans into the same box they would type a plate or a
    // telephone number into. Stripping those here lets one box serve both
    // without the shop having to know which kind of thing they just scanned.
    let card = normalize_card_uid(&needle);
    let sql = format!(
        "{SELECT_SQL} WHERE i.deleted = 0 AND (
            upper(coalesce(i.nfc_uid,'')) = ?4 OR upper(coalesce(i.nfc_uid2,'')) = ?4
            OR upper(coalesce(i.mc_chassis_no,'')) = ?2
            OR upper(coalesce(i.mc_motor_no,'')) = ?2 OR upper(coalesce(i.bat_serial,'')) = ?2
            OR upper(i.invoice_no) = ?2
            OR o.phone = ?3 OR o.phone2 = ?3 OR upper(coalesce(o.national_id,'')) = ?2
            OR b.phone = ?3 OR upper(coalesce(b.national_id,'')) = ?2)
         ORDER BY i.sale_date DESC LIMIT 20"
    );
    // An empty card form would match every factor that has no card at all, so
    // it is replaced by a string no uid can equal.
    let card_param = if card.is_empty() { "\u{0}".to_string() } else { card };
    let mut rows =
        db::query_json(conn, &sql, &[now.clone().into(), upper.into(), needle.into(), card_param.into()], None)?;
    for r in rows.iter_mut() {
        add_free_state(r, &now);
    }
    Ok(json!({ "rows": rows }))
}

// -------------------------------------------------------------- create / edit

/// Stamp the three expiry dates from their month counts. A zero or missing
/// month count means "no window", stored as NULL so the UI can tell the
/// difference between expired and never granted.
/// The sale date for a new or corrected invoice: whatever was asked for, or
/// today when nothing was.
///
/// A sale cannot have happened tomorrow, and a date far enough in the past is
/// a typed year rather than an old invoice, so both are refused here instead
/// of quietly producing warranty windows that already expired or never start.
fn sale_date_from(m: &Map<String, Value>) -> ApiResult<String> {
    let Some(raw) = m.get("sale_date").and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()) else {
        return Ok(today());
    };
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| ApiError::validation("sale_date", "تاریخ فاکتور معتبر نیست"))?;
    // Both bounds compare as text, which is exact for YYYY-MM-DD.
    if raw > today().as_str() {
        return Err(ApiError::validation("sale_date", "تاریخ فاکتور نمی‌تواند در آینده باشد"));
    }
    if raw < "2000-01-01" {
        return Err(ApiError::validation("sale_date", "تاریخ فاکتور خیلی قدیمی است"));
    }
    Ok(raw.to_string())
}

fn apply_windows(m: &mut Map<String, Value>, sale_date: &str) -> ApiResult<()> {
    for (months_key, end_key) in [
        ("bat_warranty_months", "bat_warranty_end"),
        ("free_service_months", "free_service_end"),
    ] {
        let months = m.get(months_key).and_then(Value::as_i64).unwrap_or(0);
        let end = if months > 0 {
            let d = add_months(sale_date, months)
                .ok_or_else(|| ApiError::validation(months_key, "محاسبه تاریخ ختم ممکن نیست"))?;
            json!(d)
        } else {
            Value::Null
        };
        m.insert(end_key.into(), end);
    }
    Ok(())
}

/// A card uid as it comes off a reader, reduced to one spelling.
///
/// The same card is `04 A2 2B 9C`, `04:a2:2b:9c` or `04A22B9C` depending on
/// the reader, the firmware and whether a person retyped it. All of those are
/// the same card and must find the same factor, so separators go and case is
/// settled here, once, before anything is stored or searched.
/// A typed or scanned card as a LIKE pattern, or nothing when too short to be
/// one. Three characters is where `lookup` starts as well: fewer would make
/// every card in the shop a match.
fn card_like(raw: &str) -> String {
    let uid = normalize_card_uid(raw);
    if uid.chars().count() < 3 {
        String::new()
    } else {
        format!("%{uid}%")
    }
}

pub fn normalize_card_uid(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase()
}

fn normalize_card_field(m: &mut Map<String, Value>) {
    for field in CARD_FIELDS {
        if let Some(Value::String(s)) = m.get(*field) {
            let uid = normalize_card_uid(s);
            // Cleared on purpose -- a card that was lost or moved to another
            // machine -- is stored as nothing, not as an empty string, so the
            // uniqueness check and the counter search both skip it.
            m.insert((*field).into(), if uid.is_empty() { Value::Null } else { json!(uid) });
        }
    }
}

fn upper_identifiers(m: &mut Map<String, Value>) {
    for f in UPPER_FIELDS {
        if let Some(Value::String(s)) = m.get(*f) {
            let up = s.to_uppercase();
            m.insert((*f).into(), json!(up));
        }
    }
}

/// The server keeps one completed invoice per chassis number, so the same check
/// runs here: catching it now gives a clear message instead of a sync conflict.
fn chassis_taken(conn: &Connection, chassis: &str, except_id: Option<&str>) -> ApiResult<bool> {
    let n = db::scalar_i64(
        conn,
        "SELECT count(*) FROM invoices WHERE upper(coalesce(mc_chassis_no,'')) = ?1
         AND deleted = 0 AND status = 'completed' AND id <> coalesce(?2, '')",
        &[chassis.to_uppercase().into(), except_id.map(|s| s.to_string()).into()],
    )?;
    Ok(n > 0)
}

/// A card hanging on one motorcycle cannot also hang on another.
///
/// Checked here rather than left to the unique index, because the shop needs
/// to be told which factor already holds the card while the card is still in
/// their hand -- not after a sync rejects the row that evening.
fn card_taken(conn: &Connection, uid: &str, except_id: Option<&str>) -> ApiResult<Option<String>> {
    db::query_json(
        conn,
        "SELECT invoice_no FROM invoices
         WHERE (upper(coalesce(nfc_uid,'')) = ?1 OR upper(coalesce(nfc_uid2,'')) = ?1)
         AND deleted = 0 AND status = 'completed' AND id <> coalesce(?2, '') LIMIT 1",
        &[uid.to_uppercase().into(), except_id.map(|s| s.to_string()).into()],
        None,
    )
    .map(|rows| rows.first().and_then(|r| r["invoice_no"].as_str().map(str::to_string)))
}

/// Both card boxes on a factor. A motorcycle is sold with two cards: one
/// stays on the machine, one goes in the owner's pocket, and either of them
/// must bring this factor up.
const CARD_FIELDS: &[&str] = &["nfc_uid", "nfc_uid2"];

fn card_error(invoice_no: &str) -> ApiError {
    ApiError::validation("nfc_uid", format!("این کارت قبلاً به فاکتور {invoice_no} داده شده است"))
}

fn setting_i64(conn: &Connection, key: &str, fallback: i64) -> i64 {
    settings::get_setting(conn, key)
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(fallback)
}

pub fn create(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesCreate)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    upper_identifiers(&mut m);
    normalize_card_field(&mut m);

    for field in CARD_FIELDS {
        let Some(uid) = m.get(*field).and_then(Value::as_str) else { continue };
        if let Some(other) = card_taken(conn, uid, None)? {
            return Err(card_error(&other));
        }
    }
    if let Some(chassis) = m.get("mc_chassis_no").and_then(Value::as_str) {
        if chassis_taken(conn, chassis, None)? {
            return Err(ApiError::validation(
                "mc_chassis_no",
                "برای این شماره شاسی قبلاً فاکتور صادر شده است",
            ));
        }
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    // The buyer is either an existing customer or a full set of fields typed on
    // the invoice. Both land in the same sync group as the invoice itself.
    let customer_id = match params.get("customer_id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(id) => {
            if db::get_row(&tx, "customers", id)?.is_none() {
                return Err(ApiError::validation("customer_id", "مشتری پیدا نشد"));
            }
            id.to_string()
        }
        None => {
            let c = params
                .get("customer")
                .and_then(Value::as_object)
                .ok_or_else(|| ApiError::validation("customer_id", "معلومات مشتری وارد نشده است"))?;
            ctx.require(Permission::CustomersEdit)?;
            let mut cm = pick(c, super::customers::FIELDS);
            normalize_fields(&mut cm, &[]);
            cm.insert("code".into(), json!(next_doc_no(&tx, "C")?));
            let row = w.create("customers", cm)?;
            row["id"].as_str().unwrap_or_default().to_string()
        }
    };

    // Normally the sale date is today — an invoice records what happened at the
    // counter. A date may still be given, so a shop can enter the paper
    // invoices it wrote before it had this program. Every warranty and
    // free-service window is then measured from that date, not from today, so
    // a back-dated invoice arrives with the time it has actually used up.
    let sale_date = sale_date_from(&m)?;
    m.remove("sale_date");
    if !m.contains_key("free_service_months") {
        m.insert("free_service_months".into(), json!(setting_i64(conn, "free_service_months", 12)));
    }
    if !m.contains_key("free_service_visits") {
        m.insert("free_service_visits".into(), json!(setting_i64(conn, "free_service_visits", 3)));
    }
    if !m.contains_key("amount") {
        m.insert("amount".into(), json!(0));
    }
    m.insert("invoice_no".into(), json!(next_doc_no(&tx, "INV")?));
    m.insert("customer_id".into(), json!(customer_id));
    m.insert("current_owner_id".into(), json!(customer_id));
    m.insert("sale_date".into(), json!(sale_date));
    m.insert("status".into(), json!("completed"));
    m.insert("seller_id".into(), json!(ctx.user_id));
    apply_windows(&mut m, &sale_date)?;

    let row = w.create("invoices", m)?;
    let id = row["id"].as_str().unwrap_or_default().to_string();
    w.audit(
        "invoices.created",
        "invoices",
        &id,
        json!({ "invoice_no": row["invoice_no"], "amount": row["amount"], "chassis": row["mc_chassis_no"] }),
    )?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": id }))
}

pub fn update(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesCreate)?;
    let input = row_param(&params)?;
    let id = input
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("شناسه فاکتور الزامی است"))?
        .to_string();
    let existing = db::get_row(conn, "invoices", &id)?.ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    if existing.get("status").and_then(Value::as_str) == Some("voided") {
        return Err(ApiError::business("فاکتور باطل شده قابل ویرایش نیست"));
    }

    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    upper_identifiers(&mut m);
    normalize_card_field(&mut m);
    for field in CARD_FIELDS {
        let Some(uid) = m.get(*field).and_then(Value::as_str) else { continue };
        if let Some(other) = card_taken(conn, uid, Some(&id))? {
            return Err(card_error(&other));
        }
    }
    if let Some(chassis) = m.get("mc_chassis_no").and_then(Value::as_str) {
        if chassis_taken(conn, chassis, Some(&id))? {
            return Err(ApiError::validation(
                "mc_chassis_no",
                "برای این شماره شاسی قبلاً فاکتور صادر شده است",
            ));
        }
    }

    // Changing a warranty or free-service length moves its expiry date with it,
    // always measured from the original sale.
    let sale_date = match m.contains_key("sale_date") {
        true => {
            let d = sale_date_from(&m)?;
            m.insert("sale_date".into(), json!(d));
            d
        }
        false => existing.get("sale_date").and_then(Value::as_str).unwrap_or_default().to_string(),
    };
    let mut windows = m.clone();
    for key in ["bat_warranty_months", "free_service_months"] {
        if !windows.contains_key(key) {
            windows.insert(key.into(), existing.get(key).cloned().unwrap_or(Value::Null));
        }
    }
    apply_windows(&mut windows, &sale_date)?;
    for key in ["bat_warranty_end", "free_service_end"] {
        m.insert(key.into(), windows[key].clone());
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = w.update("invoices", &id, m)?;
    w.audit("invoices.updated", "invoices", &id, json!({ "invoice_no": row["invoice_no"] }))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": id }))
}

pub fn void(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesVoid)?;
    #[derive(Deserialize)]
    struct Input {
        id: String,
        reason: String,
    }
    let Input { id, reason } = p(params)?;
    let reason = normalize_text(&reason);
    if reason.is_empty() {
        return Err(ApiError::validation("reason", "دلیل ابطال الزامی است"));
    }
    let existing = db::get_row(conn, "invoices", &id)?.ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    if existing.get("status").and_then(Value::as_str) != Some("completed") {
        return Err(ApiError::business("این فاکتور قبلاً باطل شده است"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("status".into(), json!("voided"));
    m.insert("void_reason".into(), json!(reason));
    w.update("invoices", &id, m)?;
    w.audit("invoices.voided", "invoices", &id, json!({ "reason": reason }))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": id }))
}

// ------------------------------------------------------------------- transfer

#[derive(Deserialize)]
struct TransferInput {
    invoice_id: String,
    #[serde(default)]
    to_customer_id: Option<String>,
    #[serde(default)]
    customer: Option<Value>,
    #[serde(default)]
    transfer_date: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// Hand the motorcycle to a new owner. The warranty and free-service windows
/// belong to the machine, so their dates are left exactly as they are.
pub fn transfer(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::SalesCreate)?;
    let a: TransferInput = p(params)?;
    let invoice =
        db::get_row(conn, "invoices", &a.invoice_id)?.ok_or_else(|| ApiError::not_found("فاکتور پیدا نشد"))?;
    if invoice.get("status").and_then(Value::as_str) != Some("completed") {
        return Err(ApiError::business("فاکتور باطل شده قابل انتقال نیست"));
    }
    let from = invoice
        .get("current_owner_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::business("مالک فعلی این فاکتور مشخص نیست"))?
        .to_string();
    let sale_date = invoice.get("sale_date").and_then(Value::as_str).unwrap_or_default().to_string();

    let date = a.transfer_date.as_deref().map(normalize_text).filter(|s| !s.is_empty()).unwrap_or_else(today);
    if date < sale_date {
        return Err(ApiError::validation("transfer_date", "تاریخ انتقال نمی‌تواند قبل از تاریخ فروش باشد"));
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    let to = match a.to_customer_id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            if db::get_row(&tx, "customers", id)?.is_none() {
                return Err(ApiError::validation("to_customer_id", "مالک جدید پیدا نشد"));
            }
            id.to_string()
        }
        None => {
            let c = a
                .customer
                .as_ref()
                .and_then(Value::as_object)
                .ok_or_else(|| ApiError::validation("to_customer_id", "معلومات مالک جدید وارد نشده است"))?;
            ctx.require(Permission::CustomersEdit)?;
            let mut cm = pick(c, super::customers::FIELDS);
            normalize_fields(&mut cm, &[]);
            cm.insert("code".into(), json!(next_doc_no(&tx, "C")?));
            let row = w.create("customers", cm)?;
            row["id"].as_str().unwrap_or_default().to_string()
        }
    };
    if to == from {
        return Err(ApiError::validation("to_customer_id", "این شخص همین حالا مالک این موترسایکل است"));
    }

    let mut t = Map::new();
    t.insert("invoice_id".into(), json!(a.invoice_id));
    t.insert("from_customer_id".into(), json!(from));
    t.insert("to_customer_id".into(), json!(to));
    t.insert("transfer_date".into(), json!(date));
    t.insert("note".into(), json!(a.note.as_deref().map(normalize_text).filter(|s| !s.is_empty())));
    w.create("ownership_transfers", t)?;

    let mut patch = Map::new();
    patch.insert("current_owner_id".into(), json!(to));
    w.update("invoices", &a.invoice_id, patch)?;

    w.audit(
        "invoices.ownership_transferred",
        "invoices",
        &a.invoice_id,
        json!({ "from": from, "to": to, "date": date }),
    )?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": a.invoice_id }))
}

// ------------------------------------------------- free tune-up (آچارکشی) log

#[derive(Deserialize)]
struct VisitInput {
    invoice_id: String,
    #[serde(default)]
    visit_date: Option<String>,
    #[serde(default)]
    work_done: Option<String>,
    #[serde(default = "yes")]
    is_free: bool,
    #[serde(default)]
    charge: i64,
    #[serde(default)]
    technician: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

fn yes() -> bool {
    true
}

pub fn add_visit(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceEdit)?;
    let a: VisitInput = p(params)?;
    let now = today();
    let invoice = load(conn, &a.invoice_id, &now)?;
    if invoice["status"] != json!("completed") {
        return Err(ApiError::business("برای فاکتور باطل شده مراجعه ثبت نمی‌شود"));
    }
    let date = a.visit_date.as_deref().map(normalize_text).filter(|s| !s.is_empty()).unwrap_or_else(|| now.clone());

    // A free visit has to fit inside the window and inside the visit count; a
    // paid visit is always allowed, which is how an expired bike gets serviced.
    if a.is_free {
        let end = invoice["free_service_end"].as_str().unwrap_or_default();
        if end.is_empty() {
            return Err(ApiError::business("این فاکتور آچارکشی رایگان ندارد"));
        }
        if date.as_str() > end {
            return Err(ApiError::business("مهلت آچارکشی رایگان این فاکتور ختم شده است"));
        }
        if invoice["free_remaining"].as_i64().unwrap_or(0) <= 0 {
            return Err(ApiError::business("مراجعه‌های رایگان این فاکتور تمام شده است"));
        }
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("invoice_id".into(), json!(a.invoice_id));
    // The visit is credited to whoever owns the machine today.
    m.insert("customer_id".into(), invoice["current_owner_id"].clone());
    m.insert("visit_date".into(), json!(date));
    m.insert("work_done".into(), json!(a.work_done.as_deref().map(crate::util::normalize_chars).filter(|s| !s.is_empty())));
    m.insert("is_free".into(), json!(a.is_free));
    m.insert("charge".into(), json!(if a.is_free { 0 } else { a.charge.max(0) }));
    m.insert("technician".into(), json!(a.technician.as_deref().map(normalize_text).filter(|s| !s.is_empty())));
    m.insert("notes".into(), json!(a.notes.as_deref().map(crate::util::normalize_chars).filter(|s| !s.is_empty())));
    let row = w.create("free_service_visits", m)?;
    w.audit(
        "invoices.visit_added",
        "free_service_visits",
        row["id"].as_str().unwrap_or_default(),
        json!({ "invoice_no": invoice["invoice_no"], "is_free": a.is_free }),
    )?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": a.invoice_id }))
}

pub fn update_visit(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceEdit)?;
    let input = row_param(&params)?;
    let id = input
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("شناسه مراجعه الزامی است"))?
        .to_string();
    let existing =
        db::get_row(conn, "free_service_visits", &id)?.ok_or_else(|| ApiError::not_found("مراجعه پیدا نشد"))?;
    let invoice_id = existing.get("invoice_id").and_then(Value::as_str).unwrap_or_default().to_string();

    let mut m = pick(&input, VISIT_FIELDS);
    normalize_fields(&mut m, &[]);
    // Whether a visit was free is decided when it is recorded, not afterwards.
    if existing.get("is_free").and_then(Value::as_bool) == Some(true) {
        m.insert("charge".into(), json!(0));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.update("free_service_visits", &id, m)?;
    w.audit("invoices.visit_updated", "free_service_visits", &id, json!({}))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": invoice_id }))
}

pub fn delete_visit(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::ServiceEdit)?;
    let IdParam { id } = p(params)?;
    let existing =
        db::get_row(conn, "free_service_visits", &id)?.ok_or_else(|| ApiError::not_found("مراجعه پیدا نشد"))?;
    let invoice_id = existing.get("invoice_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("free_service_visits", &id)?;
    w.audit("invoices.visit_deleted", "free_service_visits", &id, json!({}))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": invoice_id }))
}
