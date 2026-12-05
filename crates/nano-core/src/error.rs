use nano_shared::ValidationError;
use serde::Serialize;

/// Error returned to the user interface. `code` is stable and machine
/// readable; `message` is shown to the user (Dari/Persian).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

impl ApiError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), field: None }
    }
    pub fn bad_request(m: impl Into<String>) -> Self {
        Self::new("BAD_REQUEST", m)
    }
    pub fn not_found(m: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", m)
    }
    pub fn forbidden() -> Self {
        Self::new("FORBIDDEN", "شما صلاحیت انجام این کار را ندارید")
    }
    pub fn unauthenticated() -> Self {
        Self::new("UNAUTHENTICATED", "لطفاً دوباره وارد سیستم شوید")
    }
    pub fn session_expired() -> Self {
        Self::new("SESSION_EXPIRED", "جلسه کاری شما به دلیل عدم فعالیت پایان یافت")
    }
    pub fn business(m: impl Into<String>) -> Self {
        Self::new("BUSINESS_RULE", m)
    }
    pub fn validation(field: impl Into<String>, m: impl Into<String>) -> Self {
        Self { code: "VALIDATION", message: m.into(), field: Some(field.into()) }
    }
    pub fn network(m: impl Into<String>) -> Self {
        Self::new("NETWORK", m)
    }
    pub fn internal(m: impl std::fmt::Display) -> Self {
        log::error!("internal error: {m}");
        Self::new("INTERNAL", format!("خطای داخلی سیستم: {m}"))
    }
}

impl From<ValidationError> for ApiError {
    fn from(e: ValidationError) -> Self {
        ApiError::validation(e.field, e.message)
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::internal(format!("database: {e}"))
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        ApiError::bad_request(format!("درخواست نامعتبر: {e}"))
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError::internal(format!("io: {e}"))
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
