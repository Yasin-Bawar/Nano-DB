//! Assembly, the owner's approval, and selling a part over the counter.
//!
//! The motorcycles arrive from China in pieces. Workers build them from the
//! assembly store; finished machines wait in the main store house for a shop
//! worker to collect; and parts for the shop are sold or used in repairs.
//!
//! The rules these tests hold:
//!
//! * Parts set aside for assembly are counted separately from shop parts.
//! * The end-of-day report is filed once a day and cannot be filed twice.
//! * Goods do not reach the shop until the owner has agreed, and the person
//!   who sends them is not the person who approved them.
//! * A counter sale takes stock out of the shop and nowhere else.

mod common;

use serde_json::{json, Value};

struct Yard {
    app: common::TestApp,
    wh: String,
    asm: String,
    shop: String,
    keeper: String,
}

impl Yard {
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
                .unwrap_or_else(|| panic!("no {kind} store"))
                .to_string()
        };
        // The store keeper: runs the warehouse, but cannot approve his own
        // request to send goods to the shop.
        app.call(
            "users.save",
            json!({ "username": "anbardar", "full_name": "انباردار", "role": "warehouse", "password": "store1234" }),
        );
        let keeper = common::login(&app.api, "anbardar", "store1234");
        let (wh, asm, shop) = (find("warehouse"), find("assembly"), find("shop"));
        Yard { app, wh, asm, shop, keeper }
    }

    /// A part, said to be for assembly or for the shop (or both).
    fn part(&self, sku: &str, name: &str, purpose: &str) -> String {
        self.app.call(
            "parts.save",
            json!({ "row": { "sku": sku, "name_fa": name, "pack_qty": 1, "purpose": purpose } }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// A motorcycle model: a catalog row like any other, so dispatching and
    /// counting work for it without a second ledger.
    fn model(&self, sku: &str, name: &str) -> String {
        self.app.call(
            "parts.save",
            json!({ "row": { "sku": sku, "name_fa": name, "pack_qty": 1,
                             "item_kind": "motorcycle", "purpose": "shop", "sale_price": 85000 } }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn receive_at(&self, part: &str, location: &str, qty: i64, cost: i64) {
        self.app.call(
            "stock.receive",
            json!({ "to_location_id": location, "lines": [{ "part_id": part, "qty": qty, "unit_cost": cost }] }),
        );
    }

    fn at(&self, part: &str, location: &str) -> i64 {
        self.app.call("stock.movements", json!({ "part_id": part, "location_id": location, "limit": 2000 }))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["qty_delta"].as_i64())
            .sum()
    }
}

// ------------------------------------------------- the two kinds of part

/// Parts for building and parts for selling are the same catalog with a tag,
/// so a part that serves both purposes exists once and keeps one barcode and
/// one stock figure. Each screen is a filter.
#[test]
fn the_two_parts_screens_are_views_of_one_catalog() {
    let y = Yard::new();
    y.part("FRM-1", "چوکات", "assembly");
    y.part("BRK-1", "لنت ترمز", "shop");
    y.part("BLT-1", "پیچ", "both");

    let names = |params: Value| -> Vec<String> {
        y.app.call("parts.list", params)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name_fa"].as_str().unwrap().to_string())
            .collect()
    };

    // A part marked `both` belongs to either screen — one part serving two
    // purposes, not two rows.
    let assembly = names(json!({ "purpose": "assembly" }));
    assert!(assembly.contains(&"چوکات".to_string()));
    assert!(assembly.contains(&"پیچ".to_string()));
    assert!(!assembly.contains(&"لنت ترمز".to_string()));

    let shop = names(json!({ "purpose": "shop" }));
    assert!(shop.contains(&"لنت ترمز".to_string()));
    assert!(shop.contains(&"پیچ".to_string()));
    assert!(!shop.contains(&"چوکات".to_string()));

    // And there really is only one row for the part that serves both.
    assert_eq!(names(json!({ "q": "پیچ", "include_inactive": true })).len(), 1);
}

/// Stock set aside for the workers is counted apart from the shop's, so "how
/// many are reserved for assembly" has an answer.
#[test]
fn assembly_stock_is_counted_separately_from_shop_stock() {
    let y = Yard::new();
    let bolt = y.part("BLT-1", "پیچ", "both");
    y.receive_at(&bolt, &y.asm, 500, 5);
    y.receive_at(&bolt, &y.wh, 100, 5);

    assert_eq!(y.at(&bolt, &y.asm), 500);
    assert_eq!(y.at(&bolt, &y.wh), 100);
    assert_eq!(y.at(&bolt, &y.shop), 0);

    let row = y.app.call("stock.balances", json!({ "limit": 100 }))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(bolt))
        .cloned()
        .unwrap();
    // The business owns six hundred; the store house holds a hundred of them.
    assert_eq!(row["on_hand"], json!(600));
    assert_eq!(row["in_warehouse"], json!(100));
    assert_eq!(row["in_shop"], json!(0));
}

/// A motorcycle is a catalog row, so it can be built, stocked, dispatched and
/// counted with the machinery that already exists.
#[test]
fn a_motorcycle_is_stock_like_anything_else() {
    let y = Yard::new();
    let model = y.model("MC-CITYX", "City X");
    let listed = y.app.call("parts.list", json!({ "item_kind": "motorcycle" }));
    assert_eq!(listed["rows"].as_array().unwrap().len(), 1);
    assert_eq!(listed["rows"][0]["name_fa"], json!("City X"));
    // And it does not appear among the components it is made of.
    let parts = y.app.call("parts.list", json!({ "item_kind": "part" }));
    assert!(parts["rows"].as_array().unwrap().is_empty());
    let _ = model;
}

// ----------------------------------------------- the end-of-day report

/// The report the manager files every evening: the parts that were used, and
/// how many machines came out. Parts leave the assembly store; the finished
/// machines arrive in the store house for the shop to collect.
#[test]
fn the_daily_report_consumes_parts_and_produces_motorcycles() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    let wheel = y.part("WHL-1", "تایر", "assembly");
    let model = y.model("MC-CITYX", "City X");
    y.receive_at(&frame, &y.asm, 50, 9000);
    y.receive_at(&wheel, &y.asm, 100, 1500);

    let res = y.app.call(
        "production.record",
        json!({ "motorcycles_built": 3, "motorcycle_part_id": model, "note": "شیفت صبح",
                "lines": [{ "part_id": frame, "qty": 3 }, { "part_id": wheel, "qty": 6 }] }),
    );
    let doc = &res["doc"];
    assert!(doc["doc_no"].as_str().unwrap().starts_with("PRD-D01-"));
    assert_eq!(doc["motorcycles_built"], json!(3));

    // Parts out of the assembly store.
    assert_eq!(y.at(&frame, &y.asm), 47);
    assert_eq!(y.at(&wheel, &y.asm), 94);
    // Machines into the store house, where a shop worker can collect one.
    assert_eq!(y.at(&model, &y.wh), 3);

    // Today's report is filed, which is what the dashboard asks.
    let today = y.app.call("production.today", json!({}));
    assert_eq!(today["filed"], json!(true));
    assert_eq!(today["doc"]["motorcycles_built"], json!(3));
}

/// A day's figures are a day's figures: filing twice would count the parts
/// twice.
#[test]
fn only_one_production_report_per_day() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    y.receive_at(&frame, &y.asm, 50, 9000);

    y.app.call(
        "production.record",
        json!({ "motorcycles_built": 2, "lines": [{ "part_id": frame, "qty": 2 }] }),
    );
    let err = y
        .app
        .call_as(
            &y.app.admin,
            "production.record",
            json!({ "motorcycles_built": 1, "lines": [{ "part_id": frame, "qty": 1 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(y.at(&frame, &y.asm), 48, "the refused report must consume nothing");

    // Yesterday's can still be filed: it is one per day, not one ever.
    y.app.call(
        "production.record",
        json!({ "doc_date": "2026-12-01", "motorcycles_built": 1, "lines": [{ "part_id": frame, "qty": 1 }] }),
    );
    assert_eq!(y.at(&frame, &y.asm), 47);
}

/// The report cannot consume parts that are not in the assembly store, and a
/// refused report leaves nothing behind.
#[test]
fn production_cannot_consume_parts_that_are_not_there() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    // Received into the main store house, not the assembly store.
    y.receive_at(&frame, &y.wh, 10, 9000);

    let err = y
        .app
        .call_as(
            &y.app.admin,
            "production.record",
            json!({ "motorcycles_built": 1, "lines": [{ "part_id": frame, "qty": 1 }] }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("کافی نیست"), "unhelpful: {}", err.message);
    assert_eq!(y.at(&frame, &y.wh), 10);
    assert_eq!(y.app.call("production.today", json!({}))["filed"], json!(false));
}

/// Naming a model that is not a motorcycle would add finished machines to the
/// stock of a brake pad.
#[test]
fn the_model_on_a_report_must_be_a_motorcycle() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    y.receive_at(&frame, &y.asm, 10, 9000);

    let err = y
        .app
        .call_as(
            &y.app.admin,
            "production.record",
            json!({ "motorcycles_built": 1, "motorcycle_part_id": frame,
                    "lines": [{ "part_id": frame, "qty": 1 }] }),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("motorcycle_part_id"));
}

/// Over a period: how many were built, and how much of each part that took.
#[test]
fn the_consumption_report_shows_what_each_machine_costs_in_parts() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    let wheel = y.part("WHL-1", "تایر", "assembly");
    let model = y.model("MC-CITYX", "City X");
    y.receive_at(&frame, &y.asm, 100, 9000);
    y.receive_at(&wheel, &y.asm, 200, 1500);

    y.app.call(
        "production.record",
        json!({ "doc_date": "2026-12-01", "motorcycles_built": 2, "motorcycle_part_id": model,
                "lines": [{ "part_id": frame, "qty": 2 }, { "part_id": wheel, "qty": 4 }] }),
    );
    y.app.call(
        "production.record",
        json!({ "doc_date": "2026-12-02", "motorcycles_built": 3, "motorcycle_part_id": model,
                "lines": [{ "part_id": frame, "qty": 3 }, { "part_id": wheel, "qty": 6 }] }),
    );

    let r = y.app.call("production.consumption", json!({ "from": "2026-12-01", "to": "2026-12-31" }));
    assert_eq!(r["total_built"], json!(5));
    let wheels = r["rows"].as_array().unwrap().iter().find(|x| x["id"] == json!(wheel)).unwrap();
    assert_eq!(wheels["used"], json!(10));
    // Two wheels per machine, which is the figure that tells the owner whether
    // the shelves are being used the way he expects.
    assert_eq!(wheels["per_motorcycle"], json!(2.0));

    let list = y.app.call("production.list", json!({ "from": "2026-12-01", "to": "2026-12-31" }));
    assert_eq!(list["rows"].as_array().unwrap().len(), 2);
    assert_eq!(list["total_built"], json!(5));
    assert_eq!(list["rows"][0]["model_name"], json!("City X"));
}

// ------------------------------------------------------- the approval

/// Nothing reaches the shop until the owner has agreed.
#[test]
fn goods_reach_the_shop_only_after_the_owner_approves() {
    let y = Yard::new();
    let pad = y.part("BRK-1", "لنت ترمز", "shop");
    y.receive_at(&pad, &y.wh, 100, 400);

    // The manager asks.
    let req = y
        .app
        .call_as(
            &y.keeper,
            "transfers.create",
            json!({ "worker_name": "احمد", "note": "برای فروشگاه", "lines": [{ "part_id": pad, "qty": 20 }] }),
        )
        .unwrap();
    let req_id = req["id"].as_str().unwrap().to_string();
    assert_eq!(req["status"], json!("pending"));
    assert!(req["doc_no"].as_str().unwrap().starts_with("REQ-D01-"));
    // Asking moves nothing.
    assert_eq!(y.at(&pad, &y.wh), 100);
    assert_eq!(y.at(&pad, &y.shop), 0);

    // The manager cannot approve his own request — the whole point of it.
    let err = y.app.call_as(&y.keeper, "transfers.approve", json!({ "id": req_id })).unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
    // Nor can he post it while it waits.
    let err = y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(y.at(&pad, &y.wh), 100);

    // The owner agrees. Still nothing has moved: approval is permission, not
    // the movement itself.
    y.app.call("transfers.approve", json!({ "id": req_id, "note": "تأیید شد" }));
    assert_eq!(y.at(&pad, &y.wh), 100);

    // Now the manager moves it, which writes the dispatch into the ledger.
    let posted = y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap();
    assert_eq!((y.at(&pad, &y.wh), y.at(&pad, &y.shop)), (80, 20));
    assert!(posted["doc"]["doc_no"].as_str().unwrap().starts_with("DSP-D01-"));

    // The request and the goods that moved can be read together, and it
    // cannot be posted twice.
    let after = y.app.call("transfers.get", json!({ "id": req_id }));
    assert_eq!(after["request"]["status"], json!("posted"));
    assert_eq!(after["request"]["posted_doc_id"], posted["doc"]["id"]);
    assert_eq!(
        y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap_err().code,
        "BUSINESS_RULE"
    );
    assert_eq!((y.at(&pad, &y.wh), y.at(&pad, &y.shop)), (80, 20));
}

/// A refusal carries a reason, and refused goods never move.
#[test]
fn a_refused_request_says_why_and_moves_nothing() {
    let y = Yard::new();
    let pad = y.part("BRK-1", "لنت ترمز", "shop");
    y.receive_at(&pad, &y.wh, 100, 400);
    let req = y
        .app
        .call_as(&y.keeper, "transfers.create", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 20 }] }))
        .unwrap();
    let req_id = req["id"].as_str().unwrap().to_string();

    // A refusal the manager cannot read is a request that silently never moves.
    let err = y.app.call_as(&y.app.admin, "transfers.reject", json!({ "id": req_id })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("note"));

    y.app.call("transfers.reject", json!({ "id": req_id, "note": "فعلاً در فروشگاه جای ندارد" }));
    let after = y.app.call("transfers.get", json!({ "id": req_id }));
    assert_eq!(after["request"]["status"], json!("rejected"));
    assert_eq!(after["request"]["decision_note"], json!("فعلاً در فروشگاه جای ندارد"));
    assert_eq!(y.at(&pad, &y.wh), 100);

    let err = y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert_eq!(y.at(&pad, &y.shop), 0);
}

