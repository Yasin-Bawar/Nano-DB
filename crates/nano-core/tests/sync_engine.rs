mod common;

use common::*;
use nano_shared::sync::{GroupStatus, ServerRow};
use serde_json::json;

fn register(app: &TestApp) {
    app.call("device.register", json!({ "server_url": "https://nano.example.com", "api_key": "sb_publishable_test", "signup_code": "x" }));
}

#[test]
fn unregistered_device_cannot_sync() {
    let app = TestApp::new();
    let err = app.call_as(&app.admin, "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    let st = app.call("sync.status", json!({}));
    assert!(st["pending_groups"].as_i64().unwrap() > 0, "setup data is queued while offline");
}

#[test]
fn https_required() {
    let app = TestApp::new();
    let err = app.call_as(&app.admin, "device.register", json!({ "server_url": "http://nano.example.com", "api_key": "sb_publishable_test", "signup_code": "x" })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
}

#[test]
fn push_applies_and_marks_synced() {
    let app = TestApp::new();
    register(&app);
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0));
    assert_eq!(st["device"]["code"], json!("D07"));
    assert_eq!(st["online"], json!(true));
    // All changes made before registration were pushed.
    let pushes = app.server.pushes.lock().unwrap();
    let entities: Vec<String> = pushes.iter().flat_map(|p| p.groups.iter().flat_map(|g| g.changes.iter().map(|c| c.entity.clone()))).collect();
    assert!(entities.contains(&"users".to_string()));
    assert!(entities.contains(&"settings".to_string()));
    drop(pushes);
    let c = app.customer("کریم");
    app.call("sync.run", json!({}));
    let got = app.call("customers.get", json!({ "id": c }));
    assert_eq!(got["customer"]["sync_state"], json!("synced"));
    assert_eq!(got["customer"]["version"], json!(1));
}

#[test]
fn offline_keeps_changes_queued() {
    let app = TestApp::new();
    register(&app);
    *app.server.offline.lock().unwrap() = true;
    app.customer("آفلاین");
    let err = app.call_as(&app.admin, "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "NETWORK");
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["online"], json!(false));
    assert!(st["pending_groups"].as_i64().unwrap() >= 1);
    *app.server.offline.lock().unwrap() = false;
    app.call("sync.run", json!({}));
    assert_eq!(app.call("sync.status", json!({}))["pending_groups"], json!(0));
}

#[test]
fn conflict_is_recorded_and_local_data_kept() {
    let app = TestApp::new();
    register(&app);
    let c = app.customer("نسخه محلی");
    app.call("sync.run", json!({}));
    app.call("customers.save", json!({ "row": { "id": c, "address": "کابل، کارته 3" } }));
    *app.server.push_status.lock().unwrap() = Some((GroupStatus::Conflict, "changed elsewhere".into()));
    app.call("sync.run", json!({}));
    *app.server.push_status.lock().unwrap() = None;

    let conflicts = app.call("sync.conflicts", json!({}));
    let arr = conflicts.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    // Local edit still present.
    let got = app.call("customers.get", json!({ "id": c }));
    assert_eq!(got["customer"]["address"], json!("کابل، کارته 3"));
    assert_eq!(got["customer"]["sync_state"], json!("conflict"));

    // A pulled server row must not overwrite the conflicted local row.
    let mut server_row = arr[0]["server_rows"][0]["row"].clone();
    server_row["address"] = json!("هرات");
    app.server.pull_rows.lock().unwrap().push(ServerRow { entity: "customers".into(), server_seq: 900, row: server_row });
    app.call("sync.run", json!({}));
    assert_eq!(app.call("customers.get", json!({ "id": c }))["customer"]["address"], json!("کابل، کارته 3"));

    // Keep mine → re-queued on top of the server version and pushed.
    app.call("sync.resolve", json!({ "id": arr[0]["id"], "resolution": "mine" }));
    app.call("sync.run", json!({}));
    let got = app.call("customers.get", json!({ "id": c }));
    assert_eq!(got["customer"]["sync_state"], json!("synced"));
    assert_eq!(got["customer"]["version"], json!(3));
    assert_eq!(app.call("sync.conflicts", json!({})).as_array().unwrap().len(), 0);
    let all = app.call("sync.conflicts", json!({ "include_resolved": true }));
    assert_eq!(all[0]["resolution"], json!("mine"));
}

