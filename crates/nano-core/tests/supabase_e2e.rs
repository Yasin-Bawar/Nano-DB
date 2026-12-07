//! End-to-end tests: desktop cores synchronize through the real Supabase SQL
//! (`supabase/migrations`) on a local PostgreSQL.
//!
//! Requires `NANO_TEST_DATABASE_URL`, e.g.
//! `postgres://nano:nano@localhost:5432/postgres`, whose user may create
//! databases and is a member of the roles `anon` and `authenticated`.
//! The tests are skipped when it is not set.

#[path = "support/supabase.rs"]
mod supabase;

use std::sync::Arc;

use nano_core::keystore::{MemoryStore, SecretStore, DEVICE_TOKEN};
use nano_core::sync::{supabase_factory, Endpoint, SupabaseTransport, Transport};
use nano_core::Api;
use nano_shared::sync::*;
use serde_json::{json, Value};
use supabase::{Supabase, SIGNUP_CODE};

const KEY: &str = "sb_publishable_test";

struct Desktop {
    api: Api,
    secrets: Arc<MemoryStore>,
}

fn desktop() -> Desktop {
    let secrets = Arc::new(MemoryStore::default());
    let api = Api::open_memory(secrets.clone(), supabase_factory()).unwrap();
    Desktop { api, secrets }
}

fn login(api: &Api, u: &str, p: &str) -> String {
    api.call(None, "auth.login", json!({ "username": u, "password": p })).unwrap()["token"].as_str().unwrap().into()
}

fn call(api: &Api, t: &str, m: &str, p: Value) -> Value {
    api.call(Some(t), m, p).unwrap_or_else(|e| panic!("{m}: {e:?}"))
}

macro_rules! require_supabase {
    () => {
        match Supabase::start() {
            Some(s) => s,
            None => {
                eprintln!("NANO_TEST_DATABASE_URL not set; skipping end-to-end test");
                return;
            }
        }
    };
}

/// A new shop created online on computer A, with one customer.
fn first_computer(sb: &Supabase, store: &str) -> (Desktop, String, String) {
    let a = desktop();
    let r = a.api.call(None, "setup.create_store", json!({
        "store_name": store, "device_name": "A", "admin_username": "admin", "admin_full_name": "مدیر",
        "admin_password": "admin1234",
        "online": { "signup_code": SIGNUP_CODE, "city": "کابل", "server_url": sb.url, "api_key": KEY }
    })).unwrap();
    assert_eq!(r["online"], json!(true), "{r}");
    let ta = login(&a.api, "admin", "admin1234");
    call(&a.api, &ta, "customers.save", json!({ "row": { "full_name": "احمد", "phone": "0700111222" } }));
    call(&a.api, &ta, "sync.run", json!({}));
    let st = call(&a.api, &ta, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "A pushed everything: {st}");
    assert_eq!(st["conflicts"], json!(0), "{st}");
    assert_eq!(st["device"]["code"], json!("D01"));
    let shop_id = st["server"]["shop_id"].as_str().expect("shop id").to_string();
    (a, ta, shop_id)
}

fn join(sb: &Supabase, shop_id: &str, name: &str) -> (Desktop, String) {
    let b = desktop();
    let r = b.api.call(None, "setup.join_store", json!({
        "server_url": sb.url, "api_key": KEY, "shop_id": shop_id, "device_name": name,
        "admin_username": "admin", "admin_password": "admin1234"
    }));
    r.unwrap_or_else(|e| panic!("join: {e:?}"));
    let tb = login(&b.api, "admin", "admin1234");
    (b, tb)
}

fn two_computers(sb: &Supabase) -> (Desktop, String, Desktop, String) {
    let (a, ta, shop) = first_computer(sb, "NANO");
    let (b, tb) = join(sb, &shop, "B");
    (a, ta, b, tb)
}

