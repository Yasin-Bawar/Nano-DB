mod common;

use std::sync::Arc;

use nano_core::keystore::{MemoryStore, SecretStore};
use nano_core::{Api, Domain};
use serde_json::json;

#[test]
fn backup_and_restore_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let secrets: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let server = Arc::new(common::FakeServer::default());
    let api = Api::open(dir.path(), secrets.clone(), common::factory(server.clone()), Domain::Sales).unwrap();
    api.call(None, "setup.create_store", json!({ "store_name": "B", "device_name": "PC", "admin_username": "admin", "admin_full_name": "A", "admin_password": "admin1234" })).unwrap();
    let t = common::login(&api, "admin", "admin1234");
    api.call(Some(&t), "customers.save", json!({ "row": { "full_name": "قبل از پشتیبان", "phone": "0700000001" } })).unwrap();

    let bak = dir.path().join("manual.nanobak");
    let err = api.call(Some(&t), "backup.create", json!({ "path": bak, "password": "short" })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    api.call(Some(&t), "backup.create", json!({ "path": bak, "password": "backup-pass-1" })).unwrap();
    assert!(!std::fs::read(&bak).unwrap().starts_with(b"SQLite format 3"), "backup must be encrypted");

    api.call(Some(&t), "customers.save", json!({ "row": { "full_name": "بعد از پشتیبان", "phone": "0700000002" } })).unwrap();

    // Wrong password refused.
    let err = api.call(Some(&t), "backup.restore", json!({ "path": bak, "password": "wrong-pass", "confirm_unsynced": true })).unwrap_err();
    assert_eq!(err.code, "BACKUP_PASSWORD");
    // Unsynced data requires explicit confirmation.
    let err = api.call(Some(&t), "backup.restore", json!({ "path": bak, "password": "backup-pass-1" })).unwrap_err();
    assert_eq!(err.code, "UNSYNCED_DATA");
    let r = api.call(Some(&t), "backup.restore", json!({ "path": bak, "password": "backup-pass-1", "confirm_unsynced": true })).unwrap();
    assert_eq!(r["relogin"], json!(true));
    // Previous database kept.
    assert!(std::path::Path::new(r["previous_database"].as_str().unwrap()).exists());
    // Sessions revoked.
    assert!(api.call(Some(&t), "customers.list", json!({})).is_err());
    let t = common::login(&api, "admin", "admin1234");
    let list = api.call(Some(&t), "customers.list", json!({})).unwrap();
    assert_eq!(list["total"], json!(1));
    assert_eq!(list["rows"][0]["full_name"], json!("قبل از پشتیبان"));

    // Automatic backup with the device key.
    let p = nano_core::backup::auto_backup(&api).unwrap().unwrap();
    assert!(p.exists());
    assert!(nano_core::backup::auto_backup(&api).unwrap().is_none(), "one per day");
    let listed = api.call(Some(&t), "backup.list", json!({})).unwrap();
    assert!(listed.as_array().unwrap().iter().any(|b| b["automatic"] == json!(true)));
    let r = api.call(Some(&t), "backup.restore", json!({ "path": p, "confirm_unsynced": true })).unwrap();
    assert_eq!(r["ok"], json!(true));

    // Reopen from disk with the stored key.
    drop(api);
    let api = Api::open(dir.path(), secrets, common::factory(server), Domain::Sales).unwrap();
    let t = common::login(&api, "admin", "admin1234");
    assert_eq!(api.call(Some(&t), "customers.list", json!({})).unwrap()["total"], json!(1));
}

#[test]
fn missing_key_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let server = Arc::new(common::FakeServer::default());
    {
        Api::open(dir.path(), Arc::new(MemoryStore::default()), common::factory(server.clone()), Domain::Sales).unwrap();
    }
    let err = Api::open(dir.path(), Arc::new(MemoryStore::default()), common::factory(server), Domain::Sales).err().unwrap();
    assert_eq!(err.code, "DB_KEY_MISSING");
}
