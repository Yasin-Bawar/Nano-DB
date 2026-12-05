//! End-to-end synchronization tests: two desktop cores talk to a real server
//! backed by PostgreSQL.
//!
//! Requires `NANO_TEST_DATABASE_URL` pointing at a PostgreSQL server where the
//! user may create databases, e.g. `postgres://nano:nano@localhost:5432/nano_test`.
//! The tests are skipped when it is not set.

use std::sync::Arc;

use nano_core::keystore::MemoryStore;
use nano_core::sync::{HttpTransport, Transport};
use nano_core::Api;
use nano_shared::sync::*;
use serde_json::{json, Value};

const BOOTSTRAP: &str = "bootstrap-token-0123456789";

struct Server {
    url: String,
    db_url: String,
}

fn start_server() -> Option<Server> {
    let base = std::env::var("NANO_TEST_DATABASE_URL").ok()?;
    let db_name = format!("nano_e2e_{}", uuid::Uuid::new_v4().simple());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let (client, conn) = tokio_postgres::connect(&base, tokio_postgres::NoTls).await.expect("connect admin db");
            tokio::spawn(conn);
            client.batch_execute(&format!("CREATE DATABASE {db_name}")).await.expect("create db");
            let url = match base.rfind('/') {
                Some(i) => format!("{}/{}", &base[..i], db_name),
                None => unreachable!(),
            };
            let config = nano_server::Config { database_url: url.clone(), bind: "127.0.0.1:0".into(), bootstrap_token: Some(BOOTSTRAP.into()) };
            let state = nano_server::build_state(config).await.expect("state");
            {
                let c = state.pool.get().await.unwrap();
                nano_server::routes::check_schema(&**c).await.expect("schema matches registry");
            }
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tx.send((format!("http://{addr}"), url)).unwrap();
            axum::serve(listener, nano_server::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
        });
    });
    let (url, db_url) = rx.recv().unwrap();
    Some(Server { url, db_url })
}

fn desktop() -> Api {
    Api::open_memory(
        Arc::new(MemoryStore::default()),
        Box::new(|url, tok| Ok(Box::new(HttpTransport::new(url, tok)?) as Box<dyn Transport>)),
    )
    .unwrap()
}

fn login(api: &Api, u: &str, p: &str) -> String {
    api.call(None, "auth.login", json!({ "username": u, "password": p })).unwrap()["token"].as_str().unwrap().into()
}

fn call(api: &Api, t: &str, m: &str, p: Value) -> Value {
    api.call(Some(t), m, p).unwrap_or_else(|e| panic!("{m}: {e:?}"))
}

macro_rules! require_server {
    () => {
        match start_server() {
            Some(s) => s,
            None => {
                eprintln!("NANO_TEST_DATABASE_URL not set; skipping end-to-end test");
                return;
            }
        }
    };
}

/// Store with computer A (bootstrap) and computer B (joined).
fn two_computers(server: &Server) -> (Api, String, Api, String) {
    let a = desktop();
    a.call(None, "setup.create_store", json!({ "store_name": "NANO", "device_name": "A", "admin_username": "admin",
        "admin_full_name": "مدیر", "admin_password": "admin1234" })).unwrap();
    let ta = login(&a, "admin", "admin1234");
    call(&a, &ta, "customers.save", json!({ "row": { "full_name": "احمد", "phone": "0700111222" } }));
    call(&a, &ta, "device.register", json!({ "server_url": server.url, "bootstrap_token": BOOTSTRAP }));
    let st = call(&a, &ta, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "A pushed everything: {st}");
    assert_eq!(st["conflicts"], json!(0), "{st}");
    assert_eq!(st["device"]["code"], json!("D01"));

    let b = desktop();
    b.call(None, "setup.join_store", json!({ "server_url": server.url, "device_name": "B", "admin_username": "admin", "admin_password": "admin1234" })).unwrap();
    let tb = login(&b, "admin", "admin1234");
    (a, ta, b, tb)
}

