use std::sync::Arc;

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_postgres_rustls::MakeRustlsConnect;

pub const MIGRATIONS: &[(i32, &str)] = &[
    (1, include_str!("../migrations/001_initial.sql")),
    (2, include_str!("../migrations/002_epoch.sql")),
    (3, include_str!("../migrations/003_invoice_model.sql")),
    (4, include_str!("../migrations/004_invoice_currency.sql")),
    (5, include_str!("../migrations/005_repairs.sql")),
    (6, include_str!("../migrations/006_lock_down_public_schema.sql")),
    (7, include_str!("../migrations/007_shared_customers.sql")),
    (8, include_str!("../migrations/008_nfc_card.sql")),
];

/// How the database certificate is checked.
///
/// These mirror libpq's `sslmode` values, which `tokio_postgres` itself does
/// not understand: its own `sslmode` only reaches as far as "must TLS be
/// used", never "is the certificate any good". So the strictness lives in its
/// own variable while the URL keeps `sslmode=require`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Strictness {
    /// Verify the chain and the hostname. The default.
    VerifyFull,
    /// Encrypt, but accept any certificate. No protection against a machine
    /// in the middle of the connection presenting its own.
    Require,
}

impl Strictness {
    fn from_env() -> Result<Self, String> {
        match std::env::var("NANO_DB_SSL").as_deref().map(str::trim) {
            Err(_) | Ok("") | Ok("verify-full") | Ok("verify-ca") => Ok(Self::VerifyFull),
            Ok("require") => Ok(Self::Require),
            Ok(other) => Err(format!(
                "NANO_DB_SSL: expected `verify-full` or `require`, got `{other}`"
            )),
        }
    }
}

/// Trust anchors for the database connection: the public roots, plus whatever
/// `NANO_DB_CA_CERT` points at.
///
/// A managed provider often presents a certificate from its own authority —
/// Supabase signs both its direct and its pooler endpoints with a private
/// "Supabase Intermediate CA" — and that root is downloaded from the dashboard
/// rather than shipped with the world's browsers. Pointing the variable at the
/// downloaded `.crt` is what lets the name be verified instead of merely
/// encrypted.
fn root_store() -> Result<rustls::RootCertStore, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(path) = std::env::var("NANO_DB_CA_CERT").ok().filter(|p| !p.trim().is_empty()) {
        let pem = std::fs::read(&path).map_err(|e| format!("NANO_DB_CA_CERT ({path}): {e}"))?;
        let mut added = 0usize;
        for cert in rustls_pemfile::certs(&mut pem.as_slice()) {
            let cert = cert.map_err(|e| format!("NANO_DB_CA_CERT ({path}): {e}"))?;
            roots.add(cert).map_err(|e| format!("NANO_DB_CA_CERT ({path}): {e}"))?;
            added += 1;
        }
        if added == 0 {
            return Err(format!("NANO_DB_CA_CERT ({path}) holds no certificate"));
        }
        tracing::info!("loaded {added} extra database CA certificate(s) from {path}");
    }
    Ok(roots)
}

