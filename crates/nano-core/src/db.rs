//! Encrypted local SQLite database (SQLCipher) and generic row helpers.

use std::path::Path;

use nano_shared::{entities_for, entity, ColKind, Domain, EntityDef};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{Map, Value};

use crate::error::{ApiError, ApiResult};

pub const SCHEMA_VERSION: i64 = 4;

/// Open (or create) the encrypted database. `key_hex` is a 256-bit raw key.
///
/// `app` selects which half of the entity registry this database materializes,
/// so the warehouse application never grows invoice tables and NANO Sales never
/// grows the stock ledger.
pub fn open(path: &Path, key_hex: &str, app: Domain) -> ApiResult<Connection> {
    let conn = Connection::open(path)?;
    apply_key(&conn, key_hex)?;
    // Verify the key: reading the schema fails if the key is wrong.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|_| ApiError::new("DB_KEY", "کلید رمزگذاری پایگاه داده نادرست است یا فایل خراب شده"))?;
    configure(&conn)?;
    migrate(&conn, app)?;
    Ok(conn)
}

/// Open an in-memory database (tests).
pub fn open_memory(app: Domain) -> ApiResult<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&conn, app)?;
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

/// Constraints a column carries in `CREATE TABLE`.
fn column_extra(name: &str) -> &'static str {
    match name {
        "id" => " PRIMARY KEY NOT NULL",
        "version" => " NOT NULL DEFAULT 0",
        "deleted" => " NOT NULL DEFAULT 0",
        "created_at" | "updated_at" => " NOT NULL",
        _ => "",
    }
}