#[test]
fn second_computer_receives_store_data() {
    let server = require_server!();
    let (_a, _ta, b, tb) = two_computers(&server);
    let st = call(&b, &tb, "sync.status", json!({}));
    assert_eq!(st["device"]["code"], json!("D02"));
    let customers = call(&b, &tb, "customers.list", json!({}));
    assert_eq!(customers["total"], json!(1));
    assert_eq!(call(&b, &tb, "settings.get", json!({}))["store_name"], json!("NANO"));
    // Bootstrap token cannot be reused once the server has users.
    let c = desktop();
    c.call(None, "setup.create_store", json!({ "store_name": "X", "device_name": "C", "admin_username": "evil", "admin_full_name": "x", "admin_password": "evil12345" })).unwrap();
    let tc = login(&c, "evil", "evil12345");
    let err = c.call(Some(&tc), "device.register", json!({ "server_url": server.url, "bootstrap_token": BOOTSTRAP })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    // Wrong admin password refused.
    let d = desktop();
    let err = d.call(None, "setup.join_store", json!({ "server_url": server.url, "device_name": "D", "admin_username": "admin", "admin_password": "nope" })).unwrap_err();
    assert_eq!(err.code, "DEVICE_UNAUTHORIZED");
}

#[test]
fn same_bicycle_sold_offline_on_two_computers() {
    let server = require_server!();
    let (a, ta, b, tb) = two_computers(&server);
    let bike = call(&a, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "E1", "frame_serial": "DUP-1", "sale_price": 50000, "warranty_months": 12, "status": "in_stock" } }));
    call(&a, &ta, "sync.run", json!({}));
    call(&b, &tb, "sync.run", json!({}));
    let cust_b = call(&b, &tb, "customers.list", json!({}))["rows"][0]["id"].clone();
    let cust_a = cust_b.clone();
    // Both computers sell the bicycle while "offline" (before syncing).
    call(&a, &ta, "sales.create", json!({ "customer_id": cust_a, "items": [{ "item_type": "bicycle", "item_id": bike["id"], "unit_price": 50000 }] }));
    let sale_b = call(&b, &tb, "sales.create", json!({ "customer_id": cust_b, "items": [{ "item_type": "bicycle", "item_id": bike["id"], "unit_price": 50000 }] }));
    call(&a, &ta, "sync.run", json!({}));
    let r = call(&b, &tb, "sync.run", json!({}));
    assert!(r["report"]["conflicts"].as_i64().unwrap() + r["report"]["rejected"].as_i64().unwrap() >= 1, "{r}");
    let conflicts = call(&b, &tb, "sync.conflicts", json!({}));
    let c = conflicts.as_array().unwrap().iter().find(|c| c["local_rows"].as_array().unwrap().iter().any(|r| r["entity"] == json!("sales"))).unwrap().clone();
    // Local sale still visible until resolved (never silently deleted).
    assert!(b.call(Some(&tb), "sales.get", json!({ "id": sale_b["sale"]["id"] })).is_ok());
    call(&b, &tb, "sync.resolve", json!({ "id": c["id"], "resolution": "server" }));
    call(&b, &tb, "sync.run", json!({}));
    assert_eq!(b.call(Some(&tb), "sales.get", json!({ "id": sale_b["sale"]["id"] })).unwrap_err().code, "NOT_FOUND");
    let bike_b = call(&b, &tb, "bicycles.get", json!({ "id": bike["id"] }));
    assert_eq!(bike_b["bicycle"]["status"], json!("sold"));
    assert_eq!(bike_b["sale"]["invoice_no"].as_str().unwrap().split('-').nth(1), Some("D01"));
}

