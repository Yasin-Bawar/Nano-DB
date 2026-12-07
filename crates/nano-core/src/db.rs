//! Encrypted local SQLite database (SQLCipher) and generic row helpers.

use std::path::Path;

use nano_shared::{entity, ColKind, EntityDef, ENTITIES};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{Map, Value};

use crate::error::{ApiError, ApiResult};

pub const SCHEMA_VERSION: i64 = 2;

/// Open (or create) the encrypted database. `key_hex` is a 256-bit raw key.
pub fn open(path: &Path, key_hex: &str) -> ApiResult<Connection> {
    let conn = Connection::open(path)?;
    apply_key(&conn, key_hex)?;
    // Verify the key: reading the schema fails if the key is wrong.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|_| ApiError::new("DB_KEY", "کلید رمزگذاری پایگاه داده نادرست است یا فایل خراب شده"))?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

/// Open an in-memory database (tests).
pub fn open_memory() -> ApiResult<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn apply_key(conn: &Connection, key_hex: &str) -> ApiResult<()> {
    if key_hex.len() != 64 || !key_hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::internal("invalid database key format"));
    }
    conn.execute_batch(&format!("PRAGMA key = \"x'{key_hex}'\";"))?;
    Ok(())
}

fn configure(conn: &Connection) -> ApiResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA secure_delete = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;",
    )?;
    Ok(())
}

fn sqlite_type(kind: ColKind) -> &'static str {
    match kind {
        ColKind::Int | ColKind::Bool => "INTEGER",
        ColKind::Real => "REAL",
        _ => "TEXT",
    }
}

fn create_entity_table(def: &EntityDef) -> String {
    let mut cols = Vec::new();
    for c in def.all_columns() {
        let extra = match c.name {
            "id" => " PRIMARY KEY NOT NULL",
            "version" => " NOT NULL DEFAULT 0",
            "deleted" => " NOT NULL DEFAULT 0",
            "created_at" | "updated_at" => " NOT NULL",
            _ => "",
        };
        cols.push(format!("{} {}{}", c.name, sqlite_type(c.kind), extra));
    }
    // Local-only synchronization bookkeeping.
    cols.push("sync_state TEXT NOT NULL DEFAULT 'pending'".into());
    cols.push("server_seq INTEGER NOT NULL DEFAULT 0".into());
    format!("CREATE TABLE IF NOT EXISTS {} (\n  {}\n);", def.table(), cols.join(",\n  "))
}