#[test]
fn shop_list_join_and_full_download() {
    let sb = require_supabase!();
    let (a, ta, shop_id) = first_computer(&sb, "NANO Kabul");

    // A fresh computer sees the shop in the list.
    let c = desktop();
    let shops = c.api.call(None, "setup.list_shops", json!({ "server_url": sb.url, "api_key": KEY })).unwrap();
    let list = shops.as_array().unwrap();
    assert_eq!(list.len(), 1, "{shops}");
    assert_eq!(list[0]["id"], json!(shop_id));
    assert_eq!(list[0]["name"], json!("NANO Kabul"));
    assert_eq!(list[0]["city"], json!("کابل"));

    // Wrong administrator password: refused, nothing set up.
    let err = c.api.call(None, "setup.join_store", json!({
        "server_url": sb.url, "api_key": KEY, "shop_id": shop_id, "device_name": "C",
        "admin_username": "admin", "admin_password": "wrong-password"
    })).unwrap_err();
    assert_eq!(err.code, "DEVICE_UNAUTHORIZED", "{err:?}");

    // Joining downloads everything: users (the bcrypt copy made by Rust is
    // accepted by pgcrypto), settings and customers.
    let (b, tb) = join(&sb, &shop_id, "B");
    let st = call(&b.api, &tb, "sync.status", json!({}));
    assert_eq!(st["device"]["code"], json!("D02"));
    assert_eq!(st["server"]["shop_name"], json!("NANO Kabul"));
    assert_eq!(call(&b.api, &tb, "customers.list", json!({}))["total"], json!(1));
    assert_eq!(call(&b.api, &tb, "settings.get", json!({}))["store_name"], json!("NANO Kabul"));

    // Changes flow both ways and every applied upload pokes the realtime topic.
    let topic = sb.query_text("SELECT realtime_topic FROM nano.shops");
    let pokes = sb.query_i64(&format!("SELECT count(*) FROM realtime.sent WHERE topic = 'nano-{topic}' AND NOT private"));
    assert!(pokes >= 1);
    call(&b.api, &tb, "customers.save", json!({ "row": { "full_name": "محمود", "phone": "0700222333" } }));
    call(&b.api, &tb, "sync.run", json!({}));
    assert!(sb.query_i64(&format!("SELECT count(*) FROM realtime.sent WHERE topic = 'nano-{topic}'")) > pokes);
    call(&a.api, &ta, "sync.run", json!({}));
    assert_eq!(call(&a.api, &ta, "customers.list", json!({}))["total"], json!(2));

    // A wrong signup code cannot create shops.
    let d = desktop();
    let r = d.api.call(None, "setup.create_store", json!({
        "store_name": "X", "device_name": "D", "admin_username": "xyz", "admin_full_name": "x", "admin_password": "x1234567",
        "online": { "signup_code": "not-the-code-at-all", "server_url": sb.url, "api_key": KEY }
    })).unwrap();
    assert_eq!(r["online"], json!(false));
    assert_eq!(r["online_error_code"], json!("DEVICE_UNAUTHORIZED"), "{r}");
    // ... but the shop still works offline.
    let td = login(&d.api, "xyz", "x1234567");
    call(&d.api, &td, "customers.save", json!({ "row": { "full_name": "آفلاین", "phone": "0700999000" } }));
}

#[test]
fn shops_are_isolated() {
    let sb = require_supabase!();
    let (_a, _ta, shop1) = first_computer(&sb, "Shop One");
    let (x, tx, shop2) = first_computer(&sb, "Shop Two");
    assert_ne!(shop1, shop2);
    // Each computer only ever downloads its own shop.
    call(&x.api, &tx, "sync.run", json!({}));
    assert_eq!(call(&x.api, &tx, "customers.list", json!({}))["total"], json!(1));
    assert_eq!(sb.query_i64("SELECT count(*) FROM nano.customers"), 2);
    // Both shops use the same administrator name and password: shop two's
    // computer still only reaches shop two's data.
    let (b, tb) = join(&sb, &shop2, "B");
    assert_eq!(call(&b.api, &tb, "settings.get", json!({}))["store_name"], json!("Shop Two"));
    // A computer of shop two cannot overwrite a row of shop one.
    let foreign = sb.query_text(&format!("SELECT id::text FROM nano.customers WHERE shop_id = '{shop1}'"));
    let device_id = call(&b.api, &tb, "sync.status", json!({}))["device"]["id"].as_str().unwrap().to_string();
    let t = transport(&sb, &b);
    let now = "2026-01-01T00:00:00Z";
    let row = json!({ "id": foreign, "version": 0, "created_at": now, "updated_at": now, "created_by": "system",
        "updated_by": "system", "deleted": false, "full_name": "دزد", "phone": "0700000000" });
    let r = t.push(&PushRequest { protocol: 1, device_id, groups: vec![ChangeGroup { group_id: "g".into(),
        changes: vec![Change { entity: "customers".into(), id: foreign.clone(), base_version: 0, row }] }] }).unwrap();
    assert_ne!(r.results[0].status, GroupStatus::Applied, "{:?}", r.results[0]);
    assert_eq!(sb.query_text(&format!("SELECT full_name FROM nano.customers WHERE id = '{foreign}' AND shop_id = '{shop1}'")), "احمد");
}

