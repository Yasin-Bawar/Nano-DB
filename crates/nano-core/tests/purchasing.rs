//! Purchasing, receiving and inventory counting.
//!
//! Receiving and posting a count both change stock, so both must do it the
//! only way the application allows: by writing a document and its movements
//! in one group. These tests check that, and that the paperwork can never
//! claim more arrived than was ordered.

mod common;

use serde_json::{json, Value};

struct Shop {
    app: common::TestApp,
    wh: String,
}

impl Shop {
    fn new() -> Self {
        let app = common::TestApp::warehouse();
        let wh = app.call("locations.list", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["kind"] == json!("warehouse"))
            .and_then(|l| l["id"].as_str())
            .unwrap()
            .to_string();
        Shop { app, wh }
    }

    fn part(&self, sku: &str, name: &str) -> String {
        self.app.call("parts.save", json!({ "row": { "sku": sku, "name_fa": name, "pack_qty": 1 } }))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn supplier(&self, name: &str) -> String {
        self.app.call("suppliers.save", json!({ "row": { "name": name, "phone": "0700111222" } }))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn on_hand(&self, part: &str) -> i64 {
        self.app.call("stock.balances", json!({ "limit": 500 }))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == json!(part))
            .and_then(|r| r["on_hand"].as_i64())
            .unwrap_or(0)
    }
}

#[test]
fn suppliers_are_kept_unique_and_cannot_vanish_once_used() {
    let s = Shop::new();
    let id = s.supplier("نمایندگی کابل");
    let err = s
        .app
        .call_as(&s.app.admin, "suppliers.save", json!({ "row": { "name": "نمایندگی کابل" } }))
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("name"));

    // Unused, so it can go.
    let spare = s.supplier("نمایندگی هرات");
    s.app.call("suppliers.delete", json!({ "id": spare }));

    // Used by a purchase, so it cannot.
    let pad = s.part("BRK-1", "لنت");
    s.app.call(
        "purchases.save",
        json!({ "supplier_id": id, "items": [{ "part_id": pad, "qty_ordered": 10, "unit_cost": 400 }] }),
    );
    assert_eq!(
        s.app.call_as(&s.app.admin, "suppliers.delete", json!({ "id": id })).unwrap_err().code,
        "BUSINESS_RULE"
    );
}