#[test]
fn concurrent_customer_edit_conflict_keep_mine() {
    let server = require_server!();
    let (a, ta, b, tb) = two_computers(&server);
    let id = call(&b, &tb, "customers.list", json!({}))["rows"][0]["id"].clone();
    call(&a, &ta, "customers.save", json!({ "row": { "id": id, "address": "کابل" } }));
    call(&b, &tb, "customers.save", json!({ "row": { "id": id, "address": "مزار شریف" } }));
    call(&a, &ta, "sync.run", json!({}));
    let r = call(&b, &tb, "sync.run", json!({}));
    assert_eq!(r["report"]["conflicts"], json!(1), "{r}");
    // B still shows its own value; pull did not overwrite it.
    assert_eq!(call(&b, &tb, "customers.get", json!({ "id": id }))["customer"]["address"], json!("مزار شریف"));
    let c = call(&b, &tb, "sync.conflicts", json!({}))[0].clone();
    assert_eq!(c["server_rows"][0]["row"]["address"], json!("کابل"));
    call(&b, &tb, "sync.resolve", json!({ "id": c["id"], "resolution": "mine" }));
    call(&b, &tb, "sync.run", json!({}));
    call(&a, &ta, "sync.run", json!({}));
    assert_eq!(call(&a, &ta, "customers.get", json!({ "id": id }))["customer"]["address"], json!("مزار شریف"));
    assert_eq!(call(&b, &tb, "sync.status", json!({}))["conflicts"], json!(0));
}

#[test]
fn stock_ledger_merges_offline_sales() {
    let server = require_server!();
    let (a, ta, b, tb) = two_computers(&server);
    let p = call(&a, &ta, "products.save", json!({ "row": { "name": "قفل", "sku": "LCK", "sale_price": 400 }, "opening_stock": 5 }));
    call(&a, &ta, "sync.run", json!({}));
    call(&b, &tb, "sync.run", json!({}));
    let cust = call(&a, &ta, "customers.list", json!({}))["rows"][0]["id"].clone();
    for (api, t) in [(&a, &ta), (&b, &tb)] {
        call(api, t, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "product", "item_id": p["id"], "quantity": 1, "unit_price": 400 }], "payment": { "amount": 400 } }));
    }
    call(&a, &ta, "sync.run", json!({}));
    call(&b, &tb, "sync.run", json!({}));
    call(&a, &ta, "sync.run", json!({}));
    for (api, t) in [(&a, &ta), (&b, &tb)] {
        assert_eq!(call(api, t, "products.list", json!({}))[0]["stock"], json!(3));
        assert_eq!(call(api, t, "sales.list", json!({})).as_array().unwrap().len(), 2);
        assert_eq!(call(api, t, "sync.status", json!({}))["conflicts"], json!(0));
    }
}