fn transport(sb: &Supabase, d: &Desktop) -> SupabaseTransport {
    let token = d.secrets.get(DEVICE_TOKEN).unwrap().unwrap();
    SupabaseTransport::new(&Endpoint::new(&sb.url, KEY).unwrap(), Some(token)).unwrap()
}

#[test]
fn same_bicycle_sold_offline_on_two_computers() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (&a.api, &b.api);
    let bike = call(a, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "E1", "frame_serial": "DUP-1", "sale_price": 50000, "warranty_months": 12, "status": "in_stock" } }));
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));
    let cust = call(b, &tb, "customers.list", json!({}))["rows"][0]["id"].clone();
    call(a, &ta, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike["id"], "unit_price": 50000 }] }));
    let sale_b = call(b, &tb, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike["id"], "unit_price": 50000 }] }));
    call(a, &ta, "sync.run", json!({}));
    let r = call(b, &tb, "sync.run", json!({}));
    assert!(r["report"]["conflicts"].as_i64().unwrap() + r["report"]["rejected"].as_i64().unwrap() >= 1, "{r}");
    let conflicts = call(b, &tb, "sync.conflicts", json!({}));
    let c = conflicts.as_array().unwrap().iter().find(|c| c["local_rows"].as_array().unwrap().iter().any(|r| r["entity"] == json!("sales"))).unwrap().clone();
    assert!(b.call(Some(&tb), "sales.get", json!({ "id": sale_b["sale"]["id"] })).is_ok());
    call(b, &tb, "sync.resolve", json!({ "id": c["id"], "resolution": "server" }));
    call(b, &tb, "sync.run", json!({}));
    assert_eq!(b.call(Some(&tb), "sales.get", json!({ "id": sale_b["sale"]["id"] })).unwrap_err().code, "NOT_FOUND");
    let bike_b = call(b, &tb, "bicycles.get", json!({ "id": bike["id"] }));
    assert_eq!(bike_b["bicycle"]["status"], json!("sold"));
    assert_eq!(bike_b["sale"]["invoice_no"].as_str().unwrap().split('-').nth(1), Some("D01"));
}

#[test]
fn concurrent_customer_edit_conflict_keep_mine() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (&a.api, &b.api);
    let id = call(b, &tb, "customers.list", json!({}))["rows"][0]["id"].clone();
    call(a, &ta, "customers.save", json!({ "row": { "id": id, "address": "کابل" } }));
    call(b, &tb, "customers.save", json!({ "row": { "id": id, "address": "مزار شریف" } }));
    call(a, &ta, "sync.run", json!({}));
    let r = call(b, &tb, "sync.run", json!({}));
    assert_eq!(r["report"]["conflicts"], json!(1), "{r}");
    assert_eq!(call(b, &tb, "customers.get", json!({ "id": id }))["customer"]["address"], json!("مزار شریف"));
    let c = call(b, &tb, "sync.conflicts", json!({}))[0].clone();
    assert_eq!(c["server_rows"][0]["row"]["address"], json!("کابل"));
    call(b, &tb, "sync.resolve", json!({ "id": c["id"], "resolution": "mine" }));
    call(b, &tb, "sync.run", json!({}));
    call(a, &ta, "sync.run", json!({}));
    assert_eq!(call(a, &ta, "customers.get", json!({ "id": id }))["customer"]["address"], json!("مزار شریف"));
    assert_eq!(call(b, &tb, "sync.status", json!({}))["conflicts"], json!(0));
}

