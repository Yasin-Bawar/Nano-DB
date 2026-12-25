//! Record validation shared by the desktop application and the server.
//!
//! Rows travel as JSON objects keyed by column name. `validate_row` checks the
//! business rules of a single row; cross-row rules (for example "a free
//! tune-up visit is still available") are enforced by the local repository and
//! again by the server inside its transaction.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::entities::{entity, ColKind, EntityDef};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{field}: {message}")]
pub struct ValidationError {
    pub field: String,
    /// Human readable message in Dari/Persian, shown directly in the UI.
    pub message: String,
}

impl ValidationError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

pub const BATTERY_CHEMISTRIES: &[&str] = &["lithium_ion", "lifepo4", "lead_acid", "graphene", "other"];
pub const INVOICE_STATUSES: &[&str] = &["completed", "voided"];
pub const ATTACHMENT_OWNERS: &[&str] = &["customers", "invoices", "parts"];
pub const ATTACHMENT_KINDS: &[&str] = &[
    "customer_photo",
    "customer_id_card",
    "invoice_paper",
    "customer_fingerprint",
    // NANO Parts Manager: the photograph of the part on the shelf.
    "part_photo",
];

/// How a part is counted. `pack_qty` converts a pack to pieces.
pub const PART_UNITS: &[&str] = &["piece", "pack", "set", "pair", "meter", "litre", "kg"];

/// A place stock can sit. Three exist from set-up: the main store house, the
/// assembly store the workers build from, and the shop.
pub const LOCATION_KINDS: &[&str] = &["warehouse", "assembly", "shop"];

/// What a catalog row is. A finished motorcycle is stock the store house
/// holds, so it lives in the same catalog as the parts and inherits the whole
/// ledger rather than needing a second one.
pub const ITEM_KINDS: &[&str] = &["part", "motorcycle"];

/// What a part is for. The two parts screens are two views of this column.
pub const PART_PURPOSES: &[&str] = &["assembly", "shop", "both"];

/// A request to send goods to the shop waits for the owner's decision.
pub const REQUEST_STATUSES: &[&str] = &["pending", "approved", "rejected", "posted"];

/// How much of a purchase order has arrived.
pub const PURCHASE_STATUSES: &[&str] = &["draft", "open", "partial", "closed", "cancelled"];

/// An inventory count is written down, then posted, and then immutable.
pub const COUNT_STATUSES: &[&str] = &["open", "posted", "cancelled"];

/// Why stock moved. Every stock document is one of these.
pub const DOC_KINDS: &[&str] = &[
    // Goods arrived from a supplier.
    "receipt",
    // A shop worker carried parts from the store house to the shop.
    "dispatch",
    // The shop sent parts back: unsold, wrong part, or damaged.
    "return_to_warehouse",
    // Goods went back to the supplier.
    "purchase_return",
    // The store keeper corrected a figure, with a reason.
    "adjustment",
    "damage",
    "loss",
    // The correction a posted inventory count produced.
    "count",
    // Between two store houses.
    "transfer",
    // What was on the shelves the day the application was first used.
    "opening",
    // A day's assembly: parts out of the assembly store, finished
    // motorcycles into the store house.
    "production",
    // A part sold to a customer over the counter.
    "sale",
];
/// Which of a part's two prices a customer is asked.
pub const PRICE_MODES: &[&str] = &["retail", "wholesale"];

/// What kind of buyer a customer is. Decides which price the sale screen
/// offers; the clerk may still change the figure on the line.
pub const CUSTOMER_KINDS: &[&str] = &["retail", "wholesale"];

/// How money changed hands. `credit` means it did not: the amount is owed and
/// settles later through a `payments` row.
pub const PAYMENT_METHODS: &[&str] = &["cash", "bank", "hawala", "credit"];

/// A payment settling a customer's account (`in`) or a supplier's (`out`).
pub const PAYMENT_DIRECTIONS: &[&str] = &["in", "out"];

/// Who a payment is with.
pub const PAYMENT_PARTIES: &[&str] = &["customer", "supplier"];

/// What the money was spent on. `other` carries a note.
pub const EXPENSE_CATEGORIES: &[&str] =
    &["rent", "power", "wages", "transport", "repairs", "tools", "tax", "marketing", "other"];

pub const ATTACHMENT_MIMES: &[&str] = &["image/jpeg", "image/png"];
/// `warehouse` belongs to NANO Parts Manager. Each application's PostgreSQL
/// `users.role` check constraint narrows this list to the roles that make sense
/// there, so a warehouse account pushed at the sales server is refused.
/// Built from `Role::ALL` rather than typed out again: the two lists had
/// already drifted, and a user holding a role the program offered was being
/// refused by the very check meant to catch nonsense.
pub fn roles() -> Vec<&'static str> {
    crate::permissions::Role::ALL.iter().map(|r| r.as_str()).collect()
}
pub const REPAIR_KINDS: &[&str] = &["battery", "motorcycle"];
/// `received` → `in_progress` → `fixed` (or `not_fixable`) → `delivered`.
pub const REPAIR_STATUSES: &[&str] = &["received", "in_progress", "fixed", "not_fixable", "delivered"];

/// Largest base64 payload accepted for one attachment (about 500 KB of image
/// data). Images travel inside sync groups, so they stay small on purpose.
pub const MAX_ATTACHMENT_BASE64: usize = 700_000;

