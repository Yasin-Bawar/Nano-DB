//! NANO Parts Manager desktop shell.
//!
//! The window only talks to the Rust core through a single command, `rpc`,
//! which forwards to [`nano_core::Api::call`]. Every method checks the session
//! token and the user's permissions inside the core, so the web view has no
//! direct access to the database, the file system or the network.
//!
//! The same shell as NANO Sales, opened with [`Domain::Stock`]: a different
//! identifier, a different data directory, and only the warehouse half of the
//! entity registry.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use nano_core::keystore::platform_store;
use nano_core::sync::supabase_factory;
use nano_core::{Api, ApiError, Domain};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

/// Seconds between automatic synchronization attempts.
const SYNC_INTERVAL: Duration = Duration::from_secs(60);

struct AppState {
    data_dir: PathBuf,
    /// The core, or the reason it could not be opened (e.g. the encryption
    /// key is missing). The user interface shows a recovery page in that case.
    api: RwLock<Result<Arc<Api>, ApiError>>,
}

impl AppState {
    fn api(&self) -> Result<Arc<Api>, ApiError> {
        self.api.read().unwrap().clone()
    }
}

fn open_api(data_dir: &std::path::Path) -> Result<Arc<Api>, ApiError> {
    let secrets = Arc::from(platform_store(data_dir, "default"));
    Api::open(data_dir, secrets, supabase_factory(), Domain::Stock).map(Arc::new)
}

/// The single entry point used by the user interface.
#[tauri::command]
async fn rpc(state: State<'_, AppState>, app: AppHandle, token: Option<String>, method: String, params: Option<Value>) -> Result<Value, ApiError> {
    let api = state.api()?;
    let notify = matches!(method.as_str(), "sync.run" | "sync.resolve" | "device.register" | "setup.join_store");
    let result = tauri::async_runtime::spawn_blocking(move || {
        let r = api.call(token.as_deref(), &method, params.unwrap_or(Value::Null));
        (r, api)
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    if notify {
        emit_status(&app, &result.1);
    }
    result.0
}

/// Recovery when the local database cannot be opened (missing or wrong key):
/// move the unreadable database aside — it is never deleted — and start with
/// an empty one. The store's data can then be downloaded from the server
/// ("join store") or restored from a backup file.
#[tauri::command]
async fn recovery_start_fresh(state: State<'_, AppState>) -> Result<(), ApiError> {
    if state.api().is_ok() {
        return Err(ApiError::business("پایگاه داده سالم است؛ نیازی به بازیابی نیست"));
    }
    let dir = state.data_dir.clone();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for name in ["nano.db", "nano.db-wal", "nano.db-shm"] {
        let p = dir.join(name);
        if p.exists() {
            std::fs::rename(&p, dir.join(format!("{name}.unreadable-{stamp}"))).map_err(|e| ApiError::internal(e.to_string()))?;
        }
    }
    // Keep the old key under another name (the unreadable file may still be
    // opened with it by a technician) and let the core create a new one.
    let secrets = platform_store(&dir, "default");
    if let Ok(Some(old)) = secrets.get(nano_core::keystore::DB_KEY) {
        secrets.set(&format!("{}-{stamp}", nano_core::keystore::DB_KEY), &old)?;
        secrets.delete(nano_core::keystore::DB_KEY)?;
    }
    let api = open_api(&dir)?;
    *state.api.write().unwrap() = Ok(api);
    log::warn!("started with a fresh database; unreadable files kept with suffix .unreadable-{stamp}");
    Ok(())
}

fn emit_status(app: &AppHandle, api: &Api) {
    if let Ok(status) = api.sync_status() {
        let _ = app.emit("sync-status", status);
    }
}

/// Background work: synchronization every minute and a daily backup.
fn start_background(app: AppHandle) {
    std::thread::Builder::new()
        .name("nano-background".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            loop {
                let state = app.state::<AppState>();
                if let Ok(api) = state.api() {
                    match nano_core::backup::auto_backup(&api) {
                        Ok(Some(p)) => log::info!("automatic backup written to {}", p.display()),
                        Ok(None) => {}
                        Err(e) => log::error!("automatic backup failed: {e}"),
                    }
                    match api.background_sync() {
                        Ok(Some(_)) => {}
                        Ok(None) => {}
                        Err(e) => log::info!("background sync: {e}"),
                    }
                    emit_status(&app, &api);
                }
                std::thread::sleep(SYNC_INTERVAL);
            }
        })
        .expect("failed to start background thread");
}

pub fn run() {
    tauri::Builder::default()
        // A second launch focuses the existing window instead of opening the
        // database twice.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // %LOCALAPPDATA%\af.nano.parts on Windows (not roaming: the
            // database belongs to this computer). A different identifier from
            // NANO Sales, so the two applications never share a database even
            // when both are installed on the same machine.
            let data_dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let api = open_api(&data_dir);
            if let Err(e) = &api {
                log::error!("could not open the local database: {e}");
            }
            app.manage(AppState { data_dir, api: RwLock::new(api) });
            start_background(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![rpc, recovery_start_fresh])
        .run(tauri::generate_context!())
        .expect("error while running NANO Parts");
}