/// A delivery arrives in pieces, which is the normal case. The order tracks
/// what is still outstanding and closes itself when the last of it lands.
#[test]
fn a_purchase_can_be_received_in_parts() {
    let s = Shop::new();
    let supplier = s.supplier("نمایندگی کابل");
    let pad = s.part("BRK-1", "لنت ترمز");
    let tyre = s.part("TYR-1", "تایر");

    let po = s.app.call(
        "purchases.save",
        json!({ "supplier_id": supplier, "supplier_ref": "INV-7781", "items": [
            { "part_id": pad, "qty_ordered": 100, "unit_cost": 400 },
            { "part_id": tyre, "qty_ordered": 20, "unit_cost": 1500 }
        ]}),
    );
    let po_id = po["id"].as_str().unwrap().to_string();
    assert!(po["doc_no"].as_str().unwrap().starts_with("PO-D01-"));

    let status = |s: &Shop| -> String {
        s.app.call("purchases.get", json!({ "id": po_id }))["purchase"]["status"].as_str().unwrap().to_string()
    };
    assert_eq!(status(&s), "open");
    assert_eq!(s.on_hand(&pad), 0, "ordering does not create stock");

    // Half the pads turn up.
    s.app.call(
        "purchases.receive",
        json!({ "purchase_id": po_id, "note": "قسمت اول", "lines": [{ "part_id": pad, "qty": 60 }] }),
    );
    assert_eq!(status(&s), "partial");
    assert_eq!(s.on_hand(&pad), 60);
    // And the price from the order travelled with the goods, so valuation has
    // something to work from without anyone retyping it.
    let moves = s.app.call("stock.movements", json!({ "part_id": pad, "limit": 10 }));
    assert_eq!(moves["rows"][0]["unit_cost"], json!(400));
    assert_eq!(moves["rows"][0]["kind"], json!("receipt"));

    // The rest of the pads and all the tyres.
    s.app.call(
        "purchases.receive",
        json!({ "purchase_id": po_id, "lines": [{ "part_id": pad, "qty": 40 }, { "part_id": tyre, "qty": 20 }] }),
    );
    assert_eq!(status(&s), "closed");
    assert_eq!((s.on_hand(&pad), s.on_hand(&tyre)), (100, 20));

    // Each delivery is readable back against the order.
    let detail = s.app.call("purchases.get", json!({ "id": po_id }));
    assert_eq!(detail["receipts"].as_array().unwrap().len(), 2);
    let items = detail["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["qty_received"] == i["qty_ordered"]));
}

/// Receiving more than was ordered means the paperwork does not match the
/// goods, so it is refused rather than quietly accepted.
#[test]
fn more_than_was_ordered_cannot_be_received() {
    let s = Shop::new();
    let supplier = s.supplier("نمایندگی کابل");
    let pad = s.part("BRK-1", "لنت ترمز");
    let other = s.part("TYR-1", "تایر");
    let po = s.app.call(
        "purchases.save",
        json!({ "supplier_id": supplier, "items": [{ "part_id": pad, "qty_ordered": 10, "unit_cost": 400 }] }),
    );
    let po_id = po["id"].clone();

    let err = s
        .app
        .call_as(&s.app.admin, "purchases.receive", json!({ "purchase_id": po_id, "lines": [{ "part_id": pad, "qty": 11 }] }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(s.on_hand(&pad), 0, "a refused delivery must leave no stock behind");

    // In two goes it is still capped at ten in total.
    s.app.call("purchases.receive", json!({ "purchase_id": po_id, "lines": [{ "part_id": pad, "qty": 7 }] }));
    let err = s
        .app
        .call_as(&s.app.admin, "purchases.receive", json!({ "purchase_id": po_id, "lines": [{ "part_id": pad, "qty": 4 }] }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(s.on_hand(&pad), 7);

    // A part that is not on the order cannot be received against it.
    let err = s
        .app
        .call_as(&s.app.admin, "purchases.receive", json!({ "purchase_id": po_id, "lines": [{ "part_id": other, "qty": 1 }] }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");

    // And an order cannot be edited down below what already arrived.
    let err = s
        .app
        .call_as(
            &s.app.admin,
            "purchases.save",
            json!({ "id": po_id, "supplier_id": supplier, "items": [{ "part_id": pad, "qty_ordered": 3, "unit_cost": 400 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
}

/// Posting a count corrects exactly the differences and nothing else, and the
/// correction is an ordinary ledger movement with the count as its reason.
#[test]
fn posting_a_count_corrects_only_the_differences() {
    let s = Shop::new();
    let short = s.part("A-1", "کم‌آمده");
    let over = s.part("B-1", "زیاد‌آمده");
    let exact = s.part("C-1", "درست");
    for part in [&short, &over, &exact] {
        s.app.call("stock.receive", json!({ "lines": [{ "part_id": part, "qty": 10, "unit_cost": 100 }] }));
    }

    let count = s.app.call("counts.create", json!({ "note": "شمارش ماهانه" }));
    let count_id = count["id"].as_str().unwrap().to_string();
    assert_eq!(count["status"], json!("open"));

    // Two shelves disagree with the ledger; one agrees.
    s.app.call("counts.save_item", json!({ "row": { "count_id": count_id, "part_id": short, "counted_qty": 7 } }));
    s.app.call("counts.save_item", json!({ "row": { "count_id": count_id, "part_id": over, "counted_qty": 13 } }));
    s.app.call("counts.save_item", json!({ "row": { "count_id": count_id, "part_id": exact, "counted_qty": 10 } }));

    // Writing the sheet down changes no stock at all.
    assert_eq!((s.on_hand(&short), s.on_hand(&over), s.on_hand(&exact)), (10, 10, 10));
    let sheet = s.app.call("counts.get", json!({ "id": count_id }));
    assert_eq!(sheet["items"].as_array().unwrap().len(), 3);

    let posted = s.app.call("counts.post", json!({ "id": count_id }));
    assert_eq!(posted["corrections"], json!(2), "only the two differences are corrected");

    // The shelf is now the authority.
    assert_eq!((s.on_hand(&short), s.on_hand(&over), s.on_hand(&exact)), (7, 13, 10));

    // The correction is a real movement, filed under `count`, and the sheet
    // points at the document so the two can be read together.
    let doc_id = posted["doc"]["id"].as_str().unwrap().to_string();
    let after = s.app.call("counts.get", json!({ "id": count_id }));
    assert_eq!(after["count"]["status"], json!("posted"));
    assert_eq!(after["count"]["posted_doc_id"], json!(doc_id));
    let doc = s.app.call("stock.doc", json!({ "id": doc_id }));
    assert_eq!(doc["doc"]["kind"], json!("count"));
    assert_eq!(doc["lines"].as_array().unwrap().len(), 2);

    // A posted count is closed for good.
    assert_eq!(s.app.call_as(&s.app.admin, "counts.post", json!({ "id": count_id })).unwrap_err().code, "BUSINESS_RULE");
    let err = s
        .app
        .call_as(&s.app.admin, "counts.save_item", json!({ "row": { "count_id": count_id, "part_id": exact, "counted_qty": 1 } }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
}

/// A count that agrees with the ledger posts no correction, but is still
/// recorded as having happened.
#[test]
fn a_count_that_agrees_posts_nothing() {
    let s = Shop::new();
    let pad = s.part("A-1", "لنت");
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 5, "unit_cost": 100 }] }));

    let count = s.app.call("counts.create", json!({}));
    let id = count["id"].as_str().unwrap().to_string();
    s.app.call("counts.save_item", json!({ "row": { "count_id": id, "part_id": pad, "counted_qty": 5 } }));

    let posted = s.app.call("counts.post", json!({ "id": id }));
    assert_eq!(posted["corrections"], json!(0));
    assert!(posted["doc"].is_null(), "nothing to correct means no document");
    assert_eq!(s.app.call("counts.get", json!({ "id": id }))["count"]["status"], json!("posted"));
    assert_eq!(s.on_hand(&pad), 5);
}

/// Two open sheets for one place would each correct against a figure the other
/// had already moved.
#[test]
fn only_one_count_can_be_open_per_place() {
    let s = Shop::new();
    s.app.call("counts.create", json!({}));
    assert_eq!(s.app.call_as(&s.app.admin, "counts.create", json!({})).unwrap_err().code, "BUSINESS_RULE");

    // Cancelling frees the place again, and touches no stock.
    let open = s.app.call("counts.list", json!({}))["rows"][0]["id"].clone();
    s.app.call("counts.cancel", json!({ "id": open }));
    s.app.call("counts.create", json!({}));
}

/// Stock that moved while the count was being written down must not produce a
/// stale correction: the shelf figure is reconciled against the ledger as it
/// stands at the moment of posting.
#[test]
fn a_count_corrects_against_the_ledger_at_posting_time() {
    let s = Shop::new();
    let pad = s.part("A-1", "لنت");
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 10, "unit_cost": 100 }] }));

    let count = s.app.call("counts.create", json!({}));
    let id = count["id"].as_str().unwrap().to_string();
    // The shelf holds twelve.
    s.app.call("counts.save_item", json!({ "row": { "count_id": id, "part_id": pad, "counted_qty": 12 } }));
    // Meanwhile two more arrive, so the ledger already says twelve.
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 2, "unit_cost": 100 }] }));

    let posted = s.app.call("counts.post", json!({ "id": id }));
    assert_eq!(posted["corrections"], json!(0), "the ledger already agrees; correcting again would double-count");
    assert_eq!(s.on_hand(&pad), 12);
}