#[test]
fn server_enforces_validation_permissions_and_revocation() {
    let server = require_server!();
    let (a, ta, b, tb) = two_computers(&server);
    // Create a sales employee on A and sync so the server knows them.
    let sara = call(&a, &ta, "users.save", json!({ "username": "sara", "full_name": "سارا", "role": "sales", "password": "sara12345" }));
    call(&a, &ta, "sync.run", json!({}));

    // Craft pushes directly with B's device token.
    let device_id = call(&b, &tb, "sync.status", json!({}))["device"]["id"].as_str().unwrap().to_string();
    let token = {
        // Re-register B with admin credentials to obtain a token for raw requests.
        let t = HttpTransport::new(&server.url, None).unwrap();
        t.register(&RegisterRequest { device_name: "B".into(), device_id: device_id.clone(), bootstrap_token: None,
            admin_username: Some("admin".into()), admin_password: Some("admin1234".into()), requested_code: None }).unwrap().device_token
    };
    let t = HttpTransport::new(&server.url, Some(token.clone())).unwrap();
    let now = "2026-01-01T00:00:00Z";
    let mut admin_row = sara.clone();
    for k in ["sync_state"] { admin_row.as_object_mut().unwrap().remove(k); }
    let users_row = call(&a, &ta, "users.list", json!({})).as_array().unwrap().iter().find(|u| u["username"] == json!("sara")).unwrap().clone();
    let _ = users_row;
    // Sales employee trying to promote themselves to admin.
    let escalation = json!({ "id": sara["id"], "version": 1, "created_at": now, "updated_at": now, "created_by": sara["id"], "updated_by": sara["id"],
        "origin_device": device_id, "deleted": false, "username": "sara", "full_name": "سارا", "role": "admin", "permissions": null,
        "password_hash": "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaGhhc2hoYXNoaGFzaGhhc2g", "active": true, "must_change_password": false });
    let invalid_customer = json!({ "id": uuid::Uuid::new_v4().to_string(), "version": 0, "created_at": now, "updated_at": now, "created_by": sara["id"],
        "updated_by": sara["id"], "deleted": false, "full_name": "", "phone": "123" });
    let resp = t.push(&PushRequest { protocol: 1, device_id: device_id.clone(), groups: vec![
        ChangeGroup { group_id: "g1".into(), changes: vec![Change { entity: "users".into(), id: sara["id"].as_str().unwrap().into(), base_version: 1, row: escalation }] },
        ChangeGroup { group_id: "g2".into(), changes: vec![Change { entity: "customers".into(), id: invalid_customer["id"].as_str().unwrap().into(), base_version: 0, row: invalid_customer }] },
    ]}).unwrap();
    assert_eq!(resp.results[0].status, GroupStatus::Rejected, "{:?}", resp.results[0]);
    assert!(resp.results[0].message.as_deref().unwrap().contains("صلاحیت"));
    assert_eq!(resp.results[1].status, GroupStatus::Rejected);

    // Device id spoofing refused.
    let err = t.push(&PushRequest { protocol: 1, device_id: uuid::Uuid::new_v4().to_string(), groups: vec![] }).unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
    // Bad token refused.
    let bad = HttpTransport::new(&server.url, Some("x".repeat(64))).unwrap();
    assert_eq!(bad.pull(0, 10).unwrap_err().code, "DEVICE_UNAUTHORIZED");

    // Admin revokes device B via the admin API.
    let http = reqwest::blocking::Client::new();
    let list: Value = http.get(format!("{}/api/v1/admin/devices", server.url)).basic_auth("admin", Some("admin1234")).send().unwrap().json().unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    let denied = http.get(format!("{}/api/v1/admin/devices", server.url)).basic_auth("sara", Some("sara12345")).send().unwrap();
    assert_eq!(denied.status().as_u16(), 401);
    let r = http.post(format!("{}/api/v1/admin/devices/{}/revoke", server.url, device_id)).basic_auth("admin", Some("admin1234")).send().unwrap();
    assert!(r.status().is_success());
    assert_eq!(t.pull(0, 10).unwrap_err().code, "DEVICE_UNAUTHORIZED");
    // B keeps working offline; changes stay queued.
    call(&b, &tb, "customers.save", json!({ "row": { "full_name": "بعد از مسدود شدن", "phone": "0700999888" } }));
    let err = b.call(Some(&tb), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "DEVICE_UNAUTHORIZED");
    assert!(call(&b, &tb, "sync.status", json!({}))["pending_groups"].as_i64().unwrap() >= 1);
}

/// Run SQL directly against the server database (simulates operator actions).
fn server_sql(server: &Server, sql: &str) -> i64 {
    let db_url = server.db_url.clone();
    let sql = sql.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let (client, conn) = tokio_postgres::connect(&db_url, tokio_postgres::NoTls).await.unwrap();
            tokio::spawn(conn);
            client.batch_execute(&sql).await.unwrap();
            client.query_one("SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM nano_change_seq", &[]).await.unwrap().get::<_, i64>(0)
        })
    })
    .join()
    .unwrap()
}

