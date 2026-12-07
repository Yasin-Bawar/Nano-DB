//! Password hashing (Argon2id), password policy and login throttling.

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{ApiError, ApiResult};

pub const MAX_FAILED_LOGINS: i64 = 5;
pub const LOCKOUT_MINUTES: i64 = 5;

pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::internal(format!("hash: {e}")))
}

/// bcrypt copy of a password, in the `$2a$` format PostgreSQL's pgcrypto
/// understands, so the online database can check an administrator's password
/// when a new computer joins the shop.
pub fn hash_password_bcrypt(password: &str) -> ApiResult<String> {
    bcrypt::hash_with_result(password, 10)
        .map(|h| h.format_for_version(bcrypt::Version::TwoA))
        .map_err(|e| ApiError::internal(format!("bcrypt: {e}")))
}

/// Both stored forms of a new password: (Argon2id for local sign-in, bcrypt
/// for the online database).
pub fn password_fields(password: &str) -> ApiResult<(String, String)> {
    Ok((hash_password(password)?, hash_password_bcrypt(password)?))
}

/// Put both password hashes into a row being written.
pub fn insert_password(m: &mut serde_json::Map<String, serde_json::Value>, password: &str) -> ApiResult<()> {
    let (argon, bcrypt) = password_fields(password)?;
    m.insert("password_hash".into(), serde_json::Value::String(argon));
    m.insert("password_bcrypt".into(), serde_json::Value::String(bcrypt));
    Ok(())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// Minimum 8 characters with at least one letter and one digit.
pub fn check_password_policy(password: &str) -> ApiResult<()> {
    let len = password.chars().count();
    let has_letter = password.chars().any(|c| c.is_alphabetic());
    let has_digit = password.chars().any(|c| c.is_ascii_digit() || ('۰'..='۹').contains(&c));
    if len < 8 || len > 128 || !has_letter || !has_digit {
        return Err(ApiError::validation(
            "password",
            "رمز عبور باید حداقل ۸ حرف و شامل حروف و اعداد باشد",
        ));
    }
    Ok(())
}

/// Returns an error if the username is temporarily locked.
pub fn check_lockout(conn: &Connection, username: &str) -> ApiResult<()> {
    let locked: Option<Option<String>> = conn
        .query_row("SELECT locked_until FROM login_attempts WHERE username = ?1", [username], |r| r.get(0))
        .optional()?;
    if let Some(Some(until)) = locked {
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&until) {
            if t > Utc::now() {
                let mins = ((t.with_timezone(&Utc) - Utc::now()).num_seconds() + 59) / 60;
                return Err(ApiError::new(
                    "LOCKED",
                    format!("به دلیل تلاش‌های ناموفق زیاد، این حساب برای {mins} دقیقه قفل شده است"),
                ));
            }
        }
    }
    Ok(())
}

pub fn record_failure(conn: &Connection, username: &str) -> ApiResult<()> {
    conn.execute(
        "INSERT INTO login_attempts(username, failures) VALUES (?1, 1)
         ON CONFLICT(username) DO UPDATE SET failures = failures + 1",
        [username],
    )?;
    let failures: i64 = conn.query_row("SELECT failures FROM login_attempts WHERE username = ?1", [username], |r| r.get(0))?;
    if failures >= MAX_FAILED_LOGINS {
        let until = (Utc::now() + Duration::minutes(LOCKOUT_MINUTES)).to_rfc3339();
        conn.execute(
            "UPDATE login_attempts SET failures = 0, locked_until = ?2 WHERE username = ?1",
            params![username, until],
        )?;
    }
    Ok(())
}

pub fn clear_failures(conn: &Connection, username: &str) -> ApiResult<()> {
    conn.execute("DELETE FROM login_attempts WHERE username = ?1", [username])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let h = hash_password("secret123").unwrap();
        let b = hash_password_bcrypt("secret123").unwrap();
        assert!(b.starts_with("$2a$10$") && b.len() == 60, "{b}");
        assert!(bcrypt::verify("secret123", &b).unwrap());
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("secret123", &h));
        assert!(!verify_password("secret124", &h));
        assert!(!verify_password("x", "not a hash"));
    }

    #[test]
    fn policy() {
        assert!(check_password_policy("abc12345").is_ok());
        assert!(check_password_policy("short1").is_err());
        assert!(check_password_policy("onlyletters").is_err());
        assert!(check_password_policy("12345678").is_err());
    }

    #[test]
    fn lockout_after_failures() {
        let conn = crate::db::open_memory().unwrap();
        for _ in 0..MAX_FAILED_LOGINS {
            check_lockout(&conn, "ali").unwrap();
            record_failure(&conn, "ali").unwrap();
        }
        assert_eq!(check_lockout(&conn, "ali").unwrap_err().code, "LOCKED");
        assert!(check_lockout(&conn, "other").is_ok());
    }
}
