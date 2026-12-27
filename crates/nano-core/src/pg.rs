//! The online database, reached directly over the PostgreSQL protocol.
//!
//! NANO's sync protocol has always had two halves: the device half in
//! [`crate::sync`], and a server half that decides what is allowed to land.
//! This module is that server half, running inside the shop's own computer and
//! talking to Supabase with no service of ours in between.
//!
//! Everything above it is unchanged — the outbox, group merging, conflict
//! storage and restore recovery are the same code the HTTP transport uses, so
//! only the four [`Transport`] methods are implemented here.
//!
//! # What this costs
//!
//! The connection string, password included, is compiled into the installer.
//! Anyone holding the `.exe` can read it out and get whatever the database
//! role may do. There is no device key check worth the name here: the caller
//! already holds the credentials. `devices` rows are still written and still
//! honoured, because `origin_device` and revocation remain useful for tracing
//! which computer wrote what — but revocation cannot keep out someone who has
//! extracted the password.
//!
//! That trade was made deliberately. A publishable key with row-level security
//! ([`crate::sync::SupabaseTransport`]) is the alternative that does not ship a
//! password, and it is the safer one.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use nano_shared::permissions::has_permission;
use nano_shared::sync::*;
use nano_shared::{entities_for, entity, validate_row, Domain, EntityDef, Permission, SYNC_PROTOCOL_VERSION};
use postgres::{Client, Transaction};
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::sync::{Transport, TransportFactory};

/// Largest page this transport will build, matching the server's limit. An
/// attachment carries a base64 image, so a full page of them would be far
/// larger than the rest.
const MAX_PULL_BYTES: usize = 8 * 1024 * 1024;
const MAX_PULL: i64 = 1000;
const MAX_GROUPS_PER_PUSH: usize = 200;

/// The online database, compiled in (`NANO_DATABASE_URL`) so no shop ever
/// types a connection string. Absent in a development build, where the
/// synchronization page still accepts one by hand.
pub fn builtin_database_url() -> Option<String> {
    let url = option_env!("NANO_DATABASE_URL").unwrap_or("").trim();
    (!url.is_empty()).then(|| url.to_string())
}

/// True for a string this transport can open, rather than an HTTP address.
pub fn is_postgres_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("postgres://") || u.starts_with("postgresql://")
}

fn db_err(e: postgres::Error) -> ApiError {
    ApiError::new("SYNC_UNAVAILABLE", friendly_db_error(&e))
}

// ---------------------------------------------------------------------------
// Connecting
// ---------------------------------------------------------------------------

