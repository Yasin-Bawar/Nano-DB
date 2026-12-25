use chrono::{Datelike, Local, NaiveDate, SecondsFormat, Utc};

pub fn now_ts() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn today() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Add calendar months to a date, clamping the day to the month's length.
pub fn add_months(date: &str, months: i64) -> Option<String> {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let total = d.year() as i64 * 12 + (d.month0() as i64) + months;
    let (y, m0) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u32);
    let mut day = d.day();
    loop {
        if let Some(nd) = NaiveDate::from_ymd_opt(y, m0 + 1, day) {
            return Some(nd.format("%Y-%m-%d").to_string());
        }
        day -= 1;
        if day == 0 {
            return None;
        }
    }
}

pub fn random_token(bytes: usize) -> String {
    use rand::RngCore;
    let mut buf = vec![0u8; bytes];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

/// A new device key. Thirty-two random bytes, hex encoded, matching what the
/// axum server issues so a database may be reached either way.
pub fn new_token() -> String {
    random_token(32)
}

/// How a device key is stored: only the hash is ever written down, so reading
/// the `devices` table does not hand over the keys themselves.
pub fn hash_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Normalise Persian/Dari text: Arabic Yeh/Kaf to Persian forms, Persian and
/// Arabic-Indic digits to ASCII, trimmed with single spaces.
pub fn normalize_text(s: &str) -> String {
    normalize_chars(s).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Character-level normalisation only (keeps line breaks).
pub fn normalize_chars(s: &str) -> String {
    s
        .chars()
        .map(|c| match c {
            'ي' | 'ى' => 'ی',
            'ك' => 'ک',
            '۰'..='۹' => char::from_digit(c as u32 - '۰' as u32, 10).unwrap(),
            '٠'..='٩' => char::from_digit(c as u32 - '٠' as u32, 10).unwrap(),
            '\u{200c}' => '\u{200c}',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Pattern for a `LIKE ? ESCAPE '\'` search.
pub fn like_pattern(q: &str) -> String {
    let q = normalize_text(q).replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{q}%")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_persian() {
        assert_eq!(normalize_text("  علي   كريمي ۰۷۰۰ "), "علی کریمی 0700");
        assert_eq!(like_pattern("50%"), "%50\\%%");
    }

    #[test]
    fn add_months_clamps() {
        assert_eq!(add_months("2026-01-31", 1).unwrap(), "2026-02-28");
        assert_eq!(add_months("2026-11-15", 14).unwrap(), "2028-01-15");
        assert_eq!(add_months("2026-03-10", 0).unwrap(), "2026-03-10");
    }
}