const LOCAL_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS device (
  singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
  id TEXT NOT NULL,
  name TEXT NOT NULL,
  code TEXT NOT NULL,
  registered INTEGER NOT NULL DEFAULT 0,
  server_url TEXT,
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_outbox (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  group_id TEXT NOT NULL,
  entity TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_outbox_group ON sync_outbox(group_id);
CREATE INDEX IF NOT EXISTS idx_outbox_row ON sync_outbox(entity, entity_id);
CREATE TABLE IF NOT EXISTS sync_meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS sync_conflicts (
  id TEXT PRIMARY KEY,
  group_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  message TEXT,
  local_rows TEXT NOT NULL,
  server_rows TEXT NOT NULL,
  created_at TEXT NOT NULL,
  resolved_at TEXT,
  resolution TEXT,
  resolved_by TEXT
);
CREATE TABLE IF NOT EXISTS counters (name TEXT PRIMARY KEY, value INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS login_attempts (
  username TEXT PRIMARY KEY,
  failures INTEGER NOT NULL DEFAULT 0,
  locked_until TEXT
);
"#;

const INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_users_username ON users(username);
CREATE INDEX IF NOT EXISTS idx_customers_phone ON customers(phone);
CREATE INDEX IF NOT EXISTS idx_customers_name ON customers(full_name);
CREATE INDEX IF NOT EXISTS idx_bicycles_serial ON bicycles(frame_serial);
CREATE INDEX IF NOT EXISTS idx_bicycles_status ON bicycles(status);
CREATE INDEX IF NOT EXISTS idx_batteries_serial ON batteries(serial);
CREATE INDEX IF NOT EXISTS idx_batteries_status ON batteries(status);
CREATE INDEX IF NOT EXISTS idx_stock_product ON stock_movements(product_id);
CREATE INDEX IF NOT EXISTS idx_sales_customer ON sales(customer_id);
CREATE INDEX IF NOT EXISTS idx_sales_date ON sales(sale_date);
CREATE INDEX IF NOT EXISTS idx_sale_items_sale ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS idx_sale_items_item ON sale_items(item_type, item_id);
CREATE INDEX IF NOT EXISTS idx_payments_customer ON payments(customer_id);
CREATE INDEX IF NOT EXISTS idx_payments_sale ON payments(sale_id);
CREATE INDEX IF NOT EXISTS idx_warranties_customer ON warranties(customer_id);
CREATE INDEX IF NOT EXISTS idx_warranties_item ON warranties(item_type, item_id);
CREATE INDEX IF NOT EXISTS idx_warranties_serial ON warranties(serial);
CREATE INDEX IF NOT EXISTS idx_service_customer ON service_orders(customer_id);
CREATE INDEX IF NOT EXISTS idx_service_status ON service_orders(status);
CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_logs(created_at);
"#;

pub fn migrate(conn: &Connection) -> ApiResult<()> {
    conn.execute_batch(LOCAL_TABLES)?;
    let current: i64 = conn.query_row("SELECT coalesce(max(version), 0) FROM schema_migrations", [], |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(ApiError::new(
            "DB_VERSION",
            "این پایگاه داده با نسخه جدیدتر برنامه ساخته شده است. لطفاً برنامه را به‌روزرسانی کنید.",
        ));
    }
    if current < 1 {
        let tx = conn.unchecked_transaction()?;
        for def in ENTITIES {
            tx.execute_batch(&create_entity_table(def))?;
        }
        tx.execute_batch(INDEXES)?;
        tx.execute(
            "INSERT INTO schema_migrations(version, applied_at) VALUES (1, ?1)",
            params![crate::util::now_ts()],
        )?;
        tx.commit()?;
    }
    if current < 2 {
        // v2: bcrypt copy of passwords for the online database.
        let tx = conn.unchecked_transaction()?;
        let has: i64 = tx.query_row("SELECT count(*) FROM pragma_table_info('users') WHERE name = 'password_bcrypt'", [], |r| r.get(0))?;
        if has == 0 {
            tx.execute_batch("ALTER TABLE users ADD COLUMN password_bcrypt TEXT;")?;
        }
        tx.execute("INSERT INTO schema_migrations(version, applied_at) VALUES (2, ?1)", params![crate::util::now_ts()])?;
        tx.commit()?;
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> ApiResult<i64> {
    Ok(conn.query_row("SELECT coalesce(max(version), 0) FROM schema_migrations", [], |r| r.get(0))?)
}

/// Convert a SQLite value to JSON using the declared column kind.
fn to_json(kind: Option<ColKind>, v: ValueRef<'_>) -> Value {
    match (kind, v) {
        (_, ValueRef::Null) => Value::Null,
        (Some(ColKind::Bool), ValueRef::Integer(i)) => Value::Bool(i != 0),
        (_, ValueRef::Integer(i)) => Value::from(i),
        (_, ValueRef::Real(f)) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        (_, ValueRef::Text(t)) => Value::String(String::from_utf8_lossy(t).into_owned()),
        (_, ValueRef::Blob(b)) => Value::String(hex::encode(b)),
    }
}

/// Convert a JSON value to a SQLite value.
pub fn to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(*b as i64),
        Value::Number(n) => match n.as_i64() {
            Some(i) => SqlValue::Integer(i),
            None => SqlValue::Real(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

/// Run a query and return every row as a JSON object. Column kinds are
/// looked up in `kinds` by name so booleans come back as `true`/`false`.
pub fn query_json(conn: &Connection, sql: &str, args: &[SqlValue], def: Option<&EntityDef>) -> ApiResult<Vec<Value>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut rows = stmt.query(rusqlite::params_from_iter(args.iter()))?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut obj = Map::with_capacity(names.len());
        for (i, name) in names.iter().enumerate() {
            let kind = def.and_then(|d| d.column(name)).map(|c| c.kind).or_else(|| {
                // Convention for computed boolean columns.
                (name.starts_with("is_") || name == "active" || name == "deleted").then_some(ColKind::Bool)
            });
            obj.insert(name.clone(), to_json(kind, row.get_ref(i)?));
        }
        out.push(Value::Object(obj));
    }
    Ok(out)
}

pub fn query_one(conn: &Connection, sql: &str, args: &[SqlValue], def: Option<&EntityDef>) -> ApiResult<Option<Value>> {
    Ok(query_json(conn, sql, args, def)?.into_iter().next())
}

pub fn scalar_i64(conn: &Connection, sql: &str, args: &[SqlValue]) -> ApiResult<i64> {
    Ok(conn.query_row(sql, rusqlite::params_from_iter(args.iter()), |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0))
}

fn column_list(def: &EntityDef) -> String {
    def.all_columns().map(|c| c.name).collect::<Vec<_>>().join(", ")
}

/// Read one synchronized row (only registry columns, no local bookkeeping).
pub fn get_row(conn: &Connection, entity_name: &str, id: &str) -> ApiResult<Option<Map<String, Value>>> {
    let def = entity(entity_name).ok_or_else(|| ApiError::internal("unknown entity"))?;
    let sql = format!("SELECT {} FROM {} WHERE id = ?1", column_list(def), def.table());
    Ok(query_one(conn, &sql, &[SqlValue::Text(id.to_string())], Some(def))?.and_then(|v| match v {
        Value::Object(m) => Some(m),
        _ => None,
    }))
}

pub fn get_sync_state(conn: &Connection, entity_name: &str, id: &str) -> ApiResult<Option<String>> {
    let def = entity(entity_name).ok_or_else(|| ApiError::internal("unknown entity"))?;
    Ok(conn
        .query_row(&format!("SELECT sync_state FROM {} WHERE id = ?1", def.table()), [id], |r| r.get(0))
        .optional()?)
}

/// Insert or replace a full row. Only registry columns are written.
pub fn upsert_row(conn: &Connection, def: &EntityDef, row: &Map<String, Value>, sync_state: &str, server_seq: Option<i64>) -> ApiResult<()> {
    let mut cols: Vec<&str> = def.all_columns().map(|c| c.name).collect();
    let mut values: Vec<SqlValue> = cols.iter().map(|c| to_sql(row.get(*c).unwrap_or(&Value::Null))).collect();
    cols.push("sync_state");
    values.push(SqlValue::Text(sync_state.into()));
    if let Some(seq) = server_seq {
        cols.push("server_seq");
        values.push(SqlValue::Integer(seq));
    }
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let updates: Vec<String> = cols
        .iter()
        .filter(|c| **c != "id")
        .map(|c| format!("{c} = excluded.{c}"))
        .collect();
    let sql = format!(
        "INSERT INTO {t} ({cols}) VALUES ({ph}) ON CONFLICT(id) DO UPDATE SET {upd}",
        t = def.table(),
        cols = cols.join(", "),
        ph = placeholders.join(", "),
        upd = updates.join(", ")
    );
    conn.execute(&sql, rusqlite::params_from_iter(values.iter()))?;
    Ok(())
}

pub fn meta_get(conn: &Connection, key: &str) -> ApiResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM sync_meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()?
        .flatten())
}

pub fn meta_set(conn: &Connection, key: &str, value: Option<&str>) -> ApiResult<()> {
    conn.execute(
        "INSERT INTO sync_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Next value of a device-local counter (document numbers).
pub fn next_counter(tx: &Transaction<'_>, name: &str) -> ApiResult<i64> {
    tx.execute(
        "INSERT INTO counters(name, value) VALUES (?1, 1) ON CONFLICT(name) DO UPDATE SET value = value + 1",
        [name],
    )?;
    Ok(tx.query_row("SELECT value FROM counters WHERE name = ?1", [name], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_create_all_tables() {
        let conn = open_memory().unwrap();
        for def in ENTITIES {
            let n: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [def.table()], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "missing table {}", def.table());
        }
        // idempotent
        migrate(&conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn upsert_and_read_roundtrip_types() {
        let conn = open_memory().unwrap();
        let def = entity("batteries").unwrap();
        let mut row = Map::new();
        row.insert("id".into(), Value::from("b1"));
        row.insert("version".into(), Value::from(0));
        row.insert("created_at".into(), Value::from("t"));
        row.insert("updated_at".into(), Value::from("t"));
        row.insert("deleted".into(), Value::Bool(false));
        row.insert("voltage".into(), serde_json::json!(48.5));
        row.insert("sale_price".into(), Value::from(15000));
        upsert_row(&conn, def, &row, "pending", None).unwrap();
        upsert_row(&conn, def, &row, "synced", Some(7)).unwrap();
        let back = get_row(&conn, "batteries", "b1").unwrap().unwrap();
        assert_eq!(back["deleted"], Value::Bool(false));
        assert_eq!(back["voltage"], serde_json::json!(48.5));
        assert_eq!(back["sale_price"], Value::from(15000));
        let seq: i64 = conn.query_row("SELECT server_seq FROM batteries WHERE id='b1'", [], |r| r.get(0)).unwrap();
        assert_eq!(seq, 7);
        assert_eq!(get_sync_state(&conn, "batteries", "b1").unwrap().as_deref(), Some("synced"));
    }

    #[test]
    fn encrypted_file_requires_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nano.db");
        let key = "11".repeat(32);
        {
            let conn = open(&path, &key).unwrap();
            conn.execute("INSERT INTO counters(name, value) VALUES ('x', 1)", []).unwrap();
        }
        assert!(open(&path, &"22".repeat(32)).is_err());
        let conn = open(&path, &key).unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT value FROM counters WHERE name='x'", &[]).unwrap(), 1);
        // File must not contain the plaintext SQLite header.
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
    }
}