// ------------------------------------------------------------- valuation

/// Weighted average: what the stock on the shelf actually cost, not the last
/// price paid.
#[test]
fn stock_is_valued_at_the_weighted_average_of_what_was_paid() {
    let s = Shop::new();
    let pad = s.part("A-1", "لنت");

    // Ten at 400 and ten at 600 average 500.
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 10, "unit_cost": 400 }] }));
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 10, "unit_cost": 600 }] }));

    let row = |s: &Shop| -> Value {
        s.app.call("stock_reports.valuation", json!({}))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == json!(pad))
            .cloned()
            .unwrap()
    };
    let r = row(&s);
    assert_eq!(r["on_hand"], json!(20));
    assert_eq!(r["avg_cost"], json!(500));
    assert_eq!(r["value"], json!(10_000));
    // The last price paid is kept separately, as a suggestion, and is *not*
    // what the stock is valued at.
    assert_eq!(r["last_cost"], json!(600));

    // Sending stock to the shop is not a sale: the business still owns it, so
    // the average and the value are untouched.
    s.app.call("stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 8 }] }));
    let r = row(&s);
    assert_eq!(r["on_hand"], json!(20), "a move between our own places changes nothing we own");
    assert_eq!(r["avg_cost"], json!(500));

    // Coming back is equally neutral.
    s.app.call("stock.return", json!({ "lines": [{ "part_id": pad, "qty": 3 }] }));
    assert_eq!(row(&s)["avg_cost"], json!(500));

    // Writing stock off removes it at the average, which leaves the average
    // where it was.
    s.app.call(
        "stock.adjust",
        json!({ "kind": "damage", "note": "شکست", "lines": [{ "part_id": pad, "qty": 10 }] }),
    );
    let r = row(&s);
    assert_eq!(r["on_hand"], json!(10));
    assert_eq!(r["avg_cost"], json!(500));
    assert_eq!(r["value"], json!(5_000));

    // A cheap delivery afterwards pulls the average down, weighted by size.
    // 10 at 500 plus 10 at 100 averages 300.
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 10, "unit_cost": 100 }] }));
    assert_eq!(row(&s)["avg_cost"], json!(300));
}

