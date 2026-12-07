//! Record validation shared by the desktop application and the server.
//!
//! Rows travel as JSON objects keyed by column name. `validate_row` checks the
//! business rules of a single row; cross-row rules (for example "a bicycle can
//! only be sold once") are enforced by the local repository and again by the
//! server inside its transaction.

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

pub const BICYCLE_STATUSES: &[&str] = &["in_stock", "reserved", "sold", "in_service", "returned", "written_off"];
pub const BATTERY_STATUSES: &[&str] = &["in_stock", "installed", "sold", "in_service", "returned", "written_off"];
pub const BATTERY_CHEMISTRIES: &[&str] = &["lithium_ion", "lifepo4", "lead_acid", "graphene", "other"];
pub const SALE_STATUSES: &[&str] = &["completed", "voided"];
pub const ITEM_TYPES: &[&str] = &["bicycle", "battery", "product", "service"];
pub const PAYMENT_METHODS: &[&str] = &["cash", "bank", "hawala", "mobile", "card", "other"];
pub const PAYMENT_STATUSES: &[&str] = &["valid", "voided"];
pub const WARRANTY_STATUSES: &[&str] = &["active", "void", "expired"];
pub const SERVICE_STATUSES: &[&str] = &["received", "diagnosing", "in_progress", "waiting_parts", "ready", "delivered", "cancelled"];
pub const STOCK_REASONS: &[&str] = &["purchase", "sale", "sale_void", "adjustment", "service", "return", "damage", "opening"];
pub const ROLES: &[&str] = &["admin", "sales", "technician"];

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

    fn positive(&self, f: &str, label: &str) -> Result<(), ValidationError> {
        match self.int(f) {
            Some(n) if n > 0 && n <= MAX_MONEY => Ok(()),
            _ => Err(ValidationError::new(f, format!("{label} باید بزرگتر از صفر باشد"))),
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
            v.one_of("role", "نقش", ROLES)?;
            v.required("password_hash", "رمز عبور", 512)?;
            if !v.str("password_hash").unwrap_or_default().starts_with("$argon2") {
                return Err(ValidationError::new("password_hash", "رمز عبور باید هش شده باشد"));
            }
            if let Some(b) = v.str("password_bcrypt").filter(|s| !s.is_empty()) {
                if !b.starts_with("$2a$") || b.len() != 60 {
                    return Err(ValidationError::new("password_bcrypt", "رمز عبور باید هش شده باشد"));
                }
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
            v.phone("phone", "شماره تماس", true)?;
            v.phone("phone2", "شماره تماس دوم", false)?;
            v.max_len("national_id", "شماره تذکره", 40)?;
            v.max_len("address", "آدرس", 500)?;
            v.max_len("notes", "یادداشت", 2000)?;
        }
        "bicycles" => {
            v.required("brand", "برند", 80)?;
            v.required("model", "مدل", 80)?;
            v.required("frame_serial", "شماره شاسی", 80)?;
            v.max_len("motor_serial", "شماره موتور", 80)?;
            v.max_len("color", "رنگ", 40)?;
            v.money("purchase_price", "قیمت خرید", false)?;
            v.money("sale_price", "قیمت فروش", true)?;
            v.money("warranty_months", "مدت گرانتی", false)?;
            v.one_of("status", "وضعیت", BICYCLE_STATUSES)?;
            v.uuid("battery_id", "بتری", false)?;
            v.date("received_date", "تاریخ دریافت", false)?;
            if let Some(y) = v.int("model_year") {
                if !(1990..=2100).contains(&y) {
                    return Err(ValidationError::new("model_year", "سال تولید معتبر نیست"));
                }
            }
        }
        "batteries" => {
            v.required("serial", "شماره سریال", 80)?;
            v.required("brand", "برند", 80)?;
            v.one_of("chemistry", "نوع بتری", BATTERY_CHEMISTRIES)?;
            v.money("purchase_price", "قیمت خرید", false)?;
            v.money("sale_price", "قیمت فروش", true)?;
            v.money("warranty_months", "مدت گرانتی", false)?;
            v.one_of("status", "وضعیت", BATTERY_STATUSES)?;
            v.uuid("bicycle_id", "بایسکل", false)?;
            v.date("received_date", "تاریخ دریافت", false)?;
            for (f, label) in [("voltage", "ولتاژ"), ("capacity_ah", "ظرفیت")] {
                if let Some(x) = map.get(f).and_then(Value::as_f64) {
                    if !(0.0..=1000.0).contains(&x) {
                        return Err(ValidationError::new(f, format!("{label} معتبر نیست")));
                    }
                }
            }
        }
        "products" => {
            v.required("name", "نام جنس", 120)?;
            v.max_len("sku", "کد جنس", 60)?;
            v.money("purchase_price", "قیمت خرید", false)?;
            v.money("sale_price", "قیمت فروش", true)?;
            v.money("min_stock", "حداقل موجودی", false)?;
        }
        "stock_movements" => {
            v.uuid("product_id", "جنس", true)?;
            v.one_of("reason", "دلیل", STOCK_REASONS)?;
            match v.int("quantity") {
                Some(q) if q != 0 && q.abs() <= 1_000_000 => {}
                _ => return Err(ValidationError::new("quantity", "تعداد معتبر نیست")),
            }
        }
        "sales" => {
            v.required("invoice_no", "شماره فاکتور", 40)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.date("sale_date", "تاریخ فروش", true)?;
            v.money("subtotal", "جمع", true)?;
            v.money("discount", "تخفیف", true)?;
            v.money("total", "مجموع", true)?;
            v.one_of("status", "وضعیت", SALE_STATUSES)?;
            let (sub, disc, total) = (
                v.int("subtotal").unwrap_or(0),
                v.int("discount").unwrap_or(0),
                v.int("total").unwrap_or(0),
            );
            if disc > sub {
                return Err(ValidationError::new("discount", "تخفیف نمی‌تواند از جمع بیشتر باشد"));
            }
            if total != sub - disc {
                return Err(ValidationError::new("total", "مجموع فاکتور با جمع و تخفیف مطابقت ندارد"));
            }
            if v.str("status") == Some("voided") {
                v.required("void_reason", "دلیل ابطال", 500)?;
            }
        }
        "sale_items" => {
            v.uuid("sale_id", "فاکتور", true)?;
            v.one_of("item_type", "نوع جنس", ITEM_TYPES)?;
            if v.str("item_type") != Some("service") {
                v.uuid("item_id", "جنس", true)?;
            }
            v.required("description", "شرح", 200)?;
            v.positive("quantity", "تعداد")?;
            v.money("unit_price", "قیمت واحد", true)?;
            v.money("discount", "تخفیف", true)?;
            v.money("line_total", "جمع سطر", true)?;
            let q = v.int("quantity").unwrap_or(0);
            let expected = q * v.int("unit_price").unwrap_or(0) - v.int("discount").unwrap_or(0);
            if expected < 0 || v.int("line_total") != Some(expected) {
                return Err(ValidationError::new("line_total", "جمع سطر نادرست است"));
            }
            if matches!(v.str("item_type"), Some("bicycle" | "battery")) && q != 1 {
                return Err(ValidationError::new("quantity", "اجناس سریال‌دار باید تعداد ۱ داشته باشند"));
            }
        }
        "payments" => {
            v.required("receipt_no", "شماره رسید", 40)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.uuid("sale_id", "فاکتور", false)?;
            v.positive("amount", "مبلغ")?;
            v.one_of("method", "روش پرداخت", PAYMENT_METHODS)?;
            v.date("payment_date", "تاریخ پرداخت", true)?;
            v.one_of("status", "وضعیت", PAYMENT_STATUSES)?;
            v.max_len("reference", "شماره مرجع", 100)?;
            if v.str("status") == Some("voided") {
                v.required("void_reason", "دلیل ابطال", 500)?;
            }
        }
        "warranties" => {
            v.required("warranty_no", "شماره گرانتی", 40)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.uuid("sale_id", "فاکتور", false)?;
            v.one_of("item_type", "نوع جنس", &["bicycle", "battery", "product"])?;
            v.uuid("item_id", "جنس", true)?;
            v.date("start_date", "تاریخ شروع", true)?;
            v.date("end_date", "تاریخ ختم", true)?;
            v.one_of("status", "وضعیت", WARRANTY_STATUSES)?;
            if v.str("end_date") < v.str("start_date") {
                return Err(ValidationError::new("end_date", "تاریخ ختم باید بعد از تاریخ شروع باشد"));
            }
        }
        "service_orders" => {
            v.required("order_no", "شماره سفارش", 40)?;
            v.uuid("customer_id", "مشتری", true)?;
            v.uuid("bicycle_id", "بایسکل", false)?;
            v.uuid("battery_id", "بتری", false)?;
            v.uuid("warranty_id", "گرانتی", false)?;
            v.date("received_date", "تاریخ دریافت", true)?;
            v.date("promised_date", "تاریخ وعده", false)?;
            v.date("delivered_date", "تاریخ تحویل", false)?;
            v.required("problem", "شرح مشکل", 2000)?;
            v.one_of("status", "وضعیت", SERVICE_STATUSES)?;
            v.money("labor_cost", "اجرت", true)?;
            v.money("parts_cost", "قیمت پرزه‌جات", true)?;
            v.money("total", "مجموع", true)?;
            if v.int("total") != Some(v.int("labor_cost").unwrap_or(0) + v.int("parts_cost").unwrap_or(0)) {
                return Err(ValidationError::new("total", "مجموع سرویس نادرست است"));
            }
            if v.str("status") == Some("delivered") {
                v.date("delivered_date", "تاریخ تحویل", true)?;
            }
        }
        "audit_logs" => {
            v.required("action", "عملیات", 80)?;
            v.max_len("details", "جزئیات", 10_000)?;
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

    #[test]
    fn sale_totals_must_match() {
        let base = json!({"id": id(), "invoice_no": "INV-1", "customer_id": id(), "sale_date": "2026-01-01",
            "subtotal": 1000, "discount": 100, "total": 900, "status": "completed"});
        assert!(validate_row("sales", &base).is_ok());
        let mut bad = base.clone();
        bad["total"] = json!(1000);
        assert_eq!(validate_row("sales", &bad).unwrap_err().field, "total");
        let mut bad = base.clone();
        bad["discount"] = json!(2000);
        bad["total"] = json!(-1000);
        assert!(validate_row("sales", &bad).is_err());
    }

    #[test]
    fn voided_sale_needs_reason() {
        let row = json!({"id": id(), "invoice_no": "INV-1", "customer_id": id(), "sale_date": "2026-01-01",
            "subtotal": 0, "discount": 0, "total": 0, "status": "voided"});
        assert_eq!(validate_row("sales", &row).unwrap_err().field, "void_reason");
    }

    #[test]
    fn serialized_items_quantity_one() {
        let row = json!({"id": id(), "sale_id": id(), "item_type": "bicycle", "item_id": id(), "description": "x",
            "quantity": 2, "unit_price": 10, "discount": 0, "line_total": 20});
        assert_eq!(validate_row("sale_items", &row).unwrap_err().field, "quantity");
    }

    #[test]
    fn warranty_dates_ordered() {
        let row = json!({"id": id(), "warranty_no": "W1", "customer_id": id(), "item_type": "battery", "item_id": id(),
            "start_date": "2026-05-01", "end_date": "2026-01-01", "status": "active"});
        assert_eq!(validate_row("warranties", &row).unwrap_err().field, "end_date");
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
