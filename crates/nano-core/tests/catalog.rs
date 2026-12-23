//! The parts catalog: creating and editing a part, and the duplicate guards
//! that keep one physical part from becoming two rows.

mod common;

use serde_json::json;

/// A part with sensible defaults, so each test states only what it is about.
fn part(app: &common::TestApp, sku: &str, name: &str) -> serde_json::Value {
    app.call("parts.save", json!({ "row": { "sku": sku, "name_fa": name, "unit": "piece", "pack_qty": 1 } }))
}

#[test]
fn a_part_is_created_edited_and_numbered() {
    let app = common::TestApp::warehouse();

    let created = part(&app, "BRK-100", "لنت ترمز جلو");
    assert_eq!(created["name_fa"], json!("لنت ترمز جلو"));
    // The internal number carries this computer's code, so two computers
    // working offline never produce the same one.
    assert_eq!(created["code"], json!("PRT-D01-00001"));
    assert_eq!(created["active"], json!(true));
    let id = created["id"].as_str().unwrap().to_string();

    assert_eq!(part(&app, "BRK-200", "لنت ترمز عقب")["code"], json!("PRT-D01-00002"));

    let edited = app.call(
        "parts.save",
        json!({ "row": { "id": id, "sku": "BRK-100", "name_fa": "لنت ترمز جلو", "name_en": "Front brake pad",
                         "unit": "piece", "pack_qty": 1, "min_stock": 10, "storage_location": "A-3" } }),
    );
    assert_eq!(edited["name_en"], json!("Front brake pad"));
    assert_eq!(edited["min_stock"], json!(10));
    // Editing never re-issues the number.
    assert_eq!(edited["code"], json!("PRT-D01-00001"));

    let fetched = app.call("parts.get", json!({ "id": id }));
    assert_eq!(fetched["part"]["storage_location"], json!("A-3"));
    // A part with no movements reads as zero, not as nothing.
    assert_eq!(fetched["part"]["on_hand"], json!(0));
    // And it already knows every place stock can sit: the store house, the
    // assembly store the workers build from, and the shop.
    assert_eq!(fetched["by_location"].as_array().unwrap().len(), 3);
}

/// A part number identifies a part on a supplier's invoice, so a second part
/// may not take it. The error names the field so the form can point at it.
#[test]
fn a_duplicate_part_number_is_refused() {
    let app = common::TestApp::warehouse();
    part(&app, "BRK-100", "لنت ترمز جلو");

    let err = app
        .call_as(&app.admin, "parts.save", json!({ "row": { "sku": "BRK-100", "name_fa": "لنت دیگر", "pack_qty": 1 } }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    assert_eq!(err.field.as_deref(), Some("sku"));

    // Case and stray spaces must not open a hole in the check.
    let err = app
        .call_as(&app.admin, "parts.save", json!({ "row": { "sku": " brk-100 ", "name_fa": "لنت سوم", "pack_qty": 1 } }))
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("sku"));

    // A free number is accepted, and a part keeps its own number when edited.
    let other = part(&app, "BRK-300", "لنت سوم");
    app.call(
        "parts.save",
        json!({ "row": { "id": other["id"], "sku": "BRK-300", "name_fa": "لنت سوم ویرایش‌شده", "pack_qty": 1 } }),
    );
}

#[test]
fn a_duplicate_barcode_is_refused_across_parts_and_packs() {
    let app = common::TestApp::warehouse();
    let a = app.call(
        "parts.save",
        json!({ "row": { "sku": "OIL-1", "name_fa": "روغن زنجیر", "barcode": "6901234567890", "pack_qty": 1 } }),
    );
    let b = part(&app, "OIL-2", "روغن ترمز");

    let err = app
        .call_as(
            &app.admin,
            "parts.save",
            json!({ "row": { "id": b["id"], "sku": "OIL-2", "name_fa": "روغن ترمز",
                             "barcode": "6901234567890", "pack_qty": 1 } }),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("barcode"));

    // A pack barcode shares the namespace: a scanner cannot tell a pack label
    // from a piece label, so neither may the catalog.
    app.call(
        "parts.save_barcode",
        json!({ "row": { "part_id": a["id"], "barcode": "6901234567777", "label": "کارتن ۱۲ عددی" } }),
    );
    let err = app
        .call_as(
            &app.admin,
            "parts.save",
            json!({ "row": { "id": b["id"], "sku": "OIL-2", "name_fa": "روغن ترمز",
                             "barcode": "6901234567777", "pack_qty": 1 } }),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("barcode"));

    let err = app
        .call_as(&app.admin, "parts.save_barcode", json!({ "row": { "part_id": b["id"], "barcode": "6901234567890" } }))
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("barcode"));

    assert_eq!(app.call("parts.get", json!({ "id": a["id"] }))["barcodes"].as_array().unwrap().len(), 1);
}