/// Days may pass between the owner agreeing and the manager moving the goods.
/// The approval is permission, not a promise that the stock is still there.
#[test]
fn stock_is_rechecked_when_the_approved_request_is_posted() {
    let y = Yard::new();
    let pad = y.part("BRK-1", "لنت ترمز", "shop");
    y.receive_at(&pad, &y.wh, 30, 400);

    let req = y
        .app
        .call_as(&y.keeper, "transfers.create", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 25 }] }))
        .unwrap();
    let req_id = req["id"].as_str().unwrap().to_string();
    y.app.call("transfers.approve", json!({ "id": req_id }));

    // Meanwhile most of it is written off as damaged.
    y.app.call(
        "stock.adjust",
        json!({ "kind": "damage", "note": "آب‌خوردگی در گدام", "lines": [{ "part_id": pad, "qty": 20 }] }),
    );

    let err = y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("کافی نیست"));
    assert_eq!(y.at(&pad, &y.shop), 0, "a refused posting must move nothing");
    // The request is still approved and can be posted once stock allows.
    assert_eq!(y.app.call("transfers.get", json!({ "id": req_id }))["request"]["status"], json!("approved"));
}

/// A shop worker can collect a finished motorcycle the same way he collects
/// parts — through a request the owner approves.
#[test]
fn a_shop_worker_can_collect_a_built_motorcycle() {
    let y = Yard::new();
    let frame = y.part("FRM-1", "چوکات", "assembly");
    let model = y.model("MC-CITYX", "City X");
    y.receive_at(&frame, &y.asm, 20, 9000);
    y.app.call(
        "production.record",
        json!({ "motorcycles_built": 4, "motorcycle_part_id": model, "lines": [{ "part_id": frame, "qty": 4 }] }),
    );
    assert_eq!(y.at(&model, &y.wh), 4);

    let req = y
        .app
        .call_as(
            &y.keeper,
            "transfers.create",
            json!({ "worker_name": "محمود", "note": "برای نمایش در فروشگاه",
                    "lines": [{ "part_id": model, "qty": 2 }] }),
        )
        .unwrap();
    let req_id = req["id"].as_str().unwrap().to_string();
    y.app.call("transfers.approve", json!({ "id": req_id }));
    y.app.call_as(&y.keeper, "transfers.post", json!({ "id": req_id })).unwrap();

    assert_eq!(y.at(&model, &y.wh), 2);
    assert_eq!(y.at(&model, &y.shop), 2);
    // And the trail says who took them.
    let moves = y.app.call("stock.movements", json!({ "worker_name": "محمود", "limit": 50 }));
    assert_eq!(moves["rows"].as_array().unwrap().len(), 2);
    assert!(moves["rows"].as_array().unwrap().iter().all(|m| m["part_name"] == json!("City X")));
}

