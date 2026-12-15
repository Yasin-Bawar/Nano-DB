fn main() {
    // Declare the application's own commands so that the capability file
    // (capabilities/default.json) must grant them explicitly.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["rpc", "recovery_start_fresh"])),
    )
    .expect("failed to run tauri-build");
}
