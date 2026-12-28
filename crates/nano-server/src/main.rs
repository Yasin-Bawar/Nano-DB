//! `nano-server` command line.
//!
//! ```text
//! nano-server serve                 start the API (default)
//! nano-server migrate               apply database migrations and exit
//! nano-server check                 verify the schema matches this version
//! nano-server devices               list registered computers
//! nano-server revoke-device <id>    block a lost or stolen computer
//! nano-server mark-restored         run once after restoring the database from a backup
//! nano-server gen-token             print a random bootstrap token
//! ```

use std::net::SocketAddr;

use nano_server::{build_state, load_env_file, router, Config};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    // Before the logger, so RUST_LOG can live in the file too.
    let env_file = load_env_file();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info")))
        .init();
    if let Some(path) = env_file {
        tracing::info!("read configuration from {path}");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    if cmd == "gen-token" {
        println!("{}", nano_server::auth::new_token());
        return;
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("configuration error: {e}");
            std::process::exit(2);
        }
    };
    let state = match build_state(config.clone()).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("startup error: {e}");
            std::process::exit(1);
        }
    };
    match cmd {
        "migrate" => println!("migrations applied"),
        "check" => {
            let client = state.pool.get().await.expect("database connection");
            match nano_server::routes::check_schema(&**client).await {
                Ok(()) => println!("schema OK"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "devices" => {
            let client = state.pool.get().await.expect("database connection");
            for r in client.query("SELECT code, name, id::text, created_at::text, coalesce(last_seen_at::text, '-'), coalesce(revoked_at::text, '') FROM devices ORDER BY code", &[]).await.expect("query") {
                let revoked: String = r.get(5);
                println!("{}\t{}\t{}\tregistered {}\tlast seen {}{}", r.get::<_, String>(0), r.get::<_, String>(1), r.get::<_, String>(2), r.get::<_, String>(3), r.get::<_, String>(4), if revoked.is_empty() { String::new() } else { format!("\tREVOKED {revoked}") });
            }
        }
        "mark-restored" => {
            let client = state.pool.get().await.expect("database connection");
            let epoch: String = client
                .query_one("UPDATE nano_meta SET value = gen_random_uuid()::text WHERE key = 'epoch' RETURNING value", &[])
                .await
                .expect("update epoch")
                .get(0);
            println!("database marked as restored (epoch {epoch}).");
            println!("Each store computer will stop synchronizing until an administrator runs");
            println!("\"ارسال دوباره اطلاعات به سرور\" on its synchronization page.");
        }
        "revoke-device" => {
            let id: uuid::Uuid = args.get(1).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                eprintln!("usage: nano-server revoke-device <device-id>");
                std::process::exit(2);
            });
            let client = state.pool.get().await.expect("database connection");
            let n = client.execute("UPDATE devices SET revoked_at = now() WHERE id = $1", &[&id]).await.expect("update");
            println!("{}", if n == 1 { "device revoked" } else { "device not found" });
        }
        "serve" => {
            if state.config.bootstrap_token.is_none() {
                tracing::info!("NANO_BOOTSTRAP_TOKEN not set: first-computer registration is disabled");
            }
            let listener = tokio::net::TcpListener::bind(&state.config.bind).await.expect("bind");
            tracing::info!("NANO server listening on {}", state.config.bind);
            axum::serve(listener, router(state).into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await
                .expect("server");
        }
        other => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
}