/// The direct dispatch is not a way round the approval: it needs the very
/// permission the approval exists to require.
#[test]
fn the_store_keeper_cannot_bypass_the_approval() {
    let y = Yard::new();
    let pad = y.part("BRK-1", "لنت ترمز", "shop");
    y.receive_at(&pad, &y.wh, 100, 400);

    let err = y
        .app
        .call_as(&y.keeper, "stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 5 }] }))
        .unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
    assert!(err.message.contains("درخواست"), "the message should point at the request flow");
    assert_eq!(y.at(&pad, &y.shop), 0);

    // The owner, who could have approved it anyway, is not evading anything.
    y.app.call("stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 5 }] }));
    assert_eq!(y.at(&pad, &y.shop), 5);
}

// ------------------------------------------------------ counter sales

/// A customer at the counter: scan the parts, take the money, stock leaves the
/// shop.
#[test]
fn a_counter_sale_takes_stock_out_of_the_shop() {
    let y = Yard::new();
    let pad = y.app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت ترمز", "pack_qty": 1, "purpose": "shop",
                         "barcode": "6901234567890", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    y.receive_at(&pad, &y.shop, 50, 400);

    let res = y
        .app
        .call_as(
            &y.keeper,
            "parts_sales.create",
            json!({ "customer_name": "کریم", "customer_phone": "0700123456",
                    "lines": [{ "part_id": pad, "qty": 2 }] }),
        )
        .unwrap();
    let sale = &res["sale"];
    assert!(sale["doc_no"].as_str().unwrap().starts_with("PS-D01-"));
    // The catalog price was used, so the clerk typed nothing.
    assert_eq!(sale["total"], json!(1200));
    assert_eq!(y.at(&pad, &y.shop), 48);

    // The receipt can be reprinted from the sale.
    let fetched = y.app.call("parts_sales.get", json!({ "id": sale["id"] }));
    assert_eq!(fetched["lines"].as_array().unwrap().len(), 1);
    assert_eq!(fetched["lines"][0]["unit_price"], json!(600));
    assert_eq!(fetched["sale"]["customer_name"], json!("کریم"));

    // And it appears in the ledger as its own reason for stock moving.
    let moves = y.app.call("stock.movements", json!({ "kind": "sale", "limit": 20 }));
    assert_eq!(moves["rows"].as_array().unwrap().len(), 1);
    assert_eq!(moves["rows"][0]["qty_delta"], json!(-2));
}

/// The clerk may haggle, and a discount is recorded rather than hidden in the
/// prices.
#[test]
fn a_sale_can_be_discounted_and_the_price_overridden() {
    let y = Yard::new();
    let pad = y.app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    y.receive_at(&pad, &y.shop, 50, 400);

    let res = y.app.call(
        "parts_sales.create",
        json!({ "discount": 100, "lines": [{ "part_id": pad, "qty": 3, "unit_price": 500 }] }),
    );
    // 3 × 500 − 100.
    assert_eq!(res["sale"]["total"], json!(1400));
    assert_eq!(res["sale"]["discount"], json!(100));

    // A discount larger than the sale would not add up on the receipt.
    let err = y
        .app
        .call_as(
            &y.app.admin,
            "parts_sales.create",
            json!({ "discount": 99_999, "lines": [{ "part_id": pad, "qty": 1 }] }),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("discount"));
}

/// The shop cannot sell what it does not have, and a part with no price is
/// asked about rather than sold for nothing.
#[test]
fn a_sale_is_refused_when_the_shop_is_out_or_the_price_is_unknown() {
    let y = Yard::new();
    let priced = y.app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let unpriced = y.part("BRK-2", "لنت بدون قیمت", "shop");
    y.receive_at(&priced, &y.shop, 2, 400);
    y.receive_at(&unpriced, &y.shop, 5, 400);
    // Plenty in the store house, but the shop is what the counter sells from.
    y.receive_at(&priced, &y.wh, 100, 400);

    let err = y
        .app
        .call_as(&y.app.admin, "parts_sales.create", json!({ "lines": [{ "part_id": priced, "qty": 3 }] }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("فروشگاه"), "the message should say where it is short: {}", err.message);
    assert_eq!(y.at(&priced, &y.shop), 2);

    let err = y
        .app
        .call_as(&y.app.admin, "parts_sales.create", json!({ "lines": [{ "part_id": unpriced, "qty": 1 }] }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    assert!(err.message.contains("قیمت فروش"));

    // Giving a price at the counter is enough.
    y.app.call("parts_sales.create", json!({ "lines": [{ "part_id": unpriced, "qty": 1, "unit_price": 250 }] }));
    assert_eq!(y.at(&unpriced, &y.shop), 4);
}

/// A motorcycle is invoiced in NANO Sales, with a buyer, a chassis number and
/// a guarantee. Selling one over the parts counter would lose all of that.
#[test]
fn a_motorcycle_cannot_be_sold_over_the_parts_counter() {
    let y = Yard::new();
    let model = y.model("MC-CITYX", "City X");
    y.receive_at(&model, &y.shop, 2, 70000);

    let err = y
        .app
        .call_as(&y.app.admin, "parts_sales.create", json!({ "lines": [{ "part_id": model, "qty": 1 }] }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("فاکتور"), "the message should point at the sales application");
    assert_eq!(y.at(&model, &y.shop), 2);
}

/// What the counter sold, for the owner.
#[test]
fn the_sales_report_shows_what_moved_and_what_it_earned() {
    let y = Yard::new();
    let pad = y.app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    y.receive_at(&pad, &y.shop, 50, 400);
    y.app.call("parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 2 }] }));
    y.app.call("parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 3 }] }));

    let list = y.app.call("parts_sales.list", json!({}));
    assert_eq!(list["sale_count"], json!(2));
    assert_eq!(list["revenue"], json!(3000));

    let report = y.app.call("parts_sales.report", json!({}));
    assert_eq!(report["totals"]["sale_count"], json!(2));
    assert_eq!(report["parts"][0]["qty_sold"], json!(5));
    assert_eq!(report["parts"][0]["revenue"], json!(3000));

    // The dashboard shows today's takings.
    let d = y.app.call("stock_reports.dashboard", json!({}));
    assert_eq!(d["sales_today"]["count"], json!(2));
    assert_eq!(d["sales_today"]["revenue"], json!(3000));
}

/// Selling is its own permission: looking at the warehouse is not enough.
#[test]
fn selling_needs_the_parts_sales_permission() {
    let y = Yard::new();
    let pad = y.app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    y.receive_at(&pad, &y.shop, 50, 400);

    y.app.call(
        "users.save",
        json!({ "username": "nazer", "full_name": "ناظر", "role": "warehouse",
                "permissions": ["parts.view", "stock.view"], "password": "watch1234" }),
    );
    let watcher = common::login(&y.app.api, "nazer", "watch1234");

    for method in ["parts_sales.list", "parts_sales.create"] {
        let err = y
            .app
            .call_as(&watcher, method, json!({ "lines": [{ "part_id": pad, "qty": 1 }] }))
            .unwrap_err();
        assert_eq!(err.code, "FORBIDDEN", "{method}");
    }
    // The store keeper, who has it, can sell.
    y.app.call_as(&y.keeper, "parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 1 }] })).unwrap();
    assert_eq!(y.at(&pad, &y.shop), 49);
}