/// Accepts any certificate, checking only that the handshake signatures match
/// the key the server presented — libpq's `sslmode=require`.
///
/// Supabase signs its endpoints with a private authority that is not in the
/// public root store, and this build has no copy of it to verify against. The
/// traffic is encrypted; the server is not identified. That is a smaller hole
/// than the one already accepted above: the password this would protect is
/// readable in the installer either way.
#[derive(Debug)]
struct EncryptOnly(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for EncryptOnly {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn connect(url: &str) -> ApiResult<Client> {
    // The provider is handed to the builder rather than installed globally:
    // `install_default` quietly does nothing when another crate got there
    // first, which would leave this config built on someone else's choice.
    #[allow(deprecated)] // ring has no post-quantum suites; it is what this build links.
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls_config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| ApiError::new("SYNC_UNAVAILABLE", format!("TLS: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(EncryptOnly(provider)))
        .with_no_client_auth();

    let config: postgres::Config = url
        .parse()
        .map_err(|e| ApiError::validation("server_url", format!("رشته اتصال پایگاه داده معتبر نیست: {e}")))?;
    config
        .connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls_config))
        // `friendly_db_error`, not `{e}`: a connection the database itself
        // refuses -- a wrong password, a database that is not there, no
        // connection left in the pool -- comes back as a `DbError`, and that
        // type's `Display` is the two words "db error" with every useful
        // thing inside it. A shop told "db error" can do nothing with it, and
        // neither can anyone they telephone.
        .map_err(|e| ApiError::new("SYNC_UNAVAILABLE", format!("اتصال به پایگاه داده آنلاین ممکن نشد: {}", friendly_db_error(&e))))
}

// ---------------------------------------------------------------------------
// The transport
// ---------------------------------------------------------------------------

/// Which computer is writing. Kept for `origin_device` and revocation, not as
/// a access check — see the module note.
struct Device {
    id: uuid::Uuid,
    bootstrap: bool,
}

pub struct PgTransport {
    client: Mutex<Client>,
    token: Option<String>,
    domain: Domain,
}

impl PgTransport {
    pub fn new(url: &str, token: Option<String>, domain: Domain) -> ApiResult<Self> {
        Ok(Self { client: Mutex::new(connect(url)?), token, domain })
    }

    /// The device row this token belongs to, refusing a revoked computer so an
    /// administrator can still cut one off from the shop's own side.
    fn device(&self, client: &mut Client) -> ApiResult<Device> {
        let token = self
            .token
            .as_deref()
            .ok_or_else(|| ApiError::new("DEVICE_UNAUTHORIZED", "کلید دستگاه پیدا نشد. لطفاً دستگاه را دوباره ثبت کنید."))?;
        let row = client
            .query_opt(
                "SELECT id, bootstrap, revoked_at IS NOT NULL FROM devices WHERE token_hash = $1",
                &[&crate::util::hash_token(token)],
            )
            .map_err(db_err)?
            .ok_or_else(|| ApiError::new("DEVICE_UNAUTHORIZED", "این کمپیوتر در سرور ثبت نیست. لطفاً دوباره ثبت کنید."))?;
        if row.get::<_, bool>(2) {
            return Err(ApiError::new("DEVICE_REVOKED", "دسترسی این کمپیوتر لغو شده است."));
        }
        client
            .execute("UPDATE devices SET last_seen_at = now() WHERE id = $1", &[&row.get::<_, uuid::Uuid>(0)])
            .map_err(db_err)?;
        Ok(Device { id: row.get(0), bootstrap: row.get(1) })
    }
}

impl Transport for PgTransport {
    fn health(&self) -> ApiResult<HealthResponse> {
        let mut client = self.client.lock().unwrap();
        client.query_one("SELECT 1", &[]).map_err(db_err)?;
        Ok(HealthResponse {
            status: "ok".into(),
            protocol: SYNC_PROTOCOL_VERSION,
            server_time: chrono::Utc::now().to_rfc3339(),
        })
    }

    fn register(&self, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
        let mut client = self.client.lock().unwrap();
        register(&mut client, req)
    }

    fn push(&self, req: &PushRequest) -> ApiResult<PushResponse> {
        if req.protocol != SYNC_PROTOCOL_VERSION {
            return Err(ApiError::bad_request("نسخه پروتکل همگام‌سازی پشتیبانی نمی‌شود"));
        }
        if req.groups.len() > MAX_GROUPS_PER_PUSH {
            return Err(ApiError::bad_request("تعداد تغییرات ارسالی بیش از حد مجاز است"));
        }
        let mut client = self.client.lock().unwrap();
        let device = self.device(&mut client)?;
        if req.device_id != device.id.to_string() {
            return Err(ApiError::new("DEVICE_UNAUTHORIZED", "شناسه دستگاه با کلید آن مطابقت ندارد"));
        }
        let mut tx = client.transaction().map_err(db_err)?;
        // Serialise writers so server_seq values become visible in order.
        tx.execute("SELECT pg_advisory_xact_lock(7003)", &[]).map_err(db_err)?;
        tx.batch_execute("SET CONSTRAINTS ALL DEFERRED").map_err(db_err)?;
        let mut chain = HashMap::new();
        let mut results = Vec::with_capacity(req.groups.len());
        for group in &req.groups {
            results.push(apply_group(&mut tx, &device, group, &mut chain, self.domain).map_err(db_err)?);
        }
        tx.commit().map_err(db_err)?;
        Ok(PushResponse { results })
    }

    fn pull(&self, cursor: i64, limit: u32) -> ApiResult<PullResponse> {
        let mut client = self.client.lock().unwrap();
        self.device(&mut client)?;
        let limit = (limit as i64).clamp(1, MAX_PULL);
        let mut all: Vec<ServerRow> = Vec::new();
        for def in entities_for(self.domain) {
            let sql = format!(
                "SELECT t.server_seq, row_to_json(t)::jsonb - 'server_seq' FROM {} t WHERE t.server_seq > $1 ORDER BY t.server_seq LIMIT $2",
                def.table()
            );
            for r in client.query(&sql, &[&cursor, &(limit + 1)]).map_err(db_err)? {
                all.push(ServerRow { entity: def.name.into(), server_seq: r.get(0), row: r.get::<_, Value>(1) });
            }
        }
        all.sort_by_key(|r| r.server_seq);
        let mut has_more = all.len() as i64 > limit;
        all.truncate(limit as usize);
        // Cut the page short when the rows are large. At least one row always
        // goes out, or a device holding a big attachment could never progress.
        let mut bytes = 0usize;
        if let Some(n) = all.iter().position(|r| {
            bytes += r.row.to_string().len();
            bytes > MAX_PULL_BYTES
        }) {
            let keep = n.max(1);
            if keep < all.len() {
                all.truncate(keep);
                has_more = true;
            }
        }
        let next_cursor = all.last().map(|r| r.server_seq).unwrap_or(cursor);
        let latest: i64 = client
            .query_one("SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM nano_change_seq", &[])
            .map_err(db_err)?
            .get(0);
        let epoch: Option<String> = client
            .query_opt("SELECT value FROM nano_meta WHERE key = 'epoch'", &[])
            .map_err(db_err)?
            .map(|r| r.get(0));
        Ok(PullResponse { changes: all, next_cursor, has_more, latest_seq: Some(latest), epoch })
    }
}

/// The production transport for a given application.
pub fn pg_factory(domain: Domain) -> TransportFactory {
    Box::new(move |url, token| Ok(Box::new(PgTransport::new(url, token, domain)?) as Box<dyn Transport>))
}

// ---------------------------------------------------------------------------
// Registering a computer
// ---------------------------------------------------------------------------

fn register(client: &mut Client, req: &RegisterRequest) -> ApiResult<RegisterResponse> {
    let device_id = uuid::Uuid::parse_str(&req.device_id).map_err(|_| ApiError::bad_request("شناسه دستگاه نامعتبر است"))?;
    let name = req.device_name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(ApiError::bad_request("نام دستگاه الزامی است"));
    }
    let mut tx = client.transaction().map_err(db_err)?;
    tx.execute("SELECT pg_advisory_xact_lock(7002)", &[]).map_err(db_err)?;
    let users: i64 = tx.query_one("SELECT count(*) FROM users WHERE NOT deleted", &[]).map_err(db_err)?.get(0);
    let server_empty = users == 0;

    // With the credentials already in hand there is nothing for a bootstrap
    // token to protect, so the first computer on an empty database may simply
    // register. Afterwards an administrator's password is still required, so
    // joining a shop that already has data proves who you are.
    let registered_by = match (&req.admin_username, &req.admin_password) {
        (Some(u), Some(p)) => verify_admin(&mut tx, u, p)?.to_string(),
        _ if server_empty => "bootstrap".to_string(),
        _ => return Err(ApiError::bad_request("اطلاعات ورود مدیر لازم است")),
    };
    let bootstrap = registered_by == "bootstrap";

    let existing = tx.query_opt("SELECT code FROM devices WHERE id = $1", &[&device_id]).map_err(db_err)?;
    let code = match (&existing, &req.requested_code) {
        (Some(r), _) => r.get::<_, String>(0),
        // A computer that has already written invoices asks to keep its code,
        // so the numbers it issues next carry on from the ones it issued
        // before. When that code is free it keeps it.
        //
        // When it is not -- which is every computer but the first, if each was
        // set up on its own and they all became `D01` -- it is given a free
        // one instead of being turned away. Refusing was right while each
        // computer was its own shop: two computers answering to `D01` would
        // have issued the same invoice numbers forever. It is wrong when they
        // are being brought together, because it leaves the shop with no way
        // in at all.
        //
        // Invoice numbers already printed on paper are not touched: they are
        // a record of what was handed to a customer, not a key. Numbers issued
        // from here carry the new code and stop colliding. Numbers issued
        // before the merge may repeat, and are left to -- a search by invoice
        // number returns both, which is the truth of what happened.
        (None, Some(code)) => {
            if code.len() > 8 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(ApiError::bad_request("کد دستگاه نامعتبر است"));
            }
            match tx.query_opt("SELECT 1 FROM devices WHERE code = $1", &[code]).map_err(db_err)?.is_some() {
                false => code.clone(),
                true => next_free_code(&mut tx)?,
            }
        }
        (None, None) => next_free_code(&mut tx)?,
    };
    let token = crate::util::new_token();
    tx.execute(
        "INSERT INTO devices (id, name, code, token_hash, bootstrap, registered_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, token_hash = excluded.token_hash,
           revoked_at = NULL, registered_by = excluded.registered_by, bootstrap = devices.bootstrap OR excluded.bootstrap",
        &[&device_id, &name, &code, &crate::util::hash_token(&token), &bootstrap, &registered_by],
    )
    .map_err(db_err)?;
    tx.execute(
        "INSERT INTO server_events (event, device_id, details) VALUES ('device.registered', $1, $2)",
        &[&device_id, &json!({ "name": name, "code": code, "by": registered_by })],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(RegisterResponse { device_id: req.device_id.clone(), device_code: code, device_token: token, server_empty })
}

/// The next device code nobody holds: D01, D02, and so on.
///
/// Counted from how many devices there are rather than from the highest code,
/// then stepped until one is free -- a shop that removes a computer leaves a
/// gap, and the gap is worth reusing.
fn next_free_code(tx: &mut Transaction<'_>) -> ApiResult<String> {
    let mut n: i64 = tx.query_one("SELECT count(*) FROM devices", &[]).map_err(db_err)?.get(0);
    loop {
        n += 1;
        let candidate = format!("D{n:02}");
        if tx.query_opt("SELECT 1 FROM devices WHERE code = $1", &[&candidate]).map_err(db_err)?.is_none() {
            return Ok(candidate);
        }
    }
}

fn verify_admin(tx: &mut Transaction<'_>, username: &str, password: &str) -> ApiResult<uuid::Uuid> {
    let row = tx
        .query_opt(
            "SELECT id, password_hash, role FROM users WHERE lower(username) = lower($1) AND active AND NOT deleted",
            &[&username],
        )
        .map_err(db_err)?
        .ok_or_else(|| ApiError::new("UNAUTHORIZED", "نام کاربری یا رمز عبور نادرست است"))?;
    if !crate::auth::verify_password(password, row.get::<_, &str>(1)) {
        return Err(ApiError::new("UNAUTHORIZED", "نام کاربری یا رمز عبور نادرست است"));
    }
    if row.get::<_, &str>(2) != "admin" {
        return Err(ApiError::new("FORBIDDEN", "فقط مدیر می‌تواند کمپیوتر جدید را ثبت کند"));
    }
    Ok(row.get(0))
}

// ---------------------------------------------------------------------------
// Applying a group
//
// Ported from the axum server, which is the only other implementation of these
// rules. Each group runs inside a savepoint: rows are validated with the
// shared rules, the author's permission is checked, optimistic concurrency is
// enforced on `version`, business rules are re-checked against the central
// data, and deferred foreign keys are verified. If anything fails the
// savepoint is rolled back and nothing from that group is stored.
// ---------------------------------------------------------------------------

fn cols(def: &EntityDef) -> String {
    def.all_columns().map(|c| c.name).chain(std::iter::once("server_seq")).collect::<Vec<_>>().join(", ")
}

fn current_row(tx: &mut Transaction<'_>, def: &EntityDef, id: &str) -> Result<Option<(Value, i64, i64)>, postgres::Error> {
    let sql = format!(
        "SELECT row_to_json(t)::jsonb - 'server_seq', t.version, t.server_seq FROM {} t WHERE t.id::text = $1 FOR UPDATE",
        def.table()
    );
    Ok(tx.query_opt(&sql, &[&id])?.map(|r| (r.get::<_, Value>(0), r.get::<_, i64>(1), r.get::<_, i64>(2))))
}

fn server_copy(tx: &mut Transaction<'_>, entity_name: &str, id: &str) -> Option<ServerRow> {
    let def = entity(entity_name)?;
    current_row(tx, def, id)
        .ok()
        .flatten()
        .map(|(row, _, seq)| ServerRow { entity: entity_name.into(), server_seq: seq, row })
}

fn author_can(
    tx: &mut Transaction<'_>,
    device: &Device,
    author: &str,
    entity_name: &str,
    perm: Permission,
) -> Result<bool, postgres::Error> {
    if perm == Permission::None {
        return Ok(true);
    }
    if author == "system" {
        // Only the first computer may create the initial administrator and settings.
        return Ok(device.bootstrap && matches!(entity_name, "users" | "settings"));
    }
    let row = tx.query_opt("SELECT role, permissions FROM users WHERE id::text = $1 AND active AND NOT deleted", &[&author])?;
    Ok(match row {
        Some(r) => has_permission(r.get::<_, &str>(0), r.get::<_, Option<&str>>(1), perm),
        None => false,
    })
}

fn friendly_db_error(e: &postgres::Error) -> String {
    if let Some(db) = e.as_db_error() {
        let c = db.constraint().unwrap_or("");
        return match c {
            "invoices_chassis_uq" => "برای این شماره شاسی در سرور قبلاً فاکتور صادر شده است".into(),
            "users_username_uq" => "این نام کاربری در سرور قبلاً ثبت شده است".into(),
            "invoices_invoice_no_uq" => "شماره فاکتور تکراری است (کد دستگاه را بررسی کنید)".into(),
            _ if db.code().code().starts_with("23") => format!("قواعد یکپارچگی داده رعایت نشده است ({c})"),
            // The two a shop actually meets, named so the message says what
            // to do rather than what went wrong.
            "" if db.code().code() == "28P01" => {
                "رمز پایگاه داده آنلاین نادرست است. این رمز در خود برنامه تنظیم شده، پس نسخه‌ای با رمز درست لازم است.".into()
            }
            "" if db.code().code() == "53300" => {
                "ظرفیت اتصال پایگاه داده آنلاین پر است. کمی بعد دوباره تلاش کنید.".into()
            }
            // The code as well as the message: `db.message()` alone is often
            // the same sentence for several different faults.
            _ => format!("خطای پایگاه داده [{}]: {}", db.code().code(), db.message()),
        };
    }
    format!("ارتباط با پایگاه داده آنلاین برقرار نشد: {e}")
}

fn check_business_rules(tx: &mut Transaction<'_>, group: &ChangeGroup) -> Result<Option<String>, postgres::Error> {
    for c in &group.changes {
        // An attachment names its owner by id but cannot carry a foreign key,
        // because the owner is either a customer or an invoice. Checking it
        // here keeps orphan images out of the central database.
        if c.entity == "attachments" {
            let owner_entity = c.row.get("owner_entity").and_then(Value::as_str).unwrap_or("");
            let owner_id = c.row.get("owner_id").and_then(Value::as_str).unwrap_or("");
            let sql = match owner_entity {
                "customers" => "SELECT count(*) FROM customers WHERE id::text = $1",
                "invoices" => "SELECT count(*) FROM invoices WHERE id::text = $1",
                _ => return Ok(Some("نوع مالک تصویر معتبر نیست".into())),
            };
            let n: i64 = tx.query_one(sql, &[&owner_id])?.get(0);
            if n == 0 {
                return Ok(Some("رکورد مربوط به این تصویر در سرور پیدا نشد".into()));
            }
        }
        if c.entity == "users" {
            let admins: i64 = tx.query_one("SELECT count(*) FROM users WHERE role = 'admin' AND active AND NOT deleted", &[])?.get(0);
            if admins == 0 {
                return Ok(Some("حداقل یک مدیر فعال باید باقی بماند".into()));
            }
        }
    }
    Ok(None)
}

enum Outcome {
    Applied(Vec<AppliedRow>),
    Conflict(String, Vec<(String, String)>),
    Rejected(String, Vec<(String, String)>),
}

fn apply_inner(
    tx: &mut Transaction<'_>,
    device: &Device,
    group: &ChangeGroup,
    chain: &mut HashMap<(String, String), (i64, i64)>,
    domain: Domain,
) -> Result<Outcome, postgres::Error> {
    let touched: Vec<(String, String)> = group.changes.iter().map(|c| (c.entity.clone(), c.id.clone())).collect();
    let mut applied = Vec::new();
    let mut local_chain = Vec::new();
    for c in &group.changes {
        // An entity this database does not hold is as unknown as one that does
        // not exist: accepting the row would fail the whole transaction instead
        // of rejecting one group.
        let def = match entity(&c.entity) {
            Some(def) if def.domain.belongs_to(domain) => def,
            _ => return Ok(Outcome::Rejected(format!("نوع رکورد ناشناخته: {}", c.entity), touched)),
        };
        let Some(obj) = c.row.as_object() else {
            return Ok(Outcome::Rejected("رکورد نامعتبر".into(), touched));
        };
        if obj.get("id").and_then(Value::as_str) != Some(c.id.as_str()) {
            return Ok(Outcome::Rejected("شناسه رکورد مطابقت ندارد".into(), touched));
        }
        // Only registry columns are accepted.
        let mut row: serde_json::Map<String, Value> =
            obj.iter().filter(|(k, _)| def.column(k).is_some()).map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Err(e) = validate_row(&c.entity, &Value::Object(row.clone())) {
            return Ok(Outcome::Rejected(format!("{}: {}", e.field, e.message), touched));
        }
        let author = row.get("updated_by").and_then(Value::as_str).unwrap_or("").to_string();
        if !author_can(tx, device, &author, &c.entity, def.write_permission)? {
            return Ok(Outcome::Rejected(format!("کاربر صلاحیت ثبت این تغییر را ندارد ({})", c.entity), touched));
        }

        let key = (c.entity.clone(), c.id.clone());
        let base = match chain.get(&key) {
            Some((orig, new)) if *orig == c.base_version => *new,
            _ => c.base_version,
        };
        let current = current_row(tx, def, &c.id)?;
        let seq: i64 = tx.query_one("SELECT nextval('nano_change_seq')", &[])?.get(0);
        let new_version = match &current {
            None if base == 0 => {
                row.insert("version".into(), json!(1));
                row.insert("origin_device".into(), json!(device.id.to_string()));
                row.insert("server_seq".into(), json!(seq));
                let sql = format!(
                    "INSERT INTO {t} ({c}) SELECT {c} FROM json_populate_record(null::{t}, $1::json)",
                    t = def.table(),
                    c = cols(def)
                );
                tx.execute(&sql, &[&Value::Object(row)])?;
                1
            }
            None => return Ok(Outcome::Rejected("این رکورد در سرور وجود ندارد".into(), touched)),
            Some((_, v, _)) if *v != base => {
                return Ok(Outcome::Conflict("این رکورد در کمپیوتر دیگری تغییر کرده است".into(), touched))
            }
            Some((cur, v, seq_now)) => {
                if def.insert_only {
                    // Append-only rows are immutable; an identical re-send is accepted.
                    applied.push(AppliedRow { entity: c.entity.clone(), id: c.id.clone(), version: *v, server_seq: *seq_now });
                    continue;
                }
                let nv = v + 1;
                // Creation metadata can never be changed by a client.
                for k in ["created_at", "created_by", "origin_device"] {
                    row.insert(k.into(), cur.get(k).cloned().unwrap_or(Value::Null));
                }
                row.insert("version".into(), json!(nv));
                row.insert("server_seq".into(), json!(seq));
                let sql = format!(
                    "UPDATE {t} SET ({c}) = (SELECT {c} FROM json_populate_record(null::{t}, $1::json)) WHERE id::text = $2",
                    t = def.table(),
                    c = cols(def)
                );
                tx.execute(&sql, &[&Value::Object(row), &c.id])?;
                nv
            }
        };
        local_chain.push((key, c.base_version, new_version));
        applied.push(AppliedRow { entity: c.entity.clone(), id: c.id.clone(), version: new_version, server_seq: seq });
    }
    tx.batch_execute("SET CONSTRAINTS ALL IMMEDIATE")?;
    tx.batch_execute("SET CONSTRAINTS ALL DEFERRED")?;
    if let Some(msg) = check_business_rules(tx, group)? {
        return Ok(Outcome::Rejected(msg, touched));
    }
    for (key, orig, new) in local_chain {
        chain.insert(key, (orig, new));
    }
    Ok(Outcome::Applied(applied))
}

fn apply_group(
    tx: &mut Transaction<'_>,
    device: &Device,
    group: &ChangeGroup,
    chain: &mut HashMap<(String, String), (i64, i64)>,
    domain: Domain,
) -> Result<GroupResult, postgres::Error> {
    let mut sp = tx.savepoint("nano_group")?;
    let outcome = apply_inner(&mut sp, device, group, chain, domain);
    let (status, message, touched) = match outcome {
        Ok(Outcome::Applied(applied)) => {
            sp.commit()?;
            return Ok(GroupResult {
                group_id: group.group_id.clone(),
                status: GroupStatus::Applied,
                message: None,
                applied,
                server_rows: vec![],
            });
        }
        Ok(Outcome::Conflict(m, t)) => (GroupStatus::Conflict, m, t),
        Ok(Outcome::Rejected(m, t)) => (GroupStatus::Rejected, m, t),
        Err(e) => {
            let msg = friendly_db_error(&e);
            let t = group.changes.iter().map(|c| (c.entity.clone(), c.id.clone())).collect();
            (GroupStatus::Rejected, msg, t)
        }
    };
    sp.rollback()?;
    // Current server copies of every touched row, so the device can show both.
    let mut server_rows = Vec::new();
    for (ent, id) in touched {
        if let Some(r) = server_copy(tx, &ent, &id) {
            server_rows.push(r);
        }
    }
    Ok(GroupResult { group_id: group.group_id.clone(), status, message: Some(message), applied: vec![], server_rows })
}