/// A part that never had a priced receipt has no honest value, so it is
/// reported as unpriced rather than valued at zero.
#[test]
fn stock_with_no_recorded_price_is_reported_not_guessed() {
    let s = Shop::new();
    let unpriced = s.part("A-1", "بدون قیمت");
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": unpriced, "qty": 5 }] }));

    let v = s.app.call("stock_reports.valuation", json!({}));
    let row = v["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(unpriced)).unwrap();
    assert_eq!(row["on_hand"], json!(5));
    assert!(row["avg_cost"].is_null());
    assert!(row["value"].is_null());
    assert_eq!(v["unpriced_parts"], json!(1));
    assert_eq!(v["total_value"], json!(0));
}

/// The report the shop owner asked for: who carried what away.
#[test]
fn the_report_says_which_worker_took_which_parts() {
    let s = Shop::new();
    let pad = s.part("A-1", "لنت");
    let tyre = s.part("B-1", "تایر");
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 100, "unit_cost": 400 }] }));
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": tyre, "qty": 100, "unit_cost": 1500 }] }));

    s.app.call(
        "stock.dispatch",
        json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 10 }, { "part_id": tyre, "qty": 5 }] }),
    );
    s.app.call("stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 4 }] }));
    s.app.call("stock.dispatch", json!({ "worker_name": "محمود", "lines": [{ "part_id": tyre, "qty": 7 }] }));

    let r = s.app.call("stock_reports.by_worker", json!({}));
    let workers = r["workers"].as_array().unwrap();
    assert_eq!(workers.len(), 2);

    let ahmad = workers.iter().find(|w| w["name"] == json!("احمد")).unwrap();
    assert_eq!(ahmad["dispatch_count"], json!(2));
    assert_eq!(ahmad["part_count"], json!(2));
    assert_eq!(ahmad["total_qty"], json!(19));

    let mahmud = workers.iter().find(|w| w["name"] == json!("محمود")).unwrap();
    assert_eq!(mahmud["total_qty"], json!(7));
    // Busiest first, so the owner reads the important line first.
    assert_eq!(workers[0]["name"], json!("احمد"));

    // And which parts the counter actually gets through, busiest first:
    // 10 + 4 pads against 5 + 7 tyres.
    let parts = r["parts"].as_array().unwrap();
    assert_eq!(parts[0]["name_fa"], json!("لنت"));
    assert_eq!(parts[0]["total_qty"], json!(14));
    assert_eq!(parts[1]["name_fa"], json!("تایر"));
    assert_eq!(parts[1]["total_qty"], json!(12));

    // A receipt is not a dispatch and must not appear in this report.
    let total: i64 = workers.iter().filter_map(|w| w["total_qty"].as_i64()).sum();
    assert_eq!(total, 26);
}

