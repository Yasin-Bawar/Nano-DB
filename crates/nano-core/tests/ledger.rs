//! The stock ledger.
//!
//! The warehouse's whole claim to being trustworthy rests on two properties,
//! and these tests exist to hold them:
//!
//! 1. A balance is the sum of the ledger, so no screen can set a quantity.
//! 2. Every change leaves a document saying who did what, when and why.

mod common;

use serde_json::{json, Value};

struct Warehouse {
    app: common::TestApp,
    wh: String,
    shop: String,
}

impl Warehouse {
    fn new() -> Self {
        let app = common::TestApp::warehouse();
        let locations = app.call("locations.list", json!({}));
        let find = |kind: &str| -> String {
            locations
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["kind"] == json!(kind))
                .and_then(|l| l["id"].as_str())
                .unwrap()
                .to_string()
        };
        let wh = find("warehouse");
        let shop = find("shop");
        Warehouse { app, wh, shop }
    }

    fn part(&self, sku: &str, name: &str) -> String {
        self.app.call("parts.save", json!({ "row": { "sku": sku, "name_fa": name, "pack_qty": 1 } }))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// Stock on hand at one place, read the way every screen reads it.
    fn at(&self, part: &str, location: &str) -> i64 {
        let rows = self.app.call("stock.movements", json!({ "part_id": part, "location_id": location, "limit": 2000 }));
        rows["rows"].as_array().unwrap().iter().filter_map(|r| r["qty_delta"].as_i64()).sum()
    }

    /// The figure the stock list shows for a part.
    fn balance_row(&self, part: &str) -> Value {
        let rows = self.app.call("stock.balances", json!({ "limit": 500 }));
        rows["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == json!(part))
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn receive(&self, part: &str, qty: i64, cost: i64) -> Value {
        self.app.call(
            "stock.receive",
            json!({ "lines": [{ "part_id": part, "qty": qty, "unit_cost": cost }] }),
        )
    }
}

/// The flow the whole application exists for: goods arrive, a worker carries
/// some to the shop, and the trail says who took what.
#[test]
fn a_worker_takes_parts_to_the_shop_and_the_report_says_so() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");

    w.receive(&pad, 100, 450);
    assert_eq!(w.at(&pad, &w.wh), 100);
    assert_eq!(w.at(&pad, &w.shop), 0);

    let dispatch = w.app.call(
        "stock.dispatch",
        json!({ "worker_name": "احمد", "note": "برای فروشگاه", "lines": [{ "part_id": pad, "qty": 20 }] }),
    );
    let doc_no = dispatch["doc"]["doc_no"].as_str().unwrap().to_string();
    assert!(doc_no.starts_with("DSP-D01-"), "unexpected document number {doc_no}");

    // Twenty left the store house and twenty arrived at the shop. The total
    // held is unchanged, because a move is not a loss.
    assert_eq!(w.at(&pad, &w.wh), 80);
    assert_eq!(w.at(&pad, &w.shop), 20);
    let row = w.balance_row(&pad);
    assert_eq!(row["in_warehouse"], json!(80));
    assert_eq!(row["in_shop"], json!(20));
    assert_eq!(row["on_hand"], json!(100));

    // The report the shop owner reads: these parts went to the shop, and this
    // is the man who took them.
    let by_worker = w.app.call("stock.movements", json!({ "worker_name": "احمد", "limit": 100 }));
    let rows = by_worker["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "a move is two ledger rows: out of one place and into the other");
    assert!(rows.iter().all(|r| r["worker_name"] == json!("احمد")));
    assert!(rows.iter().all(|r| r["kind"] == json!("dispatch")));
    assert!(rows.iter().all(|r| r["part_name"] == json!("لنت ترمز")));
    assert_eq!(rows.iter().filter_map(|r| r["qty_delta"].as_i64()).sum::<i64>(), 0);

    // And the document itself, for the slip the worker signs. One line per
    // part, not one per ledger leg.
    let doc = w.app.call("stock.doc", json!({ "id": dispatch["doc"]["id"] }));
    assert_eq!(doc["doc"]["worker_name"], json!("احمد"));
    assert_eq!(doc["doc"]["from_name"], json!("انبار مرکزی"));
    assert_eq!(doc["doc"]["to_name"], json!("فروشگاه"));
    let lines = doc["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["qty"], json!(20));
    assert_eq!(lines[0]["part_name"], json!("لنت ترمز"));
}

/// The shop sends parts back, and the ledger simply runs the other way.
#[test]
fn the_shop_can_send_parts_back() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 50, 400);
    w.app.call("stock.dispatch", json!({ "worker_name": "محمود", "lines": [{ "part_id": pad, "qty": 30 }] }));
    assert_eq!((w.at(&pad, &w.wh), w.at(&pad, &w.shop)), (20, 30));

    w.app.call(
        "stock.return",
        json!({ "worker_name": "محمود", "note": "فروش نشد", "lines": [{ "part_id": pad, "qty": 12 }] }),
    );
    assert_eq!((w.at(&pad, &w.wh), w.at(&pad, &w.shop)), (32, 18));
    // Still fifty pieces in total: nothing was created or destroyed.
    assert_eq!(w.balance_row(&pad)["on_hand"], json!(50));

    // The shop cannot send back more than it holds.
    let err = w
        .app
        .call_as(&w.app.admin, "stock.return", json!({ "lines": [{ "part_id": pad, "qty": 19 }] }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("کافی نیست"), "unhelpful message: {}", err.message);
}

/// A dispatch bigger than the shelf holds is refused, and refused as a whole:
/// a document is all-or-nothing.
#[test]
fn stock_cannot_go_negative_and_a_refused_document_leaves_nothing_behind() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    let tyre = w.part("TYR-1", "تایر");
    w.receive(&pad, 10, 100);
    w.receive(&tyre, 10, 100);

    // The second line cannot be met, so neither line is written.
    let err = w
        .app
        .call_as(
            &w.app.admin,
            "stock.dispatch",
            json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 5 }, { "part_id": tyre, "qty": 99 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(w.at(&pad, &w.wh), 10, "a refused document must not move the first line");
    assert_eq!(w.at(&tyre, &w.wh), 10);

    // The same part twice on one document is added up before the check, so it
    // cannot be used to take more than is there.
    let err = w
        .app
        .call_as(
            &w.app.admin,
            "stock.dispatch",
            json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 6 }, { "part_id": pad, "qty": 6 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(w.at(&pad, &w.wh), 10);
}

/// Nothing may alter stock without saying why, and nothing may rewrite what
/// already happened.
#[test]
fn stock_only_changes_through_a_recorded_movement() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 10, 100);

    // A correction needs a reason in words.
    let err = w
        .app
        .call_as(
            &w.app.admin,
            "stock.adjust",
            json!({ "kind": "adjustment", "lines": [{ "part_id": pad, "qty": 5 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    assert_eq!(err.field.as_deref(), Some("note"));

    // With one, it goes through and is visible as its own kind of movement.
    w.app.call(
        "stock.adjust",
        json!({ "kind": "adjustment", "note": "دو عدد در شمارش اضافه پیدا شد", "lines": [{ "part_id": pad, "qty": 2 }] }),
    );
    assert_eq!(w.at(&pad, &w.wh), 12);

    // Damage takes stock out and is recorded as damage, not as a correction.
    w.app.call(
        "stock.adjust",
        json!({ "kind": "damage", "note": "در انتقال شکست", "lines": [{ "part_id": pad, "qty": 3 }] }),
    );
    assert_eq!(w.at(&pad, &w.wh), 9);

    let kinds: Vec<String> = w.app.call("stock.movements", json!({ "part_id": pad, "limit": 100 }))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["kind"].as_str().map(str::to_string))
        .collect();
    assert!(kinds.contains(&"receipt".to_string()));
    assert!(kinds.contains(&"adjustment".to_string()));
    assert!(kinds.contains(&"damage".to_string()));

    // The ledger is append-only: the registry says so and the writer enforces
    // it, so no code path can rewrite a movement that already happened.
    let movement_id = w.app.call("stock.movements", json!({ "part_id": pad, "limit": 1 }))["rows"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let conn = w.app.api.conn.lock().unwrap();
    let def = nano_shared::entity("stock_movements").unwrap();
    assert!(def.insert_only, "the stock ledger must be append-only");
    // And the row really is there to be summed.
    let n: i64 = conn
        .query_row("SELECT count(*) FROM stock_movements WHERE id = ?1", [&movement_id], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

/// A correction may not drive a place below zero either — otherwise the
/// "adjustment" is just a way round the availability check.
#[test]
fn a_correction_cannot_make_stock_negative() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 4, 100);

    let err = w
        .app
        .call_as(
            &w.app.admin,
            "stock.adjust",
            json!({ "kind": "adjustment", "note": "اشتباه", "lines": [{ "part_id": pad, "qty": -9 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(w.at(&pad, &w.wh), 4);

    // Down to exactly zero is fine: that is a shelf that really is empty.
    w.app.call(
        "stock.adjust",
        json!({ "kind": "adjustment", "note": "شمارش", "lines": [{ "part_id": pad, "qty": -4 }] }),
    );
    assert_eq!(w.at(&pad, &w.wh), 0);
}

/// A document and all of its ledger rows go to the server as one group, so a
/// dispatch can never arrive half-applied.
#[test]
fn a_document_and_its_lines_sync_as_one_group() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    let tyre = w.part("TYR-1", "تایر");
    w.receive(&pad, 10, 100);
    w.receive(&tyre, 10, 100);

    let before = w.app.call("sync.status", json!({}))["pending_groups"].as_i64().unwrap();
    w.app.call(
        "stock.dispatch",
        json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 2 }, { "part_id": tyre, "qty": 3 }] }),
    );
    let after = w.app.call("sync.status", json!({}))["pending_groups"].as_i64().unwrap();
    assert_eq!(after - before, 1, "one document plus four ledger rows must be one group");
}

/// Worker names are typed by hand, so the application offers what was typed
/// before. Without it one man becomes three spellings and the per-worker
/// report falls apart.
#[test]
fn previous_worker_names_are_offered_back() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 100, 100);

    for name in ["احمد", "محمود", "احمد"] {
        w.app.call("stock.dispatch", json!({ "worker_name": name, "lines": [{ "part_id": pad, "qty": 1 }] }));
    }

    let workers = w.app.call("stock.workers", json!({}));
    let rows = workers.as_array().unwrap();
    assert_eq!(rows.len(), 2, "the same name twice is one worker");
    let ahmad = rows.iter().find(|r| r["name"] == json!("احمد")).unwrap();
    assert_eq!(ahmad["dispatch_count"], json!(2));
}

/// Receiving is the only place a purchase price is learnt, so it refreshes the
/// suggestion shown next time — but the ledger keeps what each delivery
/// actually cost, which is what valuation is computed from.
#[test]
fn receiving_remembers_the_price_without_losing_the_old_ones() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 10, 400);
    w.receive(&pad, 10, 500);

    assert_eq!(w.balance_row(&pad)["last_cost"], json!(500));
    let costs: Vec<i64> = w.app.call("stock.movements", json!({ "part_id": pad, "limit": 100 }))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["unit_cost"].as_i64())
        .collect();
    assert!(costs.contains(&400) && costs.contains(&500), "each delivery keeps its own price: {costs:?}");
}

/// A dispatch without a name is refused: the report it feeds is the point.
#[test]
fn a_dispatch_must_name_the_worker() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 10, 100);

    for bad in [json!({}), json!({ "worker_name": "   " })] {
        let mut params = bad.as_object().unwrap().clone();
        params.insert("lines".into(), json!([{ "part_id": pad, "qty": 1 }]));
        let err = w.app.call_as(&w.app.admin, "stock.dispatch", Value::Object(params)).unwrap_err();
        assert_eq!(err.code, "VALIDATION");
        assert_eq!(err.field.as_deref(), Some("worker_name"));
    }
}

/// An empty document would add rows to the ledger that mean nothing.
#[test]
fn a_document_with_no_lines_is_refused() {
    let w = Warehouse::new();
    let err = w
        .app
        .call_as(&w.app.admin, "stock.dispatch", json!({ "worker_name": "احمد", "lines": [] }))
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("lines"));
}

/// The warehouse role may move stock; viewing alone is not enough to change it.
#[test]
fn moving_stock_needs_the_stock_move_permission() {
    let w = Warehouse::new();
    let pad = w.part("BRK-100", "لنت ترمز");
    w.receive(&pad, 10, 100);

    w.app.call(
        "users.save",
        json!({ "username": "nazer", "full_name": "ناظر", "role": "warehouse",
                "permissions": ["parts.view", "stock.view"], "password": "watch1234" }),
    );
    let watcher = common::login(&w.app.api, "nazer", "watch1234");

    w.app.call_as(&watcher, "stock.balances", json!({})).unwrap();
    w.app.call_as(&watcher, "stock.movements", json!({})).unwrap();
    let err = w
        .app
        .call_as(&watcher, "stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 1 }] }))
        .unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
    assert_eq!(w.at(&pad, &w.wh), 10);
}