#[test]
fn rejected_sale_accept_server_hides_local_rows() {
    let app = TestApp::new();
    register(&app);
    let cust = app.customer("خریدار");
    let bike = app.bicycle("CF-1", 1000);
    app.call("sync.run", json!({}));
    let server_bike = app.call("bicycles.get", json!({ "id": bike }))["bicycle"].clone();
    assert_eq!(server_bike["status"], json!("in_stock"));
    app.server.server_copies.lock().unwrap().insert(bike.clone(), server_bike);
    let sale = app.call("sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 1000 }] }));
    *app.server.push_status.lock().unwrap() = Some((GroupStatus::Rejected, "bicycle already sold".into()));
    app.call("sync.run", json!({}));
    *app.server.push_status.lock().unwrap() = None;
    let conflicts = app.call("sync.conflicts", json!({}));
    let sale_conflict = conflicts.as_array().unwrap().iter().find(|c| c["kind"] == json!("rejected") && c["local_rows"].as_array().unwrap().iter().any(|r| r["entity"] == json!("sales"))).unwrap().clone();
    app.call("sync.resolve", json!({ "id": sale_conflict["id"], "resolution": "server" }));
    // Local-only sale hidden, bicycle back to server copy (in stock).
    let err = app.call_as(&app.admin, "sales.get", json!({ "id": sale["sale"]["id"] })).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");
    assert_eq!(app.call("bicycles.get", json!({ "id": bike }))["bicycle"]["status"], json!("in_stock"));
    // The discarded data is still preserved in the conflict record.
    let all = app.call("sync.conflicts", json!({ "include_resolved": true }));
    assert!(all.as_array().unwrap().iter().any(|c| c["resolution"] == json!("server")));
}

#[test]
fn pull_applies_remote_rows() {
    let app = TestApp::new();
    register(&app);
    let id = uuid::Uuid::new_v4().to_string();
    app.server.pull_rows.lock().unwrap().push(ServerRow {
        entity: "customers".into(),
        server_seq: 1000,
        row: json!({ "id": id, "version": 1, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "deleted": false, "full_name": "از کمپیوتر دیگر", "phone": "0799000000", "origin_device": "other" }),
    });
    app.call("sync.run", json!({}));
    let got = app.call("customers.get", json!({ "id": id }));
    assert_eq!(got["customer"]["full_name"], json!("از کمپیوتر دیگر"));
    assert_eq!(got["customer"]["sync_state"], json!("synced"));
}

#[test]
fn groups_sharing_a_row_are_pushed_together() {
    let app = TestApp::new();
    register(&app);
    // Offline: a battery is received, then fitted to a new bicycle. The
    // battery's first group is sent with its current row, which points at
    // the bicycle, so both operations must reach the server as one group.
    *app.server.offline.lock().unwrap() = true;
    let battery = app.battery("BT-M1", 20000);
    let bike = app.call("bicycles.save", json!({ "row": {
        "brand": "NANO", "model": "E1", "frame_serial": "FR-M1", "sale_price": 50000,
        "warranty_months": 12, "status": "in_stock", "battery_id": battery } }))["id"].as_str().unwrap().to_string();
    let unrelated = app.customer("مستقل");
    *app.server.offline.lock().unwrap() = false;
    app.server.pushes.lock().unwrap().clear();
    app.call("sync.run", json!({}));
    let pushes = app.server.pushes.lock().unwrap();
    let groups: Vec<_> = pushes.iter().flat_map(|p| p.groups.iter()).collect();
    let with = |id: &str| groups.iter().filter(|g| g.changes.iter().any(|c| c.id == id)).count();
    assert_eq!(with(&battery), 1, "battery is sent once");
    let g = groups.iter().find(|g| g.changes.iter().any(|c| c.id == battery)).unwrap();
    assert!(g.changes.iter().any(|c| c.id == bike), "bicycle travels with its battery");
    assert!(!g.changes.iter().any(|c| c.id == unrelated), "unrelated work stays separate");
    drop(pushes);
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
}

#[test]
fn secret_supabase_keys_are_refused() {
    let app = TestApp::new();
    for key in ["sb_secret_abc", "eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoic2VydmljZV9yb2xlIn0.x"] {
        let err = app
            .call_as(&app.admin, "device.register", json!({ "server_url": "https://x.supabase.co", "api_key": key, "signup_code": "x" }))
            .unwrap_err();
        assert_eq!(err.code, "VALIDATION", "{key}");
    }
}

#[test]
fn shops_listed_and_new_shop_registered_with_store_name() {
    let app = TestApp::new();
    let shops = app.call_as(&app.admin, "setup.list_shops", json!({ "server_url": "https://x.supabase.co", "api_key": "sb_publishable_test" })).unwrap();
    assert_eq!(shops[0]["name"], json!("NANO Kabul"));
    register(&app);
    let req = app.server.registers.lock().unwrap()[0].clone();
    assert_eq!(req.shop_name.as_deref(), Some("NANO Kabul"));
    assert_eq!(req.signup_code.as_deref(), Some("x"));
    assert!(req.shop_id.is_none());
    let status = app.call("app.status", json!({}));
    assert_eq!(status["server"]["shop_id"], json!("22222222-2222-4222-8222-222222222222"));
    assert_eq!(status["server"]["url"], json!("https://nano.example.com"));
}
