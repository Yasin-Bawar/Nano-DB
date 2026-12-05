mod common;

use common::*;
use serde_json::json;

#[test]
fn setup_and_login() {
    let app = TestApp::new();
    let status = app.api.call(None, "app.status", json!({})).unwrap();
    assert_eq!(status["initialized"], json!(true));
    assert_eq!(status["store_name"], json!("NANO Kabul"));
    // Setup cannot run twice.
    let err = app.api.call(None, "setup.create_store", json!({
        "store_name": "x", "device_name": "x", "admin_username": "x2", "admin_full_name": "x", "admin_password": "abc12345"
    })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    let me = app.call("auth.me", json!({}));
    assert_eq!(me["role"], json!("admin"));
}

#[test]
fn unauthenticated_and_bad_login() {
    let app = TestApp::new();
    assert_eq!(app.api.call(None, "customers.list", json!({})).unwrap_err().code, "UNAUTHENTICATED");
    assert_eq!(app.api.call(Some("bogus"), "customers.list", json!({})).unwrap_err().code, "UNAUTHENTICATED");
    let err = app.api.call(None, "auth.login", json!({ "username": "admin", "password": "wrong" })).unwrap_err();
    assert_eq!(err.code, "INVALID_CREDENTIALS");
    for _ in 0..5 {
        let _ = app.api.call(None, "auth.login", json!({ "username": "admin", "password": "wrong" }));
    }
    let err = app.api.call(None, "auth.login", json!({ "username": "admin", "password": "admin1234" })).unwrap_err();
    assert_eq!(err.code, "LOCKED");
    // Failed logins are audited.
    let logs = app.call("audit.list", json!({ "q": "login_failed" }));
    assert!(logs.as_array().unwrap().len() >= 5);
}

#[test]
fn full_sale_flow_with_warranties_and_payments() {
    let app = TestApp::new();
    let cust = app.customer("علي احمدی"); // Arabic Yeh normalised
    let found = app.call("customers.list", json!({ "q": "علی" }));
    assert_eq!(found["total"], json!(1));

    let bike = app.bicycle("fr-1001", 60000);
    let bat = app.battery("bt-2001", 15000);
    // Install the battery on the bicycle.
    app.call("bicycles.save", json!({ "row": { "id": bike, "battery_id": bat } }));
    let b = app.call("batteries.get", json!({ "id": bat }));
    assert_eq!(b["battery"]["status"], json!("installed"));

    let helmet = app.call("products.save", json!({ "row": { "name": "کلاه ایمنی", "sku": "HLM-1", "sale_price": 800, "purchase_price": 500, "min_stock": 2 }, "opening_stock": 5 }));
    let helmet_id = helmet["id"].as_str().unwrap();

    let sale = app.call("sales.create", json!({
        "customer_id": cust,
        "sale_date": "2026-03-21",
        "items": [
            { "item_type": "bicycle", "item_id": bike, "unit_price": 60000 },
            { "item_type": "product", "item_id": helmet_id, "quantity": 2, "unit_price": 800 },
            { "item_type": "service", "description": "نصب آیینه", "unit_price": 200 }
        ],
        "discount": 600,
        "payment": { "amount": 40000, "method": "cash" }
    }));
    assert_eq!(sale["sale"]["total"], json!(60000 + 1600 + 200 - 600));
    assert_eq!(sale["paid"], json!(40000));
    assert_eq!(sale["balance"], json!(21200));
    assert!(sale["sale"]["invoice_no"].as_str().unwrap().starts_with("INV-D01-"));
    // Bicycle + installed battery warranties.
    let w = sale["warranties"].as_array().unwrap();
    assert_eq!(w.len(), 2);
    let bike_w = w.iter().find(|x| x["item_type"] == json!("bicycle")).unwrap();
    assert_eq!(bike_w["end_date"], json!("2027-03-21"));
    let bat_w = w.iter().find(|x| x["item_type"] == json!("battery")).unwrap();
    assert_eq!(bat_w["end_date"], json!("2026-09-21"));

    // Inventory updated.
    assert_eq!(app.call("bicycles.get", json!({ "id": bike }))["bicycle"]["status"], json!("sold"));
    assert_eq!(app.call("batteries.get", json!({ "id": bat }))["battery"]["status"], json!("sold"));
    let prods = app.call("products.list", json!({}));
    assert_eq!(prods[0]["stock"], json!(3));

    // Same bicycle cannot be sold twice.
    let err = app.call_as(&app.admin, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 60000 }] })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");

    // Receivables & customer balance.
    let rec = app.call("reports.receivables", json!({}));
    assert_eq!(rec["total"], json!(21200));
    let c = app.call("customers.get", json!({ "id": cust }));
    assert_eq!(c["customer"]["balance"], json!(21200));

    // Overpayment of an invoice rejected; exact payment accepted.
    let sale_id = sale["sale"]["id"].as_str().unwrap();
    let err = app.call_as(&app.admin, "payments.create", json!({ "customer_id": cust, "sale_id": sale_id, "amount": 30000 })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    app.call("payments.create", json!({ "customer_id": cust, "sale_id": sale_id, "amount": 21200, "method": "hawala", "reference": "H-77" }));
    assert_eq!(app.call("sales.get", json!({ "id": sale_id }))["balance"], json!(0));

    // Warranty lookup by serial.
    let l = app.call("warranties.lookup", json!({ "q": "FR-1001" }));
    assert_eq!(l.as_array().unwrap().len(), 1);

    // Warranty claim service order.
    let so = app.call("service.save", json!({ "row": {
        "customer_id": cust, "bicycle_id": bike, "warranty_id": bike_w["id"], "is_warranty_claim": true,
        "received_date": "2026-05-01", "problem": "موتور صدا می‌دهد", "labor_cost": 0, "parts_cost": 0
    }}));
    assert_eq!(so["status"], json!("received"));
    assert!(so["order_no"].as_str().unwrap().starts_with("SRV-"));
    let so = app.call("service.save", json!({ "row": { "id": so["id"], "status": "delivered", "work_done": "تعویض بلبرینگ" } }));
    assert!(so["delivered_date"].is_string());

    // Void the sale: stock and statuses restored, warranties voided.
    let v = app.call("sales.void", json!({ "id": sale_id, "reason": "مشتری منصرف شد" }));
    assert_eq!(v["sale"]["status"], json!("voided"));
    assert_eq!(v["payments_remaining"], json!(61200));
    assert_eq!(app.call("bicycles.get", json!({ "id": bike }))["bicycle"]["status"], json!("in_stock"));
    assert_eq!(app.call("batteries.get", json!({ "id": bat }))["battery"]["status"], json!("installed"));
    assert_eq!(app.call("products.list", json!({}))[0]["stock"], json!(5));
    let ws = app.call("warranties.list", json!({ "status": "void" }));
    assert_eq!(ws.as_array().unwrap().len(), 2);

    // Dashboard and reports run.
    let d = app.call("reports.dashboard", json!({}));
    assert!(d["bicycles_in_stock"].as_i64().unwrap() >= 1);
    let r = app.call("reports.sales", json!({ "from": "2026-01-01", "to": "2026-12-31" }));
    assert_eq!(r["voided_count"], json!(1));
    app.call("reports.inventory", json!({}));
    app.call("reports.warranties", json!({ "days": 60 }));
    app.call("reports.service", json!({ "from": "2026-01-01", "to": "2026-12-31" }));
}