/// What a USB scanner does: one number in, one part out, whichever kind of
/// number it happened to be.
#[test]
fn lookup_finds_a_part_by_any_of_its_numbers() {
    let app = common::TestApp::warehouse();
    let created = app.call(
        "parts.save",
        json!({ "row": { "sku": "SPK-9", "name_fa": "شمع", "barcode": "4001234000001", "pack_qty": 1 } }),
    );
    let id = created["id"].clone();
    app.call(
        "parts.save_barcode",
        json!({ "row": { "part_id": id, "barcode": "4001234000002", "label": "بسته" } }),
    );

    for needle in ["SPK-9", "spk-9", "4001234000001", "4001234000002", "PRT-D01-00001"] {
        let found = app.call("parts.lookup", json!({ "q": needle }));
        assert_eq!(found["part"]["id"], id, "lookup failed for {needle}");
    }
    // Not found is an answer the screen reports, not an error.
    assert!(app.call("parts.lookup", json!({ "q": "0000000000" }))["part"].is_null());
    assert_eq!(app.call_as(&app.admin, "parts.lookup", json!({ "q": "  " })).unwrap_err().code, "VALIDATION");
}

#[test]
fn parts_are_searched_and_filtered() {
    let app = common::TestApp::warehouse();
    let cat = app.call("categories.save", json!({ "row": { "name_fa": "ترمز", "name_en": "Brakes" } }));
    let brand = app.call("brands.save", json!({ "row": { "name": "Bosch" } }));

    app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت ترمز", "category_id": cat["id"], "brand_id": brand["id"],
                         "compatible_models": "NANO City X، سکوتر ۲۰۰۰", "pack_qty": 1 } }),
    );
    part(&app, "TYR-1", "تایر عقب");
    let retired = part(&app, "OLD-1", "پرزه کهنه");
    app.call(
        "parts.save",
        json!({ "row": { "id": retired["id"], "sku": "OLD-1", "name_fa": "پرزه کهنه", "pack_qty": 1, "active": false } }),
    );

    let names = |params: serde_json::Value| -> Vec<String> {
        app.call("parts.list", params)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name_fa"].as_str().unwrap().to_string())
            .collect()
    };

    // A retired part stays out of the way unless it is asked for.
    assert_eq!(names(json!({})), vec!["تایر عقب", "لنت ترمز"]);
    assert_eq!(names(json!({ "include_inactive": true })).len(), 3);
    assert_eq!(names(json!({ "q": "لنت" })), vec!["لنت ترمز"]);
    assert_eq!(names(json!({ "q": "BRK" })), vec!["لنت ترمز"]);
    // The models a part fits are searchable, because that is how the shop asks
    // for it: "something for a City X".
    assert_eq!(names(json!({ "q": "City X" })), vec!["لنت ترمز"]);
    assert_eq!(names(json!({ "category_id": cat["id"] })), vec!["لنت ترمز"]);
    assert_eq!(names(json!({ "brand_id": brand["id"] })), vec!["لنت ترمز"]);

    // A list row carries the category and brand names, so rendering it needs
    // no second call.
    let row = &app.call("parts.list", json!({ "q": "لنت" }))["rows"][0];
    assert_eq!(row["category_name"], json!("ترمز"));
    assert_eq!(row["brand_name"], json!("Bosch"));
}