/// Maximum amount accepted for any money field (1 billion AFN).
pub const MAX_MONEY: i64 = 1_000_000_000;

struct V<'a> {
    row: &'a Map<String, Value>,
}

impl<'a> V<'a> {
    fn str(&self, f: &str) -> Option<&'a str> {
        self.row.get(f).and_then(Value::as_str)
    }

    fn int(&self, f: &str) -> Option<i64> {
        self.row.get(f).and_then(Value::as_i64)
    }

    fn required(&self, f: &str, label: &str, max: usize) -> Result<(), ValidationError> {
        match self.str(f).map(str::trim) {
            Some(s) if !s.is_empty() => self.max_len(f, label, max),
            _ => Err(ValidationError::new(f, format!("{label} الزامی است"))),
        }
    }

    fn max_len(&self, f: &str, label: &str, max: usize) -> Result<(), ValidationError> {
        if let Some(s) = self.str(f) {
            if s.chars().count() > max {
                return Err(ValidationError::new(f, format!("{label} نباید بیشتر از {max} حرف باشد")));
            }
        }
        Ok(())
    }

    fn one_of(&self, f: &str, label: &str, allowed: &[&str]) -> Result<(), ValidationError> {
        match self.str(f) {
            Some(s) if allowed.contains(&s) => Ok(()),
            _ => Err(ValidationError::new(f, format!("{label} معتبر نیست"))),
        }
    }

    /// Like `one_of`, but an absent or null field is accepted.
    ///
    /// Needed wherever a column was added after rows already existed: a row
    /// pushed from a computer that has not been updated yet has no value for
    /// it, and refusing that row would block the whole sync group rather than
    /// quietly taking the default.
    fn one_of_opt(&self, f: &str, label: &str, allowed: &[&str]) -> Result<(), ValidationError> {
        match self.row.get(f) {
            None | Some(Value::Null) => Ok(()),
            Some(Value::String(s)) if s.is_empty() => Ok(()),
            _ => self.one_of(f, label, allowed),
        }
    }

    fn money(&self, f: &str, label: &str, required: bool) -> Result<(), ValidationError> {
        match self.row.get(f) {
            None | Some(Value::Null) if !required => Ok(()),
            _ => match self.int(f) {
                Some(n) if (0..=MAX_MONEY).contains(&n) => Ok(()),
                Some(_) => Err(ValidationError::new(f, format!("{label} باید عدد مثبت و معقول باشد"))),
                None => Err(ValidationError::new(f, format!("{label} الزامی است"))),
            },
        }
    }

    /// Optional integer that must fall inside an inclusive range when present.
    fn int_range(&self, f: &str, label: &str, lo: i64, hi: i64) -> Result<(), ValidationError> {
        match self.row.get(f) {
            None | Some(Value::Null) => Ok(()),
            _ => match self.int(f) {
                Some(n) if (lo..=hi).contains(&n) => Ok(()),
                _ => Err(ValidationError::new(f, format!("{label} معتبر نیست"))),
            },
        }
    }

    fn date(&self, f: &str, label: &str, required: bool) -> Result<(), ValidationError> {
        match self.row.get(f) {
            None | Some(Value::Null) if !required => Ok(()),
            Some(Value::String(s)) if is_valid_date(s) => Ok(()),
            _ => Err(ValidationError::new(f, format!("{label} تاریخ معتبر نیست"))),
        }
    }

    fn uuid(&self, f: &str, label: &str, required: bool) -> Result<(), ValidationError> {
        match self.row.get(f) {
            None | Some(Value::Null) if !required => Ok(()),
            Some(Value::String(s)) if uuid::Uuid::parse_str(s).is_ok() => Ok(()),
            _ => Err(ValidationError::new(f, format!("{label} انتخاب نشده یا معتبر نیست"))),
        }
    }

    fn phone(&self, f: &str, label: &str, required: bool) -> Result<(), ValidationError> {
        match self.str(f).map(str::trim).filter(|s| !s.is_empty()) {
            None if !required => Ok(()),
            None => Err(ValidationError::new(f, format!("{label} الزامی است"))),
            Some(s) => {
                let digits = s.chars().filter(|c| c.is_ascii_digit()).count();
                let ok_chars = s.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c));
                if ok_chars && (7..=15).contains(&digits) {
                    Ok(())
                } else {
                    Err(ValidationError::new(f, format!("{label} معتبر نیست")))
                }
            }
        }
    }
}