#[test]
fn stock_ledger_merges_offline_sales() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (&a.api, &b.api);
    let p = call(a, &ta, "products.save", json!({ "row": { "name": "قفل", "sku": "LCK", "sale_price": 400 }, "opening_stock": 5 }));
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));
    let cust = call(a, &ta, "customers.list", json!({}))["rows"][0]["id"].clone();
    for (api, t) in [(a, &ta), (b, &tb)] {
        call(api, t, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "product", "item_id": p["id"], "quantity": 1, "unit_price": 400 }], "payment": { "amount": 400 } }));
    }
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));
    call(a, &ta, "sync.run", json!({}));
    for (api, t) in [(a, &ta), (b, &tb)] {
        assert_eq!(call(api, t, "products.list", json!({}))[0]["stock"], json!(3));
        assert_eq!(call(api, t, "sales.list", json!({})).as_array().unwrap().len(), 2);
        assert_eq!(call(api, t, "sync.status", json!({}))["conflicts"], json!(0));
    }
}

#[test]
fn sales_employee_sale_is_accepted() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (&a.api, &b.api);
    call(a, &ta, "users.save", json!({ "username": "sara", "full_name": "سارا", "role": "sales", "password": "sara12345" }));
    let battery = call(a, &ta, "batteries.save", json!({ "row": { "brand": "Volta", "serial": "BT-S1", "chemistry": "lithium_ion",
        "voltage": 48.0, "capacity_ah": 20.0, "sale_price": 20000, "warranty_months": 6, "status": "in_stock" } }));
    let bike = call(a, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "E1", "frame_serial": "SAL-1",
        "sale_price": 50000, "warranty_months": 12, "status": "in_stock", "battery_id": battery["id"] } }));
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));

    // Sara logs in on B (first login asks for a new password).
    let ts = login(b, "sara", "sara12345");
    if b.call(Some(&ts), "customers.list", json!({})).is_err() {
        call(b, &ts, "auth.change_password", json!({ "old_password": "sara12345", "new_password": "sara-new-123" }));
    }
    let cust = call(b, &ts, "customers.list", json!({}))["rows"][0]["id"].clone();
    let sale = call(b, &ts, "sales.create", json!({ "customer_id": cust,
        "items": [{ "item_type": "bicycle", "item_id": bike["id"], "unit_price": 50000 }], "payment": { "amount": 50000 } }));
    let r = call(b, &tb, "sync.run", json!({}));
    assert_eq!(r["report"]["rejected"], json!(0), "{r} {}", call(b, &tb, "sync.conflicts", json!({})));
    assert_eq!(r["report"]["conflicts"], json!(0), "{r}");
    call(a, &ta, "sync.run", json!({}));
    let bike_a = call(a, &ta, "bicycles.get", json!({ "id": bike["id"] }));
    assert_eq!(bike_a["bicycle"]["status"], json!("sold"), "{bike_a}");
    assert_eq!(bike_a["sale"]["id"], sale["sale"]["id"]);
}

#[test]
fn server_enforces_validation_permissions_and_revocation() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let sara = call(&a.api, &ta, "users.save", json!({ "username": "sara", "full_name": "سارا", "role": "sales", "password": "sara12345" }));
    call(&a.api, &ta, "sync.run", json!({}));
    let device_id = call(&b.api, &tb, "sync.status", json!({}))["device"]["id"].as_str().unwrap().to_string();
    let t = transport(&sb, &b);
    let now = "2026-01-01T00:00:00Z";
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
    assert!(resp.results[0].message.as_deref().unwrap().contains("صلاحیت"), "{:?}", resp.results[0]);
    assert_eq!(resp.results[1].status, GroupStatus::Rejected, "{:?}", resp.results[1]);
    assert_eq!(sb.query_text(&format!("SELECT role FROM nano.users WHERE id = '{}'", sara["id"].as_str().unwrap())), "sales");

    // Device id spoofing and bad keys refused.
    let err = t.push(&PushRequest { protocol: 1, device_id: uuid::Uuid::new_v4().to_string(), groups: vec![] }).unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
    let bad = SupabaseTransport::new(&Endpoint::new(&sb.url, KEY).unwrap(), Some("x".repeat(64))).unwrap();
    assert_eq!(bad.pull(0, 10).unwrap_err().code, "DEVICE_UNAUTHORIZED");
    // Without a key nothing is readable.
    let (status, _) = sb.rpc("nano_pull", None, json!({ "cursor": 0 }));
    assert_eq!(status, 401);
    // Tables are not reachable directly: only the functions are granted.
    let (status, _) = sb.rpc("apply_changes", None, json!({}));
    assert_eq!(status, 404);

    // The operator blocks computer B.
    sb.sql(&format!("SELECT nano.revoke_device('{device_id}')"));
    assert_eq!(t.pull(0, 10).unwrap_err().code, "DEVICE_UNAUTHORIZED");
    // B keeps working offline; changes stay queued.
    call(&b.api, &tb, "customers.save", json!({ "row": { "full_name": "بعد از مسدود شدن", "phone": "0700999888" } }));
    let err = b.api.call(Some(&tb), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "DEVICE_UNAUTHORIZED");
    assert!(call(&b.api, &tb, "sync.status", json!({}))["pending_groups"].as_i64().unwrap() >= 1);
    // An administrator reconnects B from the synchronization page; the queue is sent.
    let shop_id = call(&b.api, &tb, "sync.status", json!({}))["server"]["shop_id"].clone();
    call(&b.api, &tb, "device.register", json!({ "shop_id": shop_id, "admin_username": "admin", "admin_password": "admin1234" }));
    assert_eq!(call(&b.api, &tb, "sync.status", json!({}))["pending_groups"], json!(0));
}