/// The dashboard figures the store keeper sees first.
#[test]
fn the_dashboard_counts_stock_the_same_way_the_lists_do() {
    let s = Shop::new();
    let plenty = s.part("A-1", "کافی");
    let low = s.part("B-1", "کم");
    let gone = s.part("C-1", "تمام");
    s.app.call("parts.save", json!({ "row": { "id": low, "sku": "B-1", "name_fa": "کم", "pack_qty": 1, "min_stock": 10 } }));
    s.app.call("parts.save", json!({ "row": { "id": gone, "sku": "C-1", "name_fa": "تمام", "pack_qty": 1, "min_stock": 5 } }));
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": plenty, "qty": 50, "unit_cost": 100 }] }));
    s.app.call("stock.receive", json!({ "lines": [{ "part_id": low, "qty": 4, "unit_cost": 100 }] }));

    let d = s.app.call("stock_reports.dashboard", json!({}));
    assert_eq!(d["part_count"], json!(3));
    assert_eq!(d["total_qty"], json!(54));
    assert_eq!(d["low_stock"], json!(1));
    assert_eq!(d["out_of_stock"], json!(1), "a part with nothing left is out, not low");
    assert_eq!(d["low_stock_parts"].as_array().unwrap().len(), 2, "both need ordering");

    // Where the stock sits, and what happened lately.
    let by_location = d["by_location"].as_array().unwrap();
    assert_eq!(by_location.len(), 3, "store house, assembly store and shop");
    let wh = by_location.iter().find(|l| l["kind"] == json!("warehouse")).unwrap();
    assert_eq!(wh["qty"], json!(54));
    assert!(!d["recent_movements"].as_array().unwrap().is_empty());

    s.app.call("stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": plenty, "qty": 6 }] }));
    let d = s.app.call("stock_reports.dashboard", json!({}));
    assert_eq!(d["total_qty"], json!(54), "a dispatch moves stock, it does not consume it");
    let shop = d["by_location"].as_array().unwrap().iter().find(|l| l["kind"] == json!("shop")).unwrap();
    assert_eq!(shop["qty"], json!(6));
}

/// Reports are a separate permission from moving stock.
#[test]
fn reports_need_their_own_permission() {
    let s = Shop::new();
    s.app.call(
        "users.save",
        json!({ "username": "anbardar", "full_name": "انباردار", "role": "warehouse",
                "permissions": ["parts.view", "stock.view", "stock.move"], "password": "store1234" }),
    );
    let keeper = common::login(&s.app.api, "anbardar", "store1234");

    s.app.call_as(&keeper, "stock_reports.dashboard", json!({})).unwrap();
    for method in ["stock_reports.valuation", "stock_reports.by_worker", "stock_reports.movements"] {
        assert_eq!(s.app.call_as(&keeper, method, json!({})).unwrap_err().code, "FORBIDDEN", "{method}");
    }
    let _ = s.wh;
}