pub fn is_valid_date(s: &str) -> bool {
    s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

/// Check that every value has the JSON type its column requires.
fn check_types(def: &EntityDef, row: &Map<String, Value>) -> Result<(), ValidationError> {
    for (key, value) in row {
        let Some(col) = def.column(key) else {
            return Err(ValidationError::new(key.clone(), "فیلد ناشناخته"));
        };
        let ok = match (col.kind, value) {
            (_, Value::Null) => !matches!(col.name, "id" | "version"),
            (ColKind::Text | ColKind::Date | ColKind::Timestamp, Value::String(_)) => true,
            (ColKind::Int, Value::Number(n)) => n.is_i64(),
            (ColKind::Real, Value::Number(_)) => true,
            (ColKind::Bool, Value::Bool(_)) => true,
            _ => false,
        };
        if !ok {
            return Err(ValidationError::new(key.clone(), "نوع داده نادرست است"));
        }
    }
    Ok(())
}

/// Validate a full row of the given entity.
pub fn validate_row(entity_name: &str, row: &Value) -> Result<(), ValidationError> {
    let def = entity(entity_name).ok_or_else(|| ValidationError::new("entity", "نوع رکورد ناشناخته"))?;
    let map = row
        .as_object()
        .ok_or_else(|| ValidationError::new("row", "رکورد باید یک شیء باشد"))?;
    check_types(def, map)?;
    let v = V { row: map };
    if entity_name == "settings" {
        // Settings rows are keyed by a well-known setting name.
        let key = v.str("id").unwrap_or_default();
        if key.is_empty() || key.len() > 64 || !key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err(ValidationError::new("id", "کلید تنظیمات معتبر نیست"));
        }
    } else {
        v.uuid("id", "شناسه", true)?;
    }

    match entity_name {
        "users" => {
            v.required("username", "نام کاربری", 50)?;
            let u = v.str("username").unwrap_or_default();
            if !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') || u.len() < 3 {
                return Err(ValidationError::new(
                    "username",
                    "نام کاربری باید حداقل ۳ حرف انگلیسی، عدد، نقطه یا _ باشد",
                ));
            }
            v.required("full_name", "نام کامل", 120)?;
            v.one_of("role", "نقش", &roles())?;
            v.required("password_hash", "رمز عبور", 512)?;
            if !v.str("password_hash").unwrap_or_default().starts_with("$argon2") {
                return Err(ValidationError::new("password_hash", "رمز عبور باید هش شده باشد"));
            }
            v.phone("phone", "شماره تماس", false)?;
            if let Some(p) = v.str("permissions").filter(|s| !s.is_empty()) {
                if serde_json::from_str::<Vec<String>>(p).is_err() {
                    return Err(ValidationError::new("permissions", "فهرست صلاحیت‌ها معتبر نیست"));
                }
            }
        }
        "settings" => {
            // Settings use a well-known key as id; only the value is free text.
            v.max_len("value", "مقدار", 10_000)?;
        }
        "customers" => {
            v.required("full_name", "نام مشتری", 120)?;
            v.max_len("father_name", "نام پدر", 120)?;
            v.max_len("grandfather_name", "نام پدرکلان", 120)?;
            v.phone("phone", "شماره تماس", true)?;
            v.phone("phone2", "شماره تماس دوم", false)?;
            v.max_len("national_id", "شماره تذکره", 40)?;
            v.max_len("province", "ولایت", 80)?;
            v.max_len("address", "آدرس", 500)?;
            v.max_len("notes", "یادداشت", 2000)?;
            v.max_len("shop_name", "نام دکان", 120)?;
            v.one_of_opt("customer_kind", "نوع مشتری", CUSTOMER_KINDS)?;
            v.money("credit_limit", "سقف قرضه", false)?;
        }
        "invoices" => {
            v.required("invoice_no", "شماره فاکتور", 40)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.uuid("current_owner_id", "مالک فعلی", true)?;
            v.uuid("seller_id", "فروشنده", false)?;
            v.date("sale_date", "تاریخ فروش", true)?;
            v.money("amount", "مبلغ دریافتی (افغانی)", true)?;
            // Dollars and the rate are not whole numbers, so they are checked
            // here rather than through the afghani money validator.
            for (f, label, hi) in [
                ("amount_usd", "مبلغ دریافتی (دالر)", MAX_MONEY as f64),
                ("exchange_rate", "نرخ تبادله", 100_000.0),
            ] {
                if let Some(x) = map.get(f).and_then(Value::as_f64) {
                    if !x.is_finite() || !(0.0..=hi).contains(&x) {
                        return Err(ValidationError::new(f, format!("{label} معتبر نیست")));
                    }
                }
            }
            v.one_of("status", "وضعیت", INVOICE_STATUSES)?;
            v.max_len("notes", "یادداشت", 2000)?;
            if v.str("status") == Some("voided") {
                v.required("void_reason", "دلیل ابطال", 500)?;
            }

            // The motorcycle. Its chassis number identifies the machine, so it is
            // required even when the bike has no plate yet.
            v.required("mc_brand", "برند موترسایکل", 80)?;
            v.required("mc_model", "مدل موترسایکل", 80)?;
            v.required("mc_chassis_no", "شماره شاسی", 80)?;
            v.max_len("mc_motor_no", "شماره موتور", 80)?;
            v.max_len("mc_color", "رنگ موترسایکل", 40)?;
            v.max_len("mc_notes", "یادداشت موترسایکل", 2000)?;
            v.int_range("mc_motor_power_w", "قدرت موتور", 0, 100_000)?;
            // A card uid as readers hand it over: hex, sometimes a decimal
            // serial, occasionally letters. Separators and case are stripped
            // before it ever reaches here, so anything left that is not a
            // letter or a digit came from a keyboard, not a card.
            for field in ["nfc_uid", "nfc_uid2"] {
                let Some(uid) = v.str(field) else { continue };
                if uid.len() > 64 {
                    return Err(ValidationError::new(field, "شماره کارت بیش از حد طولانی است"));
                }
                if !uid.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err(ValidationError::new(field, "شماره کارت باید فقط حرف و عدد باشد"));
                }
            }
            // The same card in both boxes is a slip at the counter -- the
            // clerk scanned one card twice instead of two -- and silently
            // keeping it would leave the motorcycle with one card while the
            // screen showed two.
            if let (Some(a), Some(b)) = (v.str("nfc_uid"), v.str("nfc_uid2")) {
                if a == b {
                    return Err(ValidationError::new("nfc_uid2", "هر دو کارت یک شماره دارند؛ کارت دوم را اسکن کنید"));
                }
            }

            // The battery sold with it.
            v.max_len("bat_brand", "برند باتری", 80)?;
            v.max_len("bat_model", "مدل باتری", 80)?;
            v.max_len("bat_serial", "سریال باتری", 80)?;
            v.max_len("bat_notes", "یادداشت باتری", 2000)?;
            if map.get("bat_chemistry").is_some_and(|x| !x.is_null()) {
                v.one_of("bat_chemistry", "نوع باتری", BATTERY_CHEMISTRIES)?;
            }
            for (f, label) in [("bat_voltage", "ولتاژ باتری"), ("bat_capacity_ah", "ظرفیت باتری")] {
                if let Some(x) = map.get(f).and_then(Value::as_f64) {
                    if !(0.0..=1000.0).contains(&x) {
                        return Err(ValidationError::new(f, format!("{label} معتبر نیست")));
                    }
                }
            }
            v.int_range("bat_count", "تعداد باتری", 1, 20)?;
            v.int_range("bat_warranty_months", "مدت گرانتی باتری", 0, 120)?;
            v.date("bat_warranty_end", "ختم گرانتی باتری", false)?;

            // Free tune-ups (آچارکشی).
            v.int_range("free_service_months", "مدت آچارکشی رایگان", 0, 120)?;
            v.int_range("free_service_visits", "تعداد مراجعه رایگان", 0, 50)?;
            v.date("free_service_end", "ختم آچارکشی رایگان", false)?;

            // No window may end before the sale that opened it.
            for (f, label) in [
                ("bat_warranty_end", "ختم گرانتی باتری"),
                ("free_service_end", "ختم آچارکشی رایگان"),
            ] {
                if let (Some(end), Some(start)) = (v.str(f), v.str("sale_date")) {
                    if end < start {
                        return Err(ValidationError::new(f, format!("{label} نمی‌تواند قبل از تاریخ فروش باشد")));
                    }
                }
            }
        }
        "ownership_transfers" => {
            v.uuid("invoice_id", "فاکتور", true)?;
            v.uuid("from_customer_id", "مالک قبلی", true)?;
            v.uuid("to_customer_id", "مالک جدید", true)?;
            v.date("transfer_date", "تاریخ انتقال", true)?;
            v.max_len("note", "یادداشت", 2000)?;
            if v.str("from_customer_id") == v.str("to_customer_id") {
                return Err(ValidationError::new(
                    "to_customer_id",
                    "مالک جدید باید با مالک فعلی متفاوت باشد",
                ));
            }
        }
        "free_service_visits" => {
            v.uuid("invoice_id", "فاکتور", true)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.date("visit_date", "تاریخ مراجعه", true)?;
            v.max_len("work_done", "کار انجام شده", 2000)?;
            v.max_len("technician", "تخنیکار", 120)?;
            v.max_len("notes", "یادداشت", 2000)?;
            v.money("charge", "هزینه", false)?;
            if map.get("is_free").and_then(Value::as_bool) == Some(true) && v.int("charge").unwrap_or(0) != 0 {
                return Err(ValidationError::new("charge", "مراجعه رایگان نمی‌تواند هزینه داشته باشد"));
            }
        }
        "repair_jobs" => {
            v.required("job_no", "شماره پذیرش", 40)?;
            v.one_of("kind", "نوع تعمیر", REPAIR_KINDS)?;
            v.one_of("status", "وضعیت", REPAIR_STATUSES)?;
            v.uuid("customer_id", "مشتری", false)?;
            // Either the customer is on file or his name was written down.
            let named = v.str("customer_name").map(str::trim).is_some_and(|s| !s.is_empty());
            if !named && map.get("customer_id").is_none_or(Value::is_null) {
                return Err(ValidationError::new("customer_name", "نام مشتری الزامی است"));
            }
            v.max_len("customer_name", "نام مشتری", 120)?;
            v.phone("customer_phone", "شماره تماس", false)?;
            v.required("mc_chassis_no", "شماره شاسی", 80)?;
            v.max_len("mc_brand", "نوع موترسایکل", 80)?;
            v.max_len("mc_model", "مدل موترسایکل", 80)?;
            v.max_len("mc_color", "رنگ", 40)?;
            v.max_len("mc_motor_no", "شماره موتور", 80)?;
            v.max_len("bat_brand", "نوع باتری", 80)?;
            v.max_len("bat_model", "مدل باتری", 80)?;
            v.max_len("bat_serial", "سریال باتری", 80)?;
            if map.get("bat_chemistry").is_some_and(|x| !x.is_null()) {
                v.one_of("bat_chemistry", "ترکیب باتری", BATTERY_CHEMISTRIES)?;
            }
            for (f, label) in [("bat_voltage", "ولتاژ باتری"), ("bat_capacity_ah", "ظرفیت باتری")] {
                if let Some(x) = map.get(f).and_then(Value::as_f64) {
                    if !(0.0..=1000.0).contains(&x) {
                        return Err(ValidationError::new(f, format!("{label} معتبر نیست")));
                    }
                }
            }
            v.int_range("bat_count", "تعداد باتری", 1, 20)?;
            v.date("received_date", "تاریخ پذیرش", true)?;
            v.date("fixed_date", "تاریخ ترمیم", false)?;
            v.date("delivered_date", "تاریخ تحویل", false)?;
            v.money("charge", "هزینه", false)?;
            v.max_len("technician", "تخنیکار", 120)?;
            v.max_len("work_done", "کار انجام شده", 2000)?;
            v.max_len("notes", "یادداشت", 2000)?;
            // A job is only "fixed" once the day it was fixed is on record.
            if matches!(v.str("status"), Some("fixed") | Some("delivered")) {
                v.date("fixed_date", "تاریخ ترمیم", true)?;
            }
        }
        "repair_problems" => {
            v.uuid("job_id", "پذیرش", true)?;
            v.required("title", "شرح مشکل", 200)?;
            v.max_len("detail", "توضیح", 2000)?;
            v.max_len("fixed_note", "یادداشت ترمیم", 2000)?;
            v.date("fixed_date", "تاریخ ترمیم", false)?;
            if map.get("is_fixed").and_then(Value::as_bool) == Some(true) {
                v.date("fixed_date", "تاریخ ترمیم", true)?;
            }
        }
        "attachments" => {
            v.one_of("owner_entity", "نوع مالک", ATTACHMENT_OWNERS)?;
            v.uuid("owner_id", "مالک", true)?;
            v.one_of("kind", "نوع ضمیمه", ATTACHMENT_KINDS)?;
            v.one_of("mime", "نوع فایل", ATTACHMENT_MIMES)?;
            v.int_range("bytes", "حجم تصویر", 0, MAX_ATTACHMENT_BASE64 as i64)?;
            v.int_range("width", "عرض تصویر", 0, 20_000)?;
            v.int_range("height", "ارتفاع تصویر", 0, 20_000)?;
            v.max_len("note", "یادداشت", 500)?;
            match v.str("data").map(str::trim).filter(|s| !s.is_empty()) {
                None => return Err(ValidationError::new("data", "تصویر الزامی است")),
                Some(s) if s.len() > MAX_ATTACHMENT_BASE64 => {
                    return Err(ValidationError::new("data", "حجم تصویر زیاد است؛ تصویر کوچکتری بگیرید"))
                }
                Some(_) => {}
            }
        }
        "audit_logs" => {
            v.required("action", "عملیات", 80)?;
            v.max_len("details", "جزئیات", 10_000)?;
        }
        // ------------------------------------------- NANO Parts Manager
        "categories" => {
            v.required("name_fa", "نام دسته‌بندی", 120)?;
            v.max_len("name_en", "نام انگلیسی", 120)?;
        }
        "brands" => {
            v.required("name", "نام برند", 120)?;
        }
        "locations" => {
            v.required("code", "کد محل", 20)?;
            v.required("name", "نام محل", 120)?;
            v.one_of("kind", "نوع محل", LOCATION_KINDS)?;
        }
        "parts" => {
            // A Dari name is what the store keeper searches by, so it is the
            // one required name. The SKU is required because it is how a part
            // is identified on a supplier's invoice and in NANO Sales later.
            v.required("name_fa", "نام قطعه", 200)?;
            v.required("sku", "کود/نمبر پرزه", 60)?;
            v.max_len("code", "کد داخلی", 40)?;
            v.max_len("name_en", "نام انگلیسی", 200)?;
            v.max_len("barcode", "بارکد", 60)?;
            v.max_len("compatible_models", "مدل‌های سازگار", 1000)?;
            v.max_len("description", "توضیحات", 2000)?;
            v.max_len("storage_location", "محل نگهداری", 120)?;
            v.max_len("notes", "یادداشت", 2000)?;
            v.uuid("category_id", "دسته‌بندی", false)?;
            v.uuid("brand_id", "برند", false)?;
            v.one_of("unit", "واحد", PART_UNITS)?;
            v.one_of("item_kind", "نوع ردیف", ITEM_KINDS)?;
            v.one_of("purpose", "کاربرد", PART_PURPOSES)?;
            v.money("last_cost", "قیمت خرید", false)?;
            v.money("sale_price", "قیمت فروش پرچون", false)?;
            v.money("wholesale_price", "قیمت فروش عمده", false)?;
            // A pack of zero pieces would make every conversion a division by
            // zero; a part not sold in packs has a pack of one.
            match v.int("pack_qty") {
                None => return Err(ValidationError::new("pack_qty", "تعداد در بسته الزامی است")),
                Some(n) if (1..=100_000).contains(&n) => {}
                Some(_) => return Err(ValidationError::new("pack_qty", "تعداد در بسته باید بین ۱ و ۱۰۰۰۰۰ باشد")),
            }
            v.int_range("min_stock", "حد اقل موجودی", 0, 1_000_000)?;
        }
        "part_barcodes" => {
            v.uuid("part_id", "قطعه", true)?;
            v.required("barcode", "بارکد", 60)?;
            v.max_len("label", "توضیح بارکد", 120)?;
        }
        "suppliers" => {
            v.required("name", "نام تأمین‌کننده", 160)?;
            v.phone("phone", "شماره تماس", false)?;
            v.max_len("address", "آدرس", 500)?;
            v.max_len("notes", "یادداشت", 2000)?;
        }
        "purchases" => {
            v.required("doc_no", "شماره خرید", 40)?;
            v.uuid("supplier_id", "تأمین‌کننده", true)?;
            v.date("purchase_date", "تاریخ خرید", true)?;
            v.one_of("status", "وضعیت", PURCHASE_STATUSES)?;
            v.max_len("supplier_ref", "مرجع تأمین‌کننده", 80)?;
            v.max_len("notes", "یادداشت", 2000)?;
        }
        "purchase_items" => {
            v.uuid("purchase_id", "خرید", true)?;
            v.uuid("part_id", "قطعه", true)?;
            v.money("unit_cost", "قیمت واحد", false)?;
            match v.int("qty_ordered") {
                Some(n) if (1..=10_000_000).contains(&n) => {}
                _ => return Err(ValidationError::new("qty_ordered", "تعداد سفارش باید عددی مثبت باشد")),
            }
            v.int_range("qty_received", "تعداد رسیده", 0, 10_000_000)?;
            v.int_range("seq", "ترتیب", 0, 100_000)?;
            // Receiving more than was ordered means the paperwork does not
            // match the goods; the store keeper edits the order instead.
            if let (Some(ordered), Some(received)) = (v.int("qty_ordered"), v.int("qty_received")) {
                if received > ordered {
                    return Err(ValidationError::new("qty_received", "تعداد رسیده از تعداد سفارش بیشتر است"));
                }
            }
        }
        "stock_counts" => {
            v.required("doc_no", "شماره شمارش", 40)?;
            v.uuid("location_id", "محل شمارش", true)?;
            v.date("count_date", "تاریخ شمارش", true)?;
            v.one_of("status", "وضعیت", COUNT_STATUSES)?;
            v.uuid("posted_doc_id", "سند تصحیح", false)?;
            v.max_len("note", "یادداشت", 2000)?;
        }
        "stock_count_items" => {
            v.uuid("count_id", "شمارش", true)?;
            v.uuid("part_id", "قطعه", true)?;
            v.max_len("note", "یادداشت", 500)?;
            match v.int("counted_qty") {
                Some(n) if (0..=10_000_000).contains(&n) => {}
                _ => return Err(ValidationError::new("counted_qty", "تعداد شمارش‌شده باید صفر یا بیشتر باشد")),
            }
            v.int_range("system_qty", "موجودی سیستم", -10_000_000, 10_000_000)?;
        }
        "stock_docs" => {
            v.required("doc_no", "شماره سند", 40)?;
            v.one_of("kind", "نوع سند", DOC_KINDS)?;
            v.date("doc_date", "تاریخ سند", true)?;
            v.uuid("from_location_id", "مبدأ", false)?;
            v.uuid("to_location_id", "مقصد", false)?;
            v.uuid("supplier_id", "تأمین‌کننده", false)?;
            v.uuid("ref_id", "سند مرجع", false)?;
            v.max_len("worker_name", "نام کارگر", 120)?;
            v.max_len("ref_entity", "نوع مرجع", 40)?;
            v.max_len("note", "یادداشت", 2000)?;
            v.uuid("motorcycle_part_id", "مدل موترسایکل", false)?;
            v.int_range("motorcycles_built", "تعداد موترسایکل ساخته‌شده", 0, 100_000)?;
            // Stock has to come from somewhere or go somewhere, or the
            // document moves nothing and the ledger gains rows that mean
            // nothing.
            let from = v.str("from_location_id").filter(|s| !s.is_empty());
            let to = v.str("to_location_id").filter(|s| !s.is_empty());
            if from.is_none() && to.is_none() {
                return Err(ValidationError::new("to_location_id", "مبدأ یا مقصد باید مشخص باشد"));
            }
            if from.is_some() && from == to {
                return Err(ValidationError::new("to_location_id", "مبدأ و مقصد نباید یکی باشند"));
            }
            // Handing parts to a worker without writing his name down defeats
            // the point of the report the shop owner reads.
            if v.str("kind") == Some("dispatch") {
                v.required("worker_name", "نام کارگر", 120)?;
            }
            // The end-of-day report exists to answer "how many machines did
            // these parts become", so the count is not optional on one.
            if v.str("kind") == Some("production") && v.int("motorcycles_built").is_none() {
                return Err(ValidationError::new(
                    "motorcycles_built",
                    "تعداد موترسایکل ساخته‌شده را بنویسید",
                ));
            }
        }
        "transfer_requests" => {
            v.required("doc_no", "شماره درخواست", 40)?;
            v.date("request_date", "تاریخ درخواست", true)?;
            v.uuid("from_location_id", "مبدأ", true)?;
            v.uuid("to_location_id", "مقصد", true)?;
            v.one_of("status", "وضعیت", REQUEST_STATUSES)?;
            v.max_len("worker_name", "نام کارگر", 120)?;
            v.max_len("note", "یادداشت", 2000)?;
            v.max_len("decision_note", "یادداشت تصمیم", 2000)?;
            v.uuid("posted_doc_id", "سند ارسال", false)?;
            if v.str("from_location_id").is_some() && v.str("from_location_id") == v.str("to_location_id") {
                return Err(ValidationError::new("to_location_id", "مبدأ و مقصد نباید یکی باشند"));
            }
            // A refusal the manager cannot read is a request that silently
            // never moves, so the reason is part of refusing.
            if v.str("status") == Some("rejected") {
                v.required("decision_note", "دلیل رد درخواست", 2000)?;
            }
        }
        "transfer_request_items" => {
            v.uuid("request_id", "درخواست", true)?;
            v.uuid("part_id", "قطعه", true)?;
            v.int_range("seq", "ترتیب", 0, 100_000)?;
            match v.int("qty") {
                Some(n) if (1..=10_000_000).contains(&n) => {}
                _ => return Err(ValidationError::new("qty", "تعداد باید عددی مثبت باشد")),
            }
        }
        "sales" => {
            v.required("doc_no", "شماره فروش", 40)?;
            v.date("sale_date", "تاریخ فروش", true)?;
            v.uuid("location_id", "محل فروش", true)?;
            v.uuid("customer_id", "مشتری", false)?;
            v.max_len("customer_name", "نام مشتری", 160)?;
            v.phone("customer_phone", "شماره تماس مشتری", false)?;
            v.max_len("note", "یادداشت", 2000)?;
            v.one_of_opt("price_mode", "نوع قیمت", PRICE_MODES)?;
            v.one_of_opt("payment_method", "روش پرداخت", PAYMENT_METHODS)?;
            // `total` is what the sale came to, after the discount. That the
            // lines minus the discount equal it is a rule across rows, so
            // `api::parts_sales` checks it where it can see them both — and
            // the same applies to `paid` never exceeding `total`.
            v.money("total", "مبلغ کل", true)?;
            v.money("discount", "تخفیف", false)?;
            v.money("paid", "مبلغ دریافتی", false)?;
        }
        "expenses" => {
            v.required("doc_no", "شماره سند", 40)?;
            v.date("expense_date", "تاریخ", true)?;
            v.one_of("category", "نوع مصرف", EXPENSE_CATEGORIES)?;
            v.max_len("paid_to", "پرداخت به", 160)?;
            v.one_of_opt("method", "روش پرداخت", PAYMENT_METHODS)?;
            v.max_len("note", "یادداشت", 2000)?;
            // An expense of nothing is a mistake, not a record.
            match v.int("amount") {
                Some(n) if (1..=MAX_MONEY).contains(&n) => {}
                _ => return Err(ValidationError::new("amount", "مبلغ باید عددی مثبت باشد")),
            }
        }
        "payments" => {
            v.required("doc_no", "شماره سند", 40)?;
            v.date("payment_date", "تاریخ", true)?;
            v.one_of("direction", "جهت", PAYMENT_DIRECTIONS)?;
            v.one_of("party_kind", "طرف حساب", PAYMENT_PARTIES)?;
            v.uuid("party_id", "طرف حساب", true)?;
            v.required("party_name", "نام طرف حساب", 160)?;
            v.one_of_opt("method", "روش پرداخت", PAYMENT_METHODS)?;
            v.max_len("ref_entity", "سند مرجع", 40)?;
            v.uuid("ref_id", "سند مرجع", false)?;
            v.max_len("note", "یادداشت", 2000)?;
            // The direction carries the sign, so the amount is always
            // positive; a payment of zero settles nothing.
            match v.int("amount") {
                Some(n) if (1..=MAX_MONEY).contains(&n) => {}
                _ => return Err(ValidationError::new("amount", "مبلغ باید عددی مثبت باشد")),
            }
        }
        "sale_items" => {
            v.uuid("sale_id", "فروش", true)?;
            v.uuid("part_id", "قطعه", true)?;
            v.money("unit_price", "قیمت واحد", true)?;
            v.int_range("seq", "ترتیب", 0, 100_000)?;
            match v.int("qty") {
                Some(n) if (1..=10_000_000).contains(&n) => {}
                _ => return Err(ValidationError::new("qty", "تعداد باید عددی مثبت باشد")),
            }
        }
        "stock_movements" => {
            v.uuid("doc_id", "سند انبار", true)?;
            v.uuid("part_id", "قطعه", true)?;
            v.uuid("location_id", "محل نگهداری", true)?;
            v.money("unit_cost", "قیمت واحد", false)?;
            v.int_range("seq", "ترتیب", 0, 100_000)?;
            // A movement of nothing is not a movement. The sign carries the
            // direction, so zero is the only forbidden value.
            match v.int("qty_delta") {
                None => return Err(ValidationError::new("qty_delta", "تعداد الزامی است")),
                Some(0) => return Err(ValidationError::new("qty_delta", "تعداد نمی‌تواند صفر باشد")),
                Some(n) if n.abs() <= 10_000_000 => {}
                Some(_) => return Err(ValidationError::new("qty_delta", "تعداد معقول نیست")),
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    #[test]
    fn valid_customer_passes() {
        let row = json!({"id": id(), "full_name": "احمد", "phone": "0700 123 456"});
        assert!(validate_row("customers", &row).is_ok());
    }

    #[test]
    fn customer_requires_name_and_valid_phone() {
        let err = validate_row("customers", &json!({"id": id(), "full_name": " ", "phone": "0700123456"})).unwrap_err();
        assert_eq!(err.field, "full_name");
        let err = validate_row("customers", &json!({"id": id(), "full_name": "x", "phone": "abc"})).unwrap_err();
        assert_eq!(err.field, "phone");
    }

    #[test]
    fn unknown_field_rejected() {
        let row = json!({"id": id(), "full_name": "a", "phone": "0700123456", "hack": 1});
        assert_eq!(validate_row("customers", &row).unwrap_err().field, "hack");
    }

    #[test]
    fn wrong_type_rejected() {
        let row = json!({"id": id(), "full_name": "a", "phone": 700123456});
        assert_eq!(validate_row("customers", &row).unwrap_err().field, "phone");
    }

    fn invoice() -> serde_json::Value {
        let c = id();
        json!({"id": id(), "invoice_no": "INV-D01-00001", "customer_id": c, "current_owner_id": c,
            "sale_date": "2026-01-01", "amount": 95_000, "amount_usd": 300.0,
            "exchange_rate": 70.5, "status": "completed",
            "mc_brand": "نانو", "mc_model": "N1", "mc_chassis_no": "CH-123",
            "bat_serial": "BT-9", "bat_chemistry": "lifepo4", "bat_voltage": 60.0, "bat_count": 1,
            "bat_warranty_months": 6, "bat_warranty_end": "2026-07-01",
            "free_service_months": 12, "free_service_visits": 3, "free_service_end": "2027-01-01"})
    }

    #[test]
    fn valid_invoice_passes() {
        assert!(validate_row("invoices", &invoice()).is_ok());
    }

    #[test]
    fn invoice_requires_motorcycle_identity() {
        for (field, label) in [("mc_brand", "برند"), ("mc_model", "مدل"), ("mc_chassis_no", "شاسی")] {
            let mut bad = invoice();
            bad[field] = json!(" ");
            assert_eq!(validate_row("invoices", &bad).unwrap_err().field, field, "{label}");
        }
    }

    #[test]
    fn voided_invoice_needs_reason() {
        let mut row = invoice();
        row["status"] = json!("voided");
        assert_eq!(validate_row("invoices", &row).unwrap_err().field, "void_reason");
        row["void_reason"] = json!("اشتباه ثبت شده بود");
        assert!(validate_row("invoices", &row).is_ok());
    }

    #[test]
    fn invoice_windows_cannot_end_before_the_sale() {
        for f in ["bat_warranty_end", "free_service_end"] {
            let mut bad = invoice();
            bad[f] = json!("2025-12-31");
            assert_eq!(validate_row("invoices", &bad).unwrap_err().field, f);
        }
    }

    #[test]
    fn invoice_rejects_bad_numbers() {
        for (f, bad_value) in [
            ("bat_voltage", json!(5000.0)),
            ("bat_count", json!(0)),
            ("amount", json!(-5)),
            ("amount_usd", json!(-1.0)),
            ("exchange_rate", json!(200_000.0)),
            ("free_service_visits", json!(99)),
            ("bat_warranty_months", json!(999)),
        ] {
            let mut bad = invoice();
            bad[f] = bad_value;
            assert_eq!(validate_row("invoices", &bad).unwrap_err().field, f);
        }
    }

    #[test]
    fn transfer_needs_two_different_people() {
        let (inv, a, b) = (id(), id(), id());
        let ok = json!({"id": id(), "invoice_id": inv, "from_customer_id": &a, "to_customer_id": &b,
            "transfer_date": "2026-03-01"});
        assert!(validate_row("ownership_transfers", &ok).is_ok());
        let same = json!({"id": id(), "invoice_id": inv, "from_customer_id": &a, "to_customer_id": &a,
            "transfer_date": "2026-03-01"});
        assert_eq!(
            validate_row("ownership_transfers", &same).unwrap_err().field,
            "to_customer_id"
        );
    }

    #[test]
    fn free_visit_cannot_be_charged() {
        let base = json!({"id": id(), "invoice_id": id(), "customer_id": id(), "visit_date": "2026-03-01",
            "is_free": true, "charge": 0});
        assert!(validate_row("free_service_visits", &base).is_ok());
        let mut bad = base.clone();
        bad["charge"] = json!(500);
        assert_eq!(validate_row("free_service_visits", &bad).unwrap_err().field, "charge");
        // A paid visit after the free window is perfectly fine.
        let mut paid = base;
        paid["is_free"] = json!(false);
        paid["charge"] = json!(500);
        assert!(validate_row("free_service_visits", &paid).is_ok());
    }

    #[test]
    fn attachment_size_and_kind_checked() {
        let base = json!({"id": id(), "owner_entity": "customers", "owner_id": id(),
            "kind": "customer_photo", "mime": "image/jpeg", "data": "AAAA", "bytes": 3});
        assert!(validate_row("attachments", &base).is_ok());

        let mut huge = base.clone();
        huge["data"] = json!("A".repeat(MAX_ATTACHMENT_BASE64 + 1));
        assert_eq!(validate_row("attachments", &huge).unwrap_err().field, "data");

        let mut empty = base.clone();
        empty["data"] = json!("");
        assert_eq!(validate_row("attachments", &empty).unwrap_err().field, "data");

        let mut wrong_kind = base.clone();
        wrong_kind["kind"] = json!("passport");
        assert_eq!(validate_row("attachments", &wrong_kind).unwrap_err().field, "kind");

        let mut wrong_mime = base;
        wrong_mime["mime"] = json!("application/pdf");
        assert_eq!(validate_row("attachments", &wrong_mime).unwrap_err().field, "mime");
    }

    #[test]
    fn user_password_must_be_hashed() {
        let row = json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": "plain"});
        assert_eq!(validate_row("users", &row).unwrap_err().field, "password_hash");
    }

    #[test]
    fn dates_validated() {
        assert!(is_valid_date("2026-02-28"));
        assert!(!is_valid_date("2026-02-30"));
        assert!(!is_valid_date("1405-01-01x"));
    }
}