/// `low` and `out` must not overlap, or the dashboard counts a part that has
/// run out both as low and as out.
#[test]
fn the_low_and_out_of_stock_filters_are_disjoint() {
    let app = common::TestApp::warehouse();
    // Nothing on hand, with a minimum set: out of stock, not merely low.
    app.call("parts.save", json!({ "row": { "sku": "A-1", "name_fa": "تمام‌شده", "pack_qty": 1, "min_stock": 10 } }));
    // No minimum set at all: never reported as low, only as out.
    app.call("parts.save", json!({ "row": { "sku": "B-1", "name_fa": "بدون حد اقل", "pack_qty": 1, "min_stock": 0 } }));

    let names = |state: &str| -> Vec<String> {
        app.call("parts.list", json!({ "stock_state": state }))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name_fa"].as_str().unwrap().to_string())
            .collect()
    };

    assert_eq!(names("low"), Vec::<String>::new(), "nothing is low until it has stock to be low on");
    assert_eq!(names("out").len(), 2);
    assert_eq!(names("in"), Vec::<String>::new());

    // The same two counts never include the same part.
    for name in names("low") {
        assert!(!names("out").contains(&name), "{name} is counted twice");
    }
}

#[test]
fn categories_and_brands_refuse_duplicates_and_keep_their_parts() {
    let app = common::TestApp::warehouse();
    let cat = app.call("categories.save", json!({ "row": { "name_fa": "ترمز" } }));
    let err = app.call_as(&app.admin, "categories.save", json!({ "row": { "name_fa": "ترمز" } })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("name_fa"));

    let brand = app.call("brands.save", json!({ "row": { "name": "Bosch" } }));
    let err = app.call_as(&app.admin, "brands.save", json!({ "row": { "name": "bosch" } })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("name"));

    app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "category_id": cat["id"], "brand_id": brand["id"], "pack_qty": 1 } }),
    );

    // Each list says how many parts hang off it, and removing one that is in
    // use is refused rather than silently orphaning those parts.
    assert_eq!(app.call("categories.list", json!({}))[0]["part_count"], json!(1));
    assert_eq!(app.call("brands.list", json!({}))[0]["part_count"], json!(1));
    assert_eq!(app.call_as(&app.admin, "categories.delete", json!({ "id": cat["id"] })).unwrap_err().code, "BUSINESS_RULE");
    assert_eq!(app.call_as(&app.admin, "brands.delete", json!({ "id": brand["id"] })).unwrap_err().code, "BUSINESS_RULE");

    // An unused one goes.
    let spare = app.call("categories.save", json!({ "row": { "name_fa": "برقی" } }));
    app.call("categories.delete", json!({ "id": spare["id"] }));
    assert_eq!(app.call("categories.list", json!({})).as_array().unwrap().len(), 1);
}

/// Set-up gives the warehouse somewhere to move stock from and to, because
/// moving it between them is the store keeper's whole job.
///
/// Three, not two: the motorcycles arrive in pieces, so parts set aside for
/// the workers to build with must not be confused with parts for the shop to
/// sell. A separate place makes "how much is reserved for assembly" a question
/// with an answer.
#[test]
fn setup_creates_the_store_house_the_assembly_store_and_the_shop() {
    let app = common::TestApp::warehouse();
    let locations = app.call("locations.list", json!({}));
    let rows = locations.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    let kinds: Vec<&str> = rows.iter().filter_map(|r| r["kind"].as_str()).collect();
    for expected in ["warehouse", "assembly", "shop"] {
        assert!(kinds.contains(&expected), "no {expected} store was created: {kinds:?}");
    }
    assert!(rows.iter().all(|r| r["active"] == json!(true)));
}

/// The store keeper runs the warehouse but may not invent a new place for
/// stock to sit, nor reach the accounts and settings screens.
#[test]
fn the_warehouse_role_can_work_but_not_reconfigure() {
    let app = common::TestApp::warehouse();
    app.call(
        "users.save",
        json!({ "username": "anbardar", "full_name": "انباردار", "role": "warehouse", "password": "store1234" }),
    );
    let keeper = common::login(&app.api, "anbardar", "store1234");

    app.call_as(&keeper, "parts.save", json!({ "row": { "sku": "BRK-1", "name_fa": "لنت", "pack_qty": 1 } })).unwrap();
    app.call_as(&keeper, "parts.list", json!({})).unwrap();
    app.call_as(&keeper, "locations.list", json!({})).unwrap();

    for (method, params) in [
        ("locations.save", json!({ "row": { "code": "WH2", "name": "گدام دوم", "kind": "warehouse" } })),
        ("users.save", json!({ "username": "x2", "full_name": "x", "role": "warehouse", "password": "store1234" })),
        ("settings.save", json!({ "values": { "store_name": "x" } })),
    ] {
        let err = app.call_as(&keeper, method, params).unwrap_err();
        assert_eq!(err.code, "FORBIDDEN", "{method} must be refused for the warehouse role");
    }
}