/// Checks the handshake signatures but not the certificate behind them, which
/// is what libpq calls `sslmode=require`: the traffic is encrypted, the server
/// is not identified.
#[derive(Debug)]
struct EncryptOnly(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for EncryptOnly {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub fn pool(url: &str) -> Result<Pool, String> {
    let pg: tokio_postgres::Config = url.parse().map_err(|e| format!("invalid DATABASE_URL: {e}"))?;

    // The provider is passed to the builder rather than installed process-wide:
    // `install_default` silently does nothing when something else got there
    // first, which would leave the config below built on another crate's choice.
    #[allow(deprecated)] // ring has no post-quantum suites; it is what this build links.
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS setup: {e}"))?;

    let tls_config = match Strictness::from_env()? {
        Strictness::VerifyFull => builder.with_root_certificates(root_store()?).with_no_client_auth(),
        Strictness::Require => {
            tracing::warn!(
                "NANO_DB_SSL=require: the database connection is encrypted but the server's \
                 certificate is NOT verified. Download the provider's CA certificate, point \
                 NANO_DB_CA_CERT at it and remove NANO_DB_SSL to verify properly."
            );
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(EncryptOnly(provider)))
                .with_no_client_auth()
        }
    };

    // The connector is offered, not forced: `sslmode` in the URL decides. The
    // libpq default of `prefer` keeps a plaintext PostgreSQL on the same
    // machine working, while a managed provider negotiates TLS. Put
    // `?sslmode=require` in the URL to refuse a plaintext connection outright.
    let tls = MakeRustlsConnect::new(tls_config);
    let mgr = Manager::from_config(pg, tls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
    Pool::builder(mgr).max_size(16).build().map_err(|e| e.to_string())
}
pub async fn migrate(pool: &Pool) -> Result<(), String> {
    let mut client = pool.get().await.map_err(|e| e.to_string())?;
    client
        .batch_execute("CREATE TABLE IF NOT EXISTS schema_migrations (version int PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())")
        .await
        .map_err(|e| e.to_string())?;
    for (version, sql) in MIGRATIONS {
        let tx = client.transaction().await.map_err(|e| e.to_string())?;
        tx.execute("SELECT pg_advisory_xact_lock(7001)", &[]).await.map_err(|e| e.to_string())?;
        let done = tx
            .query_opt("SELECT 1 FROM schema_migrations WHERE version = $1", &[version])
            .await
            .map_err(|e| e.to_string())?
            .is_some();
        if !done {
            tracing::info!("applying migration {version}");
            tx.batch_execute(sql).await.map_err(|e| format!("migration {version}: {e}"))?;
            tx.execute("INSERT INTO schema_migrations(version) VALUES ($1)", &[version]).await.map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MIGRATIONS;
    use std::collections::{HashMap, HashSet};

    /// Column names each migrated table ends up with, read straight out of the
    /// embedded SQL. Crude on purpose: it only has to see the names.
    fn declared_columns() -> HashMap<String, HashSet<String>> {
        const NOT_A_COLUMN: &[&str] = &["check", "constraint", "primary", "unique", "foreign", "exclude"];
        let mut out: HashMap<String, HashSet<String>> = HashMap::new();
        let sql: String = MIGRATIONS.iter().map(|(_, s)| *s).collect::<Vec<_>>().join("\n");

        // Strip line comments so a commented-out column is not counted.
        let sql: String = sql.lines().map(|l| l.split("--").next().unwrap_or("")).collect::<Vec<_>>().join("\n");

        let mut rest = sql.as_str();
        while let Some(i) = rest.find("CREATE TABLE ") {
            rest = &rest[i + "CREATE TABLE ".len()..];
            let Some(open) = rest.find('(') else { break };
            let table = rest[..open].trim().trim_start_matches("IF NOT EXISTS ").trim().to_string();
            // Walk to the matching parenthesis, so CHECK(...) does not end the body.
            let bytes = rest.as_bytes();
            let (mut depth, mut end) = (0usize, open);
            for (j, c) in bytes.iter().enumerate().skip(open) {
                match c {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = j;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let body = &rest[open + 1..end];
            let cols = out.entry(table).or_default();
            let (mut depth, mut start) = (0usize, 0usize);
            let mut parts: Vec<&str> = Vec::new();
            for (j, c) in body.char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    ',' if depth == 0 => {
                        parts.push(&body[start..j]);
                        start = j + 1;
                    }
                    _ => {}
                }
            }
            parts.push(&body[start..]);
            for part in parts {
                if let Some(name) = part.trim().split_whitespace().next() {
                    if !NOT_A_COLUMN.contains(&name.to_lowercase().as_str()) {
                        cols.insert(name.to_string());
                    }
                }
            }
            rest = &rest[end..];
        }

        // Columns added to an existing table later.
        let mut rest = sql.as_str();
        while let Some(i) = rest.find("ALTER TABLE ") {
            rest = &rest[i + "ALTER TABLE ".len()..];
            let Some(line_end) = rest.find(';') else { break };
            let stmt = &rest[..line_end];
            let mut words = stmt.split_whitespace();
            if let (Some(table), Some("ADD"), Some("COLUMN"), Some(col)) =
                (words.next(), words.next(), words.next(), words.next())
            {
                out.entry(table.to_string()).or_default().insert(col.to_string());
            }
            rest = &rest[line_end..];
        }
        out
    }

    /// `routes::check_schema` refuses to start the server when the PostgreSQL
    /// schema is missing anything the entity registry declares. That check needs
    /// a live database; this one catches the same drift at compile-and-test time,
    /// on every platform, the moment a column is added to the registry without a
    /// migration.
    /// Only the entities this server serves are checked. The registry also
    /// declares NANO Parts Manager's tables, which live in that application's
    /// own database and must never appear in these migrations.
    #[test]
    fn every_registry_column_has_a_migration() {
        let declared = declared_columns();
        for def in nano_shared::entities_for(crate::routes::SERVES) {
            let cols = declared
                .get(def.table())
                .unwrap_or_else(|| panic!("no CREATE TABLE for entity `{}` in the migrations", def.table()));
            for col in def.all_columns() {
                assert!(
                    cols.contains(col.name),
                    "`{}.{}` is in the entity registry but not in any migration",
                    def.table(),
                    col.name
                );
            }
            assert!(
                cols.contains("server_seq"),
                "`{}` is missing the server-only server_seq column",
                def.table()
            );
        }
    }

    /// Every migration file must be registered, numbered from one upwards, or it
    /// is embedded in the binary but never applied.
    #[test]
    fn migrations_are_numbered_without_gaps() {
        for (i, (version, sql)) in MIGRATIONS.iter().enumerate() {
            assert_eq!(*version, i as i32 + 1, "migration versions must be 1, 2, 3, ...");
            assert!(!sql.trim().is_empty(), "migration {version} is empty");
        }
    }
}