#[test]
fn duplicate_serials_rejected() {
    let app = TestApp::new();
    app.bicycle("SER-1", 1000);
    let err = app.call_as(&app.admin, "bicycles.save", json!({ "row": { "brand": "x", "model": "y", "frame_serial": "ser-1", "sale_price": 1, "status": "in_stock" } })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("frame_serial"));
}

#[test]
fn sales_role_permissions() {
    let app = TestApp::new();
    app.call("users.save", json!({ "username": "sara", "full_name": "سارا", "role": "sales", "password": "sara12345" }));
    let sara = login(&app.api, "sara", "sara12345");
    let me = app.call_as(&sara, "auth.me", json!({})).unwrap();
    assert!(me["permissions"].as_array().unwrap().contains(&json!("sales.create")));

    // Cannot manage users, void sales, change settings or see costs.
    assert_eq!(app.call_as(&sara, "users.list", json!({})).unwrap_err().code, "FORBIDDEN");
    assert_eq!(app.call_as(&sara, "settings.save", json!({ "values": { "store_name": "x" } })).unwrap_err().code, "FORBIDDEN");
    assert_eq!(app.call_as(&sara, "audit.list", json!({})).unwrap_err().code, "FORBIDDEN");
    let bike = app.bicycle("S-9", 50000);
    let list = app.call_as(&sara, "bicycles.list", json!({})).unwrap();
    assert!(list[0].get("purchase_price").is_none());
    assert!(app.call("bicycles.list", json!({}))[0].get("purchase_price").is_some());

    // Selling below list price needs the discount permission.
    let cust = app.customer("مشتری");
    let err = app.call_as(&sara, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 40000 }] })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    let sale = app.call_as(&sara, "sales.create", json!({ "customer_id": cust, "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 50000 }] })).unwrap();
    let err = app.call_as(&sara, "sales.void", json!({ "id": sale["sale"]["id"], "reason": "x" })).unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");

    // Custom permissions: admin grants reports.view.
    let users = app.call("users.list", json!({}));
    let sara_row = users.as_array().unwrap().iter().find(|u| u["username"] == json!("sara")).unwrap().clone();
    app.call("users.save", json!({ "id": sara_row["id"], "username": "sara", "full_name": "سارا", "role": "sales",
        "permissions": ["sales.view", "sales.create", "customers.view", "reports.view"] }));
    // Permission change revoked the session.
    assert_eq!(app.call_as(&sara, "auth.me", json!({})).unwrap_err().code, "UNAUTHENTICATED");
    let sara = login(&app.api, "sara", "sara12345");
    assert!(app.call_as(&sara, "reports.sales", json!({})).is_ok());

    // Deactivated user cannot log in.
    app.call("users.save", json!({ "id": sara_row["id"], "username": "sara", "full_name": "سارا", "role": "sales", "active": false }));
    let err = app.api.call(None, "auth.login", json!({ "username": "sara", "password": "sara12345" })).unwrap_err();
    assert_eq!(err.code, "ACCOUNT_DISABLED");
}

#[test]
fn last_admin_protected() {
    let app = TestApp::new();
    let users = app.call("users.list", json!({}));
    let id = users[0]["id"].clone();
    let err = app.call_as(&app.admin, "users.save", json!({ "id": id, "username": "admin", "full_name": "x", "role": "sales" })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
}

#[test]
fn change_password_and_policy() {
    let app = TestApp::new();
    let err = app.call_as(&app.admin, "auth.change_password", json!({ "old_password": "admin1234", "new_password": "short" })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    app.call("auth.change_password", json!({ "old_password": "admin1234", "new_password": "newpass99" }));
    login(&app.api, "admin", "newpass99");
}

#[test]
fn settings_and_session_timeout() {
    let app = TestApp::new();
    let s = app.call("settings.save", json!({ "values": { "store_name": "نانو", "session_timeout_minutes": "30" } }));
    assert_eq!(s["store_name"], json!("نانو"));
    assert_eq!(app.api.sessions.idle_timeout().as_secs(), 1800);
    let err = app.call_as(&app.admin, "settings.save", json!({ "values": { "session_timeout_minutes": "0" } })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    let err = app.call_as(&app.admin, "settings.save", json!({ "values": { "evil": "1" } })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
}

#[test]
fn stock_cannot_go_negative() {
    let app = TestApp::new();
    let p = app.call("products.save", json!({ "row": { "name": "زنجیر", "sale_price": 300 }, "opening_stock": 1 }));
    let err = app.call_as(&app.admin, "products.adjust_stock", json!({ "product_id": p["id"], "quantity": -2, "reason": "damage" })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    let r = app.call("products.adjust_stock", json!({ "product_id": p["id"], "quantity": 4, "reason": "purchase", "unit_cost": 200 }));
    assert_eq!(r["stock"], json!(5));
}

#[test]
fn invalid_sale_lines_rejected() {
    let app = TestApp::new();
    let cust = app.customer("Line Test");
    let bike = app.bicycle("fr-9001", 50000);
    // Discount larger than the line amount.
    let err = app.call_as(&app.admin, "sales.create", json!({
        "customer_id": cust,
        "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 50000, "discount": 60000 }]
    })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("items.0"));
    // Zero / negative quantity.
    let err = app.call_as(&app.admin, "sales.create", json!({
        "customer_id": cust,
        "items": [{ "item_type": "service", "description": "نصب", "quantity": 0, "unit_price": 500 }]
    })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("items.0"));
    // Nothing was written: the bicycle is still in stock.
    let b = app.call("bicycles.get", json!({ "id": bike }));
    assert_eq!(b["bicycle"]["status"], json!("in_stock"));
}

#[test]
fn service_helpers_list_customer_items_and_technicians() {
    let app = TestApp::new();
    let cust = app.customer("Service Customer");
    let bike = app.bicycle("fr-7001", 55000);
    let bat = app.battery("bt-7001", 12000);
    app.call("bicycles.save", json!({ "row": { "id": bike, "battery_id": bat } }));
    app.call("sales.create", json!({
        "customer_id": cust,
        "items": [{ "item_type": "bicycle", "item_id": bike, "unit_price": 55000 }]
    }));
    let items = app.call("service.customer_items", json!({ "customer_id": cust }));
    let items = items.as_array().unwrap();
    // The bicycle (invoice line) and its installed battery (own warranty).
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.iter().any(|i| i["item_type"] == json!("bicycle") && i["warranty_status"] == json!("active")));
    assert!(items.iter().any(|i| i["item_type"] == json!("battery") && i["item_id"] == json!(bat)));

    // A warranty claim against the bicycle's warranty is accepted.
    let w = items.iter().find(|i| i["item_type"] == json!("bicycle")).unwrap();
    let order = app.call("service.save", json!({ "row": {
        "customer_id": cust, "bicycle_id": bike, "warranty_id": w["warranty_id"], "is_warranty_claim": true, "problem": "موتور صدا می‌دهد"
    } }));
    assert_eq!(order["status"], json!("received"));
    assert!(order["order_no"].as_str().unwrap().starts_with("SRV-"));

    let techs = app.call("service.technicians", json!({}));
    assert!(!techs.as_array().unwrap().is_empty());
}