#[test]
fn server_restored_from_older_backup_is_detected_and_refilled() {
    let server = require_server!();
    let (a, ta, b, tb) = two_computers(&server);
    // The "backup" is taken here.
    let backup_seq = server_sql(&server, "SELECT 1");

    // Work done after the backup, synchronized to both computers.
    let battery = call(&a, &ta, "batteries.save", json!({ "row": { "brand": "Volta", "serial": "BT-R1", "chemistry": "lithium_ion",
        "voltage": 48.0, "capacity_ah": 20.0, "sale_price": 20000, "warranty_months": 6, "status": "in_stock" } }));
    let bike = call(&a, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "E1", "frame_serial": "RST-1",
        "sale_price": 50000, "warranty_months": 12, "status": "in_stock", "battery_id": battery["id"] } }));
    let cust = call(&a, &ta, "customers.save", json!({ "row": { "full_name": "کریم", "phone": "0700333444" } }));
    call(&a, &ta, "sync.run", json!({}));
    call(&b, &tb, "sync.run", json!({}));
    assert_eq!(call(&b, &tb, "customers.list", json!({}))["total"], json!(2));

    // Restore the old backup: everything after `backup_seq` disappears from the server.
    let tables = ["audit_logs", "service_orders", "warranties", "payments", "sale_items", "sales", "stock_movements",
        "products", "batteries", "bicycles", "customers", "settings", "users"];
    let mut sql = String::from("BEGIN; SET CONSTRAINTS ALL DEFERRED;");
    for t in tables {
        sql.push_str(&format!("DELETE FROM {t} WHERE server_seq > {backup_seq};"));
    }
    sql.push_str(&format!("COMMIT; SELECT setval('nano_change_seq', {backup_seq});"));
    // What `nano-server mark-restored` does.
    sql.push_str("UPDATE nano_meta SET value = gen_random_uuid()::text WHERE key = 'epoch';");
    assert_eq!(server_sql(&server, &sql), backup_seq);

    // Normal synchronization refuses to continue and says what to do.
    let err = a.call(Some(&ta), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "SERVER_RESTORED", "{err:?}");
    assert_eq!(call(&a, &ta, "sync.status", json!({}))["last_error_code"], json!("SERVER_RESTORED"));
    // Local data is untouched.
    assert!(a.call(Some(&ta), "customers.get", json!({ "id": cust["id"] })).is_ok());

    // Computer A sends back what the server lost (bicycle and battery reference each other).
    let r = call(&a, &ta, "sync.recover_server_restore", json!({}));
    assert!(r["queued"].as_i64().unwrap() >= 3, "{r}");
    let st = call(&a, &ta, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
    assert_eq!(st["conflicts"], json!(0), "{st} {}", call(&a, &ta, "sync.conflicts", json!({})));
    assert!(st["last_error_code"].is_null(), "{st}");

    // Computer B also detects the restore; its copies match the server again.
    let err = b.call(Some(&tb), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "SERVER_RESTORED");
    call(&b, &tb, "sync.recover_server_restore", json!({}));
    let st = call(&b, &tb, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
    assert_eq!(st["conflicts"], json!(0), "{st}");

    // Normal work continues in both directions.
    call(&b, &tb, "customers.save", json!({ "row": { "full_name": "نادر", "phone": "0700555666" } }));
    call(&b, &tb, "sync.run", json!({}));
    call(&a, &ta, "sync.run", json!({}));
    assert_eq!(call(&a, &ta, "customers.list", json!({}))["total"], json!(3));
    let bike_a = call(&a, &ta, "bicycles.get", json!({ "id": bike["id"] }));
    assert_eq!(bike_a["bicycle"]["battery_id"], battery["id"], "{bike_a}");
    // A further edit on A reaches B (versions agree after recovery).
    call(&a, &ta, "customers.save", json!({ "row": { "id": cust["id"], "full_name": "کریم احمدی", "phone": "0700333444" } }));
    call(&a, &ta, "sync.run", json!({}));
    call(&b, &tb, "sync.run", json!({}));
    assert_eq!(call(&b, &tb, "customers.get", json!({ "id": cust["id"] }))["customer"]["full_name"], json!("کریم احمدی"));
}