#[test]
fn server_restored_from_older_backup_is_detected_and_refilled() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (&a.api, &b.api);
    let backup_seq = sb.query_i64("SELECT last_value FROM nano.change_seq");

    let battery = call(a, &ta, "batteries.save", json!({ "row": { "brand": "Volta", "serial": "BT-R1", "chemistry": "lithium_ion",
        "voltage": 48.0, "capacity_ah": 20.0, "sale_price": 20000, "warranty_months": 6, "status": "in_stock" } }));
    let bike = call(a, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "E1", "frame_serial": "RST-1",
        "sale_price": 50000, "warranty_months": 12, "status": "in_stock", "battery_id": battery["id"] } }));
    let cust = call(a, &ta, "customers.save", json!({ "row": { "full_name": "کریم", "phone": "0700333444" } }));
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));
    assert_eq!(call(b, &tb, "customers.list", json!({}))["total"], json!(2));

    // Restore the old backup: everything after `backup_seq` disappears.
    let tables = ["audit_logs", "service_orders", "warranties", "payments", "sale_items", "sales", "stock_movements",
        "products", "batteries", "bicycles", "customers", "settings", "users"];
    let mut sql = String::from("BEGIN; SET CONSTRAINTS ALL DEFERRED;");
    for t in tables {
        sql.push_str(&format!("DELETE FROM nano.{t} WHERE server_seq > {backup_seq};"));
    }
    sql.push_str(&format!("COMMIT; SELECT setval('nano.change_seq', {backup_seq}); SELECT nano.mark_restored();"));
    sb.sql(&sql);

    let err = a.call(Some(&ta), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "SERVER_RESTORED", "{err:?}");
    assert!(a.call(Some(&ta), "customers.get", json!({ "id": cust["id"] })).is_ok());

    let r = call(a, &ta, "sync.recover_server_restore", json!({}));
    assert!(r["queued"].as_i64().unwrap() >= 3, "{r}");
    let st = call(a, &ta, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
    assert_eq!(st["conflicts"], json!(0), "{st} {}", call(a, &ta, "sync.conflicts", json!({})));

    let err = b.call(Some(&tb), "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "SERVER_RESTORED");
    call(b, &tb, "sync.recover_server_restore", json!({}));
    let st = call(b, &tb, "sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
    assert_eq!(st["conflicts"], json!(0), "{st}");

    call(b, &tb, "customers.save", json!({ "row": { "full_name": "نادر", "phone": "0700555666" } }));
    call(b, &tb, "sync.run", json!({}));
    call(a, &ta, "sync.run", json!({}));
    assert_eq!(call(a, &ta, "customers.list", json!({}))["total"], json!(3));
    let bike_a = call(a, &ta, "bicycles.get", json!({ "id": bike["id"] }));
    assert_eq!(bike_a["bicycle"]["battery_id"], battery["id"], "{bike_a}");
    call(a, &ta, "customers.save", json!({ "row": { "id": cust["id"], "full_name": "کریم احمدی", "phone": "0700333444" } }));
    call(a, &ta, "sync.run", json!({}));
    call(b, &tb, "sync.run", json!({}));
    assert_eq!(call(b, &tb, "customers.get", json!({ "id": cust["id"] }))["customer"]["full_name"], json!("کریم احمدی"));
}

/// The online tables have exactly the registry's columns (plus shop_id and
/// server_seq), and the SQL validation agrees with the Rust validation.
#[test]
fn online_schema_and_validation_match_registry() {
    let sb = require_supabase!();
    for e in nano_shared::entities::ENTITIES {
        let mut expected: Vec<String> = e.all_columns().map(|c| c.name.to_string()).collect();
        expected.push("server_seq".into());
        expected.push("shop_id".into());
        expected.sort();
        let actual = sb.query_text(&format!(
            "SELECT string_agg(column_name, ',' ORDER BY column_name) FROM information_schema.columns
             WHERE table_schema = 'nano' AND table_name = '{}'", e.name));
        assert_eq!(actual, expected.join(","), "columns of nano.{}", e.name);
    }

    let id = || uuid::Uuid::new_v4().to_string();
    let argon = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaGhhc2hoYXNoaGFzaGhhc2g";
    let sale = json!({"id": id(), "invoice_no": "INV-1", "customer_id": id(), "sale_date": "2026-01-01",
        "subtotal": 1000, "discount": 100, "total": 900, "status": "completed"});
    let item = json!({"id": id(), "sale_id": id(), "item_type": "bicycle", "item_id": id(), "description": "x",
        "quantity": 1, "unit_price": 10, "discount": 0, "line_total": 10});
    let with = |base: &Value, k: &str, v: Value| { let mut b = base.clone(); b[k] = v; b };
    let cases: Vec<(&str, Value)> = vec![
        ("customers", json!({"id": id(), "full_name": "احمد", "phone": "0700 123 456"})),
        ("customers", json!({"id": id(), "full_name": " ", "phone": "0700123456"})),
        ("customers", json!({"id": id(), "full_name": "x", "phone": "abc"})),
        ("customers", json!({"id": id(), "full_name": "x", "phone": 700123456})),
        ("customers", json!({"id": "nope", "full_name": "x", "phone": "0700123456"})),
        ("customers", json!({"id": id(), "full_name": "x".repeat(121), "phone": "0700123456"})),
        ("sales", sale.clone()),
        ("sales", with(&sale, "total", json!(1000))),
        ("sales", with(&with(&sale, "discount", json!(2000)), "total", json!(-1000))),
        ("sales", with(&sale, "subtotal", json!(10.5))),
        ("sales", with(&sale, "sale_date", json!("2026-02-30"))),
        ("sales", with(&with(&with(&sale, "status", json!("voided")), "subtotal", json!(0)), "total", json!(-100))),
        ("sales", with(&sale, "status", json!("voided"))),
        ("sale_items", item.clone()),
        ("sale_items", with(&with(&item, "quantity", json!(2)), "line_total", json!(20))),
        ("sale_items", with(&item, "line_total", json!(11))),
        ("sale_items", with(&with(&item, "item_type", json!("service")), "item_id", Value::Null)),
        ("warranties", json!({"id": id(), "warranty_no": "W1", "customer_id": id(), "item_type": "battery", "item_id": id(),
            "start_date": "2026-05-01", "end_date": "2026-01-01", "status": "active"})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": "plain"})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": argon})),
        ("users", json!({"id": id(), "username": "al", "full_name": "Ali", "role": "sales", "password_hash": argon})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "boss", "password_hash": argon})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": argon, "password_bcrypt": "$2b$x"})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": argon, "permissions": "[1]"})),
        ("users", json!({"id": id(), "username": "ali", "full_name": "Ali", "role": "sales", "password_hash": argon, "permissions": "[\"sales.create\"]"})),
        ("settings", json!({"id": "store_name", "value": "x"})),
        ("settings", json!({"id": "Store-Name", "value": "x"})),
        ("bicycles", json!({"id": id(), "brand": "N", "model": "M", "frame_serial": "F", "sale_price": 1, "status": "in_stock", "model_year": 1980})),
        ("bicycles", json!({"id": id(), "brand": "N", "model": "M", "frame_serial": "F", "sale_price": -1, "status": "in_stock"})),
        ("batteries", json!({"id": id(), "brand": "V", "serial": "S", "chemistry": "lithium_ion", "sale_price": 1, "status": "in_stock", "voltage": 2000.0})),
        ("batteries", json!({"id": id(), "brand": "V", "serial": "S", "chemistry": "lithium_ion", "sale_price": 1, "status": "in_stock", "voltage": 48})),
        ("stock_movements", json!({"id": id(), "product_id": id(), "reason": "sale", "quantity": 0})),
        ("payments", json!({"id": id(), "receipt_no": "R1", "customer_id": id(), "amount": 0, "method": "cash", "payment_date": "2026-01-01", "status": "valid"})),
        ("service_orders", json!({"id": id(), "order_no": "S1", "customer_id": id(), "received_date": "2026-01-01", "problem": "p",
            "status": "delivered", "labor_cost": 1, "parts_cost": 2, "total": 3})),
        ("audit_logs", json!({"id": id(), "action": ""})),
    ];
    let mut client = postgres::Client::connect(&sb.db_url, postgres::NoTls).unwrap();
    for (entity, row) in cases {
        let rust = nano_shared::validate_row(entity, &row).err().map(|e| e.field);
        let sql = client
            .query_one("SELECT nano.validate_row($1, nano.clean_row($1, $2::text::jsonb))::text", &[&entity, &row.to_string()])
            .err()
            .map(|e| e.as_db_error().map(|d| d.message().split(':').next().unwrap().to_string()).unwrap_or_else(|| e.to_string()));
        assert_eq!(sql, rust, "{entity} {row}");
    }
}