fn create_entity_table(def: &EntityDef) -> String {
    let mut cols = Vec::new();
    for c in def.all_columns() {
        cols.push(format!("{} {}{}", c.name, sqlite_type(c.kind), column_extra(c.name)));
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

/// Indexes on the shared entities, created in every application.
const SHARED_INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_users_username ON users(username);
CREATE INDEX IF NOT EXISTS idx_attachments_owner ON attachments(owner_entity, owner_id);
CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_logs(created_at);
-- `customers` is shared: the parts counter sells to the same people the
-- motorcycle shop does, so both applications index the list.
CREATE INDEX IF NOT EXISTS idx_customers_phone ON customers(phone);
CREATE INDEX IF NOT EXISTS idx_customers_name ON customers(full_name);
CREATE INDEX IF NOT EXISTS idx_customers_nid ON customers(national_id);
CREATE INDEX IF NOT EXISTS idx_customers_shop ON customers(shop_name);
"#;

/// Indexes on the NANO Sales entities. Never created by the warehouse app,
/// which has no `invoices` table to index.
const SALES_INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_repairs_kind ON repair_jobs(kind, status);
CREATE INDEX IF NOT EXISTS idx_repairs_chassis ON repair_jobs(mc_chassis_no);
CREATE INDEX IF NOT EXISTS idx_repairs_customer ON repair_jobs(customer_id);
CREATE INDEX IF NOT EXISTS idx_repairs_date ON repair_jobs(received_date);
CREATE INDEX IF NOT EXISTS idx_repair_problems_job ON repair_problems(job_id);
CREATE INDEX IF NOT EXISTS idx_invoices_no ON invoices(invoice_no);
CREATE INDEX IF NOT EXISTS idx_invoices_customer ON invoices(customer_id);
CREATE INDEX IF NOT EXISTS idx_invoices_owner ON invoices(current_owner_id);
CREATE INDEX IF NOT EXISTS idx_invoices_date ON invoices(sale_date);
CREATE INDEX IF NOT EXISTS idx_invoices_chassis ON invoices(mc_chassis_no);
CREATE INDEX IF NOT EXISTS idx_invoices_motor ON invoices(mc_motor_no);
CREATE INDEX IF NOT EXISTS idx_invoices_bat_serial ON invoices(bat_serial);
-- The counter scans a card and waits, so this one is on the path a person
-- stands in front of.
CREATE INDEX IF NOT EXISTS idx_invoices_nfc ON invoices(nfc_uid);
CREATE INDEX IF NOT EXISTS idx_invoices_nfc2 ON invoices(nfc_uid2);
CREATE INDEX IF NOT EXISTS idx_transfers_invoice ON ownership_transfers(invoice_id);
CREATE INDEX IF NOT EXISTS idx_transfers_to ON ownership_transfers(to_customer_id);
CREATE INDEX IF NOT EXISTS idx_visits_invoice ON free_service_visits(invoice_id);
CREATE INDEX IF NOT EXISTS idx_visits_customer ON free_service_visits(customer_id);
"#;

/// Indexes on the NANO Parts Manager entities.
///
/// The unique ones are the duplicate guard the plan requires: a part number or
/// a barcode may exist once. They are partial on `deleted` so removing a part
/// frees its number again, and lower-cased so `AB-12` and `ab-12` collide.
/// The same indexes exist in PostgreSQL, so a duplicate created on a
/// disconnected computer is refused when it reaches the server rather than
/// quietly accepted.
const STOCK_INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_categories_name ON categories(name_fa);
CREATE INDEX IF NOT EXISTS idx_brands_name ON brands(name);
CREATE UNIQUE INDEX IF NOT EXISTS locations_code_uq ON locations(lower(code)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_parts_name ON parts(name_fa);
-- The two parts screens and the motorcycle list are filters on these.
CREATE INDEX IF NOT EXISTS idx_parts_purpose ON parts(purpose, item_kind);
CREATE INDEX IF NOT EXISTS idx_parts_name_en ON parts(name_en);
CREATE INDEX IF NOT EXISTS idx_parts_category ON parts(category_id);
CREATE INDEX IF NOT EXISTS idx_parts_brand ON parts(brand_id);
CREATE UNIQUE INDEX IF NOT EXISTS parts_code_uq ON parts(lower(code)) WHERE deleted = 0 AND code IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS parts_sku_uq ON parts(lower(sku)) WHERE deleted = 0 AND sku IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS parts_barcode_uq ON parts(lower(barcode)) WHERE deleted = 0 AND barcode IS NOT NULL AND barcode <> '';
CREATE INDEX IF NOT EXISTS idx_part_barcodes_part ON part_barcodes(part_id);
CREATE UNIQUE INDEX IF NOT EXISTS part_barcodes_barcode_uq ON part_barcodes(lower(barcode)) WHERE deleted = 0;
CREATE UNIQUE INDEX IF NOT EXISTS stock_docs_no_uq ON stock_docs(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_stock_docs_date ON stock_docs(doc_date);
CREATE INDEX IF NOT EXISTS idx_stock_docs_kind ON stock_docs(kind, doc_date);
CREATE INDEX IF NOT EXISTS idx_stock_docs_worker ON stock_docs(worker_name);
CREATE INDEX IF NOT EXISTS idx_stock_docs_ref ON stock_docs(ref_entity, ref_id);
CREATE INDEX IF NOT EXISTS idx_stock_moves_doc ON stock_movements(doc_id);
-- Every balance is a sum over this index: part and location together.
CREATE INDEX IF NOT EXISTS idx_stock_moves_part_loc ON stock_movements(part_id, location_id);
CREATE UNIQUE INDEX IF NOT EXISTS suppliers_name_uq ON suppliers(lower(name)) WHERE deleted = 0;
CREATE UNIQUE INDEX IF NOT EXISTS purchases_no_uq ON purchases(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_purchases_supplier ON purchases(supplier_id);
CREATE INDEX IF NOT EXISTS idx_purchases_date ON purchases(purchase_date);
CREATE INDEX IF NOT EXISTS idx_purchase_items_purchase ON purchase_items(purchase_id);
CREATE INDEX IF NOT EXISTS idx_purchase_items_part ON purchase_items(part_id);
CREATE UNIQUE INDEX IF NOT EXISTS stock_counts_no_uq ON stock_counts(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_stock_counts_date ON stock_counts(count_date);
CREATE INDEX IF NOT EXISTS idx_count_items_count ON stock_count_items(count_id);
-- One part appears once on a count sheet, or two people counted the same shelf
-- and posting would correct it twice.
CREATE UNIQUE INDEX IF NOT EXISTS count_items_uq ON stock_count_items(count_id, part_id) WHERE deleted = 0;
CREATE UNIQUE INDEX IF NOT EXISTS transfer_requests_no_uq ON transfer_requests(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_transfer_requests_status ON transfer_requests(status, request_date);
CREATE INDEX IF NOT EXISTS idx_transfer_items_request ON transfer_request_items(request_id);
CREATE UNIQUE INDEX IF NOT EXISTS sales_no_uq ON sales(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_sales_date ON sales(sale_date);
CREATE INDEX IF NOT EXISTS idx_sales_customer ON sales(customer_id);
CREATE INDEX IF NOT EXISTS idx_sale_items_sale ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS idx_sale_items_part ON sale_items(part_id);
-- One production report per day, so the end-of-day figures cannot be filed
-- twice and double-count the parts.
CREATE UNIQUE INDEX IF NOT EXISTS production_day_uq
  ON stock_docs(doc_date) WHERE deleted = 0 AND kind = 'production';
CREATE UNIQUE INDEX IF NOT EXISTS expenses_no_uq ON expenses(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_expenses_date ON expenses(expense_date);
CREATE INDEX IF NOT EXISTS idx_expenses_category ON expenses(category, expense_date);
CREATE UNIQUE INDEX IF NOT EXISTS payments_no_uq ON payments(lower(doc_no)) WHERE deleted = 0;
CREATE INDEX IF NOT EXISTS idx_payments_date ON payments(payment_date);
-- Every account balance is a sum over this index.
CREATE INDEX IF NOT EXISTS idx_payments_party ON payments(party_kind, party_id);
CREATE INDEX IF NOT EXISTS idx_payments_ref ON payments(ref_entity, ref_id);
"#;

/// The index batch for one application: the shared indexes plus its own.
fn indexes(app: Domain) -> String {
    let (sales, stock) = match app {
        Domain::Sales => (SALES_INDEXES, ""),
        Domain::Stock => ("", STOCK_INDEXES),
        // Serving everything means carrying every table, so every index is
        // wanted; each statement is `IF NOT EXISTS`, so the two lists together
        // are as safe to run as either alone.
        Domain::All => (SALES_INDEXES, STOCK_INDEXES),
        // `Shared` is a column tag, not an application. Nothing opens a
        // database as `Shared`, but treat it as "shared tables only".
        Domain::Shared => ("", ""),
    };
    format!("{SHARED_INDEXES}{sales}{stock}")
}

/// Add registry columns an existing table does not have yet.
///
/// `CREATE TABLE IF NOT EXISTS` creates missing tables but never touches the
/// column list of one that is already there, so a database made by an older
/// build keeps its old columns until they are added here. Run on every open
/// rather than inside one migration step, so a database stays in step with the
/// registry no matter which version it was stamped with.
fn add_missing_columns(conn: &Connection, def: &EntityDef) -> ApiResult<()> {
    let existing: Vec<String> = {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", def.table()))?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        rows.collect::<Result<_, _>>()?
    };
    // No rows means the table does not exist; creating it is the other path.
    if existing.is_empty() {
        return Ok(());
    }
    for c in def.all_columns() {
        if existing.iter().any(|name| name == c.name) {
            continue;
        }
        // SQLite can only add a column that is nullable or has a default, which
        // business columns always are. A metadata column can never be missing
        // from a table the registry built, but fall back to nullable if one is.
        let extra = column_extra(c.name);
        let extra = if extra.contains("DEFAULT") { extra } else { "" };
        log::info!("adding column {}.{}", def.table(), c.name);
        conn.execute_batch(&format!(
            "ALTER TABLE {} ADD COLUMN {} {}{};",
            def.table(),
            c.name,
            sqlite_type(c.kind),
            extra
        ))?;
    }
    Ok(())
}

pub fn migrate(conn: &Connection, app: Domain) -> ApiResult<()> {
    conn.execute_batch(LOCAL_TABLES)?;
    let indexes = indexes(app);
    let current: i64 = conn.query_row("SELECT coalesce(max(version), 0) FROM schema_migrations", [], |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(ApiError::new(
            "DB_VERSION",
            "این پایگاه داده با نسخه جدیدتر برنامه ساخته شده است. لطفاً برنامه را به‌روزرسانی کنید.",
        ));
    }
    // Bring the database in line with the registry, on every open rather than
    // inside a numbered step. The registry is the description of the schema, so
    // a table or column it gained should appear whether this database was made
    // last year or this morning — a feature that adds a table must not also
    // have to remember to bump `SCHEMA_VERSION`, because forgetting leaves a
    // database that cannot be opened at all.
    //
    // All three statements are idempotent, so this costs a handful of PRAGMAs
    // on a database that is already current.
    //
    // Tables the registry no longer lists are left alone: dropping one would
    // destroy rows a device may still be holding unsynchronized.
    let tx = conn.unchecked_transaction()?;
    for def in entities_for(app) {
        tx.execute_batch(&create_entity_table(def))?;
        add_missing_columns(&tx, def)?;
    }
    tx.execute_batch(&indexes)?;

    // `device` is not an entity -- it describes this computer, never the shop
    // -- so the loop above does not reach it and a column added to it has to
    // be added here. Asked for first, because SQLite has no
    // `ADD COLUMN IF NOT EXISTS` and adding one twice is an error.
    let has_reader: i64 =
        tx.query_row("SELECT count(*) FROM pragma_table_info('device') WHERE name = 'nfc_reader'", [], |r| r.get(0))?;
    if has_reader == 0 {
        tx.execute_batch("ALTER TABLE device ADD COLUMN nfc_reader TEXT;")?;
    }

    // The version is still recorded: it is what stops an older build from
    // opening a database it does not understand, and what `backup::verify`
    // checks. Steps that transform *data* rather than shape belong here.
    for version in (current + 1)..=SCHEMA_VERSION {
        tx.execute(
            "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
            params![version, crate::util::now_ts()],
        )?;
    }
    tx.commit()?;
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
        let conn = open_memory(Domain::Sales).unwrap();
        for def in entities_for(Domain::Sales) {
            let n: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [def.table()], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "missing table {}", def.table());
        }
        // idempotent
        migrate(&conn, Domain::Sales).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    /// Each application materializes its own half of the registry and nothing
    /// else, and the index batch only names tables that exist.
    #[test]
    fn each_application_creates_only_its_own_tables() {
        for (app, present, absent) in [
            (Domain::Sales, "invoices", "stock_movements"),
            (Domain::Stock, "users", "invoices"),
        ] {
            let conn = open_memory(app).unwrap();
            let table_count = |name: &str| -> i64 {
                conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [name], |r| r.get(0))
                    .unwrap()
            };
            assert_eq!(table_count(present), 1, "{app:?} should have {present}");
            assert_eq!(table_count(absent), 0, "{app:?} should not have {absent}");
            for def in entities_for(app) {
                assert_eq!(table_count(def.table()), 1, "{app:?} missing {}", def.table());
            }
        }
    }

    #[test]
    fn upsert_and_read_roundtrip_types() {
        let conn = open_memory(Domain::Sales).unwrap();
        let def = entity("invoices").unwrap();
        let mut row = Map::new();
        row.insert("id".into(), Value::from("i1"));
        row.insert("version".into(), Value::from(0));
        row.insert("created_at".into(), Value::from("t"));
        row.insert("updated_at".into(), Value::from("t"));
        row.insert("deleted".into(), Value::Bool(false));
        row.insert("bat_voltage".into(), serde_json::json!(48.5));
        row.insert("amount".into(), Value::from(15000));
        upsert_row(&conn, def, &row, "pending", None).unwrap();
        upsert_row(&conn, def, &row, "synced", Some(7)).unwrap();
        let back = get_row(&conn, "invoices", "i1").unwrap().unwrap();
        assert_eq!(back["deleted"], Value::Bool(false));
        assert_eq!(back["bat_voltage"], serde_json::json!(48.5));
        assert_eq!(back["amount"], Value::from(15000));
        let seq: i64 = conn.query_row("SELECT server_seq FROM invoices WHERE id='i1'", [], |r| r.get(0)).unwrap();
        assert_eq!(seq, 7);
        assert_eq!(get_sync_state(&conn, "invoices", "i1").unwrap().as_deref(), Some("synced"));
    }

    /// The shape that broke a shop's database: already stamped with the current
    /// version, but missing a table the registry gained afterwards. Nothing in
    /// the numbered steps would have run, and the index batch then failed on a
    /// table that did not exist, so the application would not open at all.
    #[test]
    fn creates_a_table_the_registry_gained_after_the_last_stamp() {
        let conn = open_memory(Domain::Sales).unwrap();
        conn.execute_batch("DROP TABLE repair_problems; DROP TABLE repair_jobs;").unwrap();
        // The database still claims to be fully migrated, exactly as a shop's
        // would after upgrading to a build that added the tables.
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);

        migrate(&conn, Domain::Sales).unwrap();

        for table in ["repair_jobs", "repair_problems"] {
            let n: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [table], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "{table} should have been created");
        }
        // And the indexes that name those tables were applied, not skipped.
        let idx: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_repairs_kind'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(idx, 1);
    }

    /// The shape an older build left behind: `customers` without the columns the
    /// invoice model added, and `schema_migrations` already stamped, because an
    /// earlier version of this migration created the new tables but never
    /// touched the existing one.
    #[test]
    fn adds_columns_an_older_database_is_missing() {
        let conn = open_memory(Domain::Sales).unwrap();
        conn.execute_batch(
            "DROP TABLE customers;
             CREATE TABLE customers (
               id TEXT PRIMARY KEY NOT NULL, version INTEGER NOT NULL DEFAULT 0,
               created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
               created_by TEXT, updated_by TEXT, origin_device TEXT,
               deleted INTEGER NOT NULL DEFAULT 0,
               code TEXT, full_name TEXT, father_name TEXT, phone TEXT, phone2 TEXT,
               national_id TEXT, address TEXT, notes TEXT,
               sync_state TEXT NOT NULL DEFAULT 'pending', server_seq INTEGER NOT NULL DEFAULT 0
             );
             INSERT INTO customers(id, version, created_at, updated_at, deleted, full_name, phone)
               VALUES ('c1', 3, 't', 't', 0, 'احمد', '0700123456');",
        )
        .unwrap();

        migrate(&conn, Domain::Sales).unwrap();

        // Every registry column is now selectable, and the row is untouched.
        let def = entity("customers").unwrap();
        let cols: Vec<&str> = def.all_columns().map(|c| c.name).collect();
        let back = query_one(
            &conn,
            &format!("SELECT {} FROM customers WHERE id = 'c1'", cols.join(", ")),
            &[],
            Some(def),
        )
        .unwrap()
        .unwrap();
        assert_eq!(back["full_name"], Value::from("احمد"));
        assert_eq!(back["version"], Value::from(3), "existing data must survive");
        assert_eq!(back["grandfather_name"], Value::Null);
        assert_eq!(back["province"], Value::Null);

        // And it stays repaired: running again changes nothing.
        migrate(&conn, Domain::Sales).unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT count(*) FROM customers", &[]).unwrap(), 1);
    }

    /// A database made by an older build must gain the new tables rather than be
    /// recreated: the shop's existing rows have to survive the upgrade.
    #[test]
    fn upgrades_an_older_database_in_place() {
        let conn = open_memory(Domain::Sales).unwrap();
        // Pretend this database stopped at version 1 and never saw `invoices`.
        conn.execute("DELETE FROM schema_migrations WHERE version = 2", []).unwrap();
        conn.execute_batch("DROP TABLE invoices").unwrap();
        conn.execute(
            "INSERT INTO customers(id, version, created_at, updated_at, deleted, full_name, phone)
             VALUES ('c1', 1, 't', 't', 0, 'احمد', '0700123456')",
            [],
        )
        .unwrap();

        migrate(&conn, Domain::Sales).unwrap();

        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let n: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='invoices'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "the upgrade must create the invoices table");
        assert_eq!(scalar_i64(&conn, "SELECT count(*) FROM customers", &[]).unwrap(), 1);
    }

    /// The repair has to happen on the path the application actually takes:
    /// `open` an existing encrypted file, which migrates it.
    #[test]
    fn reopening_an_older_file_repairs_its_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nano.db");
        let key = "33".repeat(32);
        {
            // A file left by a build that did not know the new columns.
            let conn = open(&path, &key, Domain::Sales).unwrap();
            conn.execute_batch(
                "DROP TABLE customers;
                 CREATE TABLE customers (
                   id TEXT PRIMARY KEY NOT NULL, version INTEGER NOT NULL DEFAULT 0,
                   created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
                   created_by TEXT, updated_by TEXT, origin_device TEXT,
                   deleted INTEGER NOT NULL DEFAULT 0,
                   code TEXT, full_name TEXT, father_name TEXT, phone TEXT, phone2 TEXT,
                   national_id TEXT, address TEXT, notes TEXT,
                   sync_state TEXT NOT NULL DEFAULT 'pending', server_seq INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO customers(id, version, created_at, updated_at, deleted, full_name, phone)
                   VALUES ('c1', 1, 't', 't', 0, 'احمد', '0700123456');",
            )
            .unwrap();
        }

        let conn = open(&path, &key, Domain::Sales).unwrap();
        let back = get_row(&conn, "customers", "c1").unwrap().unwrap();
        assert_eq!(back["full_name"], Value::from("احمد"));
        assert_eq!(back["province"], Value::Null);
        assert_eq!(back["grandfather_name"], Value::Null);
    }

    #[test]
    fn encrypted_file_requires_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nano.db");
        let key = "11".repeat(32);
        {
            let conn = open(&path, &key, Domain::Sales).unwrap();
            conn.execute("INSERT INTO counters(name, value) VALUES ('x', 1)", []).unwrap();
        }
        assert!(open(&path, &"22".repeat(32), Domain::Sales).is_err());
        let conn = open(&path, &key, Domain::Sales).unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT value FROM counters WHERE name='x'", &[]).unwrap(), 1);
        // File must not contain the plaintext SQLite header.
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
    }
}
