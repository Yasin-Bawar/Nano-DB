//! NANO Parts Manager: the warehouse core.
//!
//! These tests drive the same `nano_core::Api` the desktop shell drives, opened
//! with `Domain::Stock`. They assert the two properties the warehouse rests on:
//! the two applications never see each other's data, and nothing can change
//! stock without leaving a movement behind.

mod common;

use serde_json::json;

/// A warehouse computer carries the stock tables and none of the sales ones,
/// and a sales computer the other way round — even though one registry
/// declares both.
#[test]
fn the_two_applications_do_not_see_each_others_data() {
    let warehouse = common::TestApp::warehouse();
    let sales = common::TestApp::new();

    let table_exists = |app: &common::TestApp, name: &str| -> bool {
        let conn = app.api.conn.lock().unwrap();
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    };

    for stock_table in ["parts", "categories", "brands", "locations", "part_barcodes"] {
        assert!(table_exists(&warehouse, stock_table), "warehouse missing {stock_table}");
        assert!(!table_exists(&sales, stock_table), "sales should not have {stock_table}");
    }
    for sales_table in ["invoices", "ownership_transfers", "free_service_visits", "repair_jobs"] {
        assert!(table_exists(&sales, sales_table), "sales missing {sales_table}");
        assert!(!table_exists(&warehouse, sales_table), "warehouse should not have {sales_table}");
    }
    // The money tables belong to the warehouse alone.
    for money_table in ["expenses", "payments", "sales", "sale_items"] {
        assert!(table_exists(&warehouse, money_table), "warehouse missing {money_table}");
        assert!(!table_exists(&sales, money_table), "sales should not have {money_table}");
    }
    // The shared tables are in both: an account to log in with, settings, the
    // audit log, attachments — and the customer list, because the parts counter
    // sells to the same people the motorcycle shop does and two lists of one
    // person would mean two debts and two phone numbers.
    for shared in ["users", "settings", "audit_logs", "attachments", "customers"] {
        assert!(table_exists(&warehouse, shared), "warehouse missing {shared}");
        assert!(table_exists(&sales, shared), "sales missing {shared}");
    }
}

/// Each application refuses the other's methods outright, so a tampered client
/// cannot reach code for tables its database does not have through the one
/// `rpc` entry point. Both directions, because both are reachable.
#[test]
fn neither_application_can_call_the_others_methods() {
    let warehouse = common::TestApp::warehouse();
    // `customers.*` is absent from this list on purpose: it is shared, and both
    // applications answer it — each over its own half of the history.
    for method in ["invoices.list", "invoices.create", "reports.dashboard", "repairs.list"] {
        let err = warehouse.call_as(&warehouse.admin, method, json!({})).unwrap_err();
        assert_eq!(err.code, "NOT_FOUND", "{method} should not exist in the warehouse");
    }

    let sales = common::TestApp::new();
    for method in [
        "parts.list",
        "stock.balances",
        "purchases.list",
        "counts.list",
        "expenses.list",
        "payments.list",
        "accounting.profit",
        "accounts.receivables",
    ] {
        let err = sales.call_as(&sales.admin, method, json!({})).unwrap_err();
        assert_eq!(err.code, "NOT_FOUND", "{method} should not exist in sales");
    }

    // The shared methods answer in both.
    for app in [&warehouse, &sales] {
        app.call("sync.status", json!({}));
        app.call("settings.get", json!({}));
        app.call("auth.me", json!({}));
    }
}

/// Set-up gives the store keeper a working, encrypted database and an account:
/// the whole of phase 2's promise, checked without a window.
#[test]
fn setup_creates_a_usable_warehouse_computer() {
    let app = common::TestApp::warehouse();

    let status = app.api.call(None, "app.status", json!({})).unwrap();
    assert_eq!(status["initialized"], json!(true));
    assert_eq!(status["store_name"], json!("گدام NANO"));
    assert_eq!(status["device"]["code"], json!("D01"));
    // Not registered with a server yet: the application works on its own.
    assert_eq!(status["device"]["registered"], json!(false));

    let me = app.call("auth.me", json!({}));
    assert_eq!(me["role"], json!("admin"));

    // Nothing is queued for a server this computer has never met, and the
    // audit log already records the set-up.
    let sync = app.call("sync.status", json!({}));
    assert_eq!(sync["conflicts"], json!(0));
    let audit = app.call("audit.list", json!({}));
    let actions: Vec<&str> = audit.as_array().unwrap().iter().filter_map(|r| r["action"].as_str()).collect();
    assert!(actions.contains(&"setup.store_created"), "set-up was not audited: {actions:?}");
}

/// The warehouse settings are the warehouse's own: the invoice and warranty
/// wording belongs to the other application and is not offered here.
#[test]
fn settings_are_scoped_to_the_warehouse() {
    let app = common::TestApp::warehouse();

    let s = app.call("settings.get", json!({}));
    assert!(s.get("dispatch_note_footer").is_some());
    assert!(s.get("store_name").is_some());
    assert!(s.get("invoice_footer").is_none(), "warehouse must not carry the invoice wording");

    let saved = app.call("settings.save", json!({ "values": { "dispatch_note_footer": "تحویل گرفتم." } }));
    assert_eq!(saved["dispatch_note_footer"], json!("تحویل گرفتم."));

    let err = app
        .call_as(&app.admin, "settings.save", json!({ "values": { "invoice_footer": "x" } }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
}

/// The employee editor of each application offers only its own permissions.
#[test]
fn permission_catalog_is_the_warehouses_own() {
    let app = common::TestApp::warehouse();
    let catalog = app.call("permissions.catalog", json!({}));
    let perms: Vec<&str> = catalog["permissions"].as_array().unwrap().iter().filter_map(|p| p.as_str()).collect();
    let roles: Vec<&str> = catalog["roles"].as_array().unwrap().iter().filter_map(|r| r["role"].as_str()).collect();

    assert!(perms.contains(&"stock.move"));
    assert!(perms.contains(&"settings.manage"));
    assert!(!perms.contains(&"sales.create"));
    // `counter` is the limited account the brief asks for: sells and takes
    // money, moves no stock. `owner` reads the business wherever it is run
    // from -- what is on the shelf and what it is worth is his question
    // whichever half of the application is serving it.
    assert_eq!(roles, vec!["admin", "owner", "warehouse", "counter"]);
}