/// With the background worker running, a sale saved on A appears on B by
/// itself within seconds: A uploads right after saving, the database
/// broadcasts on the shop channel and B downloads.
#[test]
fn changes_reach_the_other_computer_without_manual_sync() {
    let sb = require_supabase!();
    let (a, ta, b, tb) = two_computers(&sb);
    let (a, b) = (Arc::new(a.api), Arc::new(b.api));
    for api in [a.clone(), b.clone()] {
        std::thread::spawn(move || nano_core::worker::run(move || Some(api.clone()), |_, _| {}));
    }
    let wait_for = |what: &str, f: &dyn Fn() -> bool| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !f() {
            assert!(std::time::Instant::now() < until, "timed out waiting for {what}");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    };
    wait_for("realtime on B", &|| call(&b, &tb, "sync.status", json!({}))["realtime"] == json!(true));

    let cust = call(&a, &ta, "customers.save", json!({ "row": { "full_name": "زنده", "phone": "0700444555" } }));
    wait_for("customer on B", &|| b.call(Some(&tb), "customers.get", json!({ "id": cust["id"] })).is_ok());
    // And back: an edit on B reaches A.
    call(&b, &tb, "customers.save", json!({ "row": { "id": cust["id"], "full_name": "زنده", "phone": "0700444555", "address": "هرات" } }));
    wait_for("edit on A", &|| call(&a, &ta, "customers.get", json!({ "id": cust["id"] }))["customer"]["address"] == json!("هرات"));
    assert_eq!(call(&a, &ta, "sync.status", json!({}))["pending_groups"], json!(0));
}

/// Development aid, not a test: a local online database with one shop
/// ("NANO Kabul", admin / admin1234) for trying the user interface.
/// `NANO_TEST_DATABASE_URL=... cargo test -p nano-core --test supabase_e2e serve_for_manual_testing -- --ignored --nocapture`
#[test]
#[ignore]
fn serve_for_manual_testing() {
    let sb = require_supabase!();
    let (a, ta, _) = first_computer(&sb, "NANO Kabul");
    call(&a.api, &ta, "bicycles.save", json!({ "row": { "brand": "NANO", "model": "City X", "frame_serial": "FR-1001", "sale_price": 52000, "warranty_months": 12, "status": "in_stock" } }));
    call(&a.api, &ta, "sync.run", json!({}));
    first_computer(&sb, "Bike Center Herat");
    println!("online database: {}  key: {KEY}  signup code: {SIGNUP_CODE}", sb.url);
    let secs = std::env::var("NANO_SERVE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    std::thread::sleep(std::time::Duration::from_secs(secs));
}
