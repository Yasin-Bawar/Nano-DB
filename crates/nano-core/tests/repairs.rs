mod common;

use common::*;
use serde_json::json;

/// The whole counter-to-bench flow for a battery left at the shop: booked in
/// against a customer nobody has written down before, three complaints logged,
/// then worked through and closed.
#[test]
fn a_battery_is_booked_in_and_mended() {
    let app = TestApp::new();

    let out = app.call(
        "repairs.save",
        json!({
            "row": {
                "kind": "battery",
                // A walk-in: no record of him, so his name is simply written down.
                "customer_name": "نور محمد", "customer_phone": "0799000111",
                "mc_chassis_no": "ch-5510",
                "bat_brand": "Volta", "bat_serial": "bt-77", "bat_chemistry": "lifepo4",
                "bat_voltage": 60.0, "bat_capacity_ah": 32.0, "bat_count": 1,
                "notes": "مشتری می‌گوید دو هفته است خراب شده"
            },
            "problems": [
                { "title": "شارژ نمی‌شود", "detail": "چارجر وصل است اما چراغ روشن نمی‌شود" },
                { "title": "زود خالی می‌شود" },
                { "title": "" }
            ]
        }),
    );
    let job = &out["job"];
    let id = job["id"].as_str().unwrap().to_string();

    assert_eq!(job["job_no"], json!("REP-D01-00001"));
    assert_eq!(job["kind"], json!("battery"));
    assert_eq!(job["status"], json!("received"));
    assert_eq!(job["received_date"], json!(nano_core::util::today()));
    // Identifiers are upper-cased so a later search finds them however typed.
    assert_eq!(job["mc_chassis_no"], json!("CH-5510"));
    assert_eq!(job["bat_serial"], json!("BT-77"));
    // The walk-in's name stands in for a customer record.
    assert!(job["customer_id"].is_null());
    assert_eq!(job["display_name"], json!("نور محمد"));

    // The blank third complaint was dropped rather than stored empty.
    assert_eq!(out["problems"].as_array().unwrap().len(), 2);
    assert_eq!(job["problem_count"], json!(2));
    assert_eq!(job["problem_fixed"], json!(0));

    // The bench picks it up.
    let started = app.call("repairs.set_status", json!({ "id": id, "status": "in_progress" }));
    assert_eq!(started["job"]["status"], json!("in_progress"));

    // A complaint the customer remembered later.
    let with_extra = app.call("repairs.add_problem", json!({ "job_id": id, "title": "بوی سوختگی می‌دهد" }));
    assert_eq!(with_extra["problems"].as_array().unwrap().len(), 3);

    // Tick each one off; the count follows.
    for (n, problem) in with_extra["problems"].as_array().unwrap().iter().enumerate() {
        let after = app.call(
            "repairs.set_problem_fixed",
            json!({ "id": problem["id"], "is_fixed": true, "fixed_note": "تعویض شد" }),
        );
        assert_eq!(after["job"]["problem_fixed"], json!(n + 1));
    }
    let all = app.call("repairs.get", json!({ "id": id }));
    assert!(all["problems"].as_array().unwrap().iter().all(|p| p["is_fixed"] == json!(true)));
    assert_eq!(all["problems"][0]["fixed_date"], json!(nano_core::util::today()));
    assert_eq!(all["problems"][0]["fixed_note"], json!("تعویض شد"));

    // Closing the job records the work and stamps the day it was mended.
    let fixed = app.call(
        "repairs.set_status",
        json!({ "id": id, "status": "fixed", "work_done": "سلول تبدیل شد", "technician": "ولی", "charge": 1500 }),
    );
    assert_eq!(fixed["job"]["status"], json!("fixed"));
    assert_eq!(fixed["job"]["fixed_date"], json!(nano_core::util::today()));
    assert_eq!(fixed["job"]["charge"], json!(1500));
    assert_eq!(fixed["job"]["technician"], json!("ولی"));

    // Handing it back closes the record for good.
    let done = app.call("repairs.set_status", json!({ "id": id, "status": "delivered" }));
    assert_eq!(done["job"]["delivered_date"], json!(nano_core::util::today()));
    assert_eq!(
        app.call_as(&app.admin, "repairs.set_status", json!({ "id": id, "status": "in_progress" })).unwrap_err().code,
        "BUSINESS_RULE"
    );
}

/// A motorcycle booked against someone already on file, and the ways the shop
/// finds the job again.
#[test]
fn a_motorcycle_job_is_found_by_every_identifier() {
    let app = TestApp::new();
    let customer = app.customer("احمد");

    let out = app.call(
        "repairs.save",
        json!({ "row": {
            "kind": "motorcycle", "customer_id": customer,
            "mc_chassis_no": "ch-9001", "mc_brand": "نانو", "mc_model": "City X",
            "mc_color": "سیاه", "mc_motor_no": "mt-42"
        }, "problems": [{ "title": "ترمز کار نمی‌کند" }] }),
    );
    let job = &out["job"];
    // Picked off the file, so his name comes from the customer record.
    assert_eq!(job["customer_id"], json!(customer));
    assert_eq!(job["display_name"], json!("احمد"));
    assert!(job["customer_name"].is_null(), "the typed name is dropped once a record is chosen");

    for needle in ["REP-D01-00001", "ch-9001", "MT-42", "احمد", "نانو"] {
        let found = app.call("repairs.list", json!({ "kind": "motorcycle", "q": needle }));
        assert_eq!(found["rows"].as_array().unwrap().len(), 1, "search failed for {needle}");
    }
    // The two benches keep separate lists.
    assert_eq!(app.call("repairs.list", json!({ "kind": "battery" }))["rows"].as_array().unwrap().len(), 0);
    // And "open" is the question the bench actually asks.
    assert_eq!(app.call("repairs.list", json!({ "status": "open" }))["open"], json!(1));
}

#[test]
fn a_job_needs_a_customer_and_a_chassis_number() {
    let app = TestApp::new();
    let base = json!({ "kind": "battery", "customer_name": "نور", "mc_chassis_no": "ch-1" });

    for (patch, field) in [
        (json!({ "customer_name": "" }), "customer_name"),
        (json!({ "mc_chassis_no": "" }), "mc_chassis_no"),
        (json!({ "kind": "tractor" }), "kind"),
        (json!({ "bat_voltage": 5000.0 }), "bat_voltage"),
    ] {
        let mut row = base.clone();
        for (k, v) in patch.as_object().unwrap() {
            row[k] = v.clone();
        }
        let err = app.call_as(&app.admin, "repairs.save", json!({ "row": row })).unwrap_err();
        assert_eq!(err.field.as_deref(), Some(field), "expected {field} to be rejected");
    }
    assert_eq!(app.call("repairs.list", json!({}))["total"], json!(0));
}

/// The bench reports on the work; it does not rewrite the complaint it was
/// handed, and it does not decide the machine has gone back to the customer.
#[test]
fn the_repair_bench_can_report_but_not_rewrite() {
    let app = TestApp::new();
    let out = app.call(
        "repairs.save",
        json!({ "row": { "kind": "battery", "customer_name": "نور", "mc_chassis_no": "ch-2" },
                "problems": [{ "title": "شارژ نمی‌شود" }] }),
    );
    let id = out["job"]["id"].as_str().unwrap().to_string();
    let problem_id = out["problems"][0]["id"].as_str().unwrap().to_string();

    app.call(
        "users.save",
        json!({ "username": "wali", "full_name": "ولی", "role": "battery_tech", "password": "tech1234" }),
    );
    let tech = login(&app.api, "wali", "tech1234");

    // He sees the job and can tick the complaint off and close it.
    app.call_as(&tech, "repairs.list", json!({ "kind": "battery" })).unwrap();
    app.call_as(&tech, "repairs.set_problem_fixed", json!({ "id": problem_id })).unwrap();
    app.call_as(&tech, "repairs.set_status", json!({ "id": id, "status": "fixed", "work_done": "تبدیل شد" })).unwrap();

    // But not book a machine in, change what was written, or hand it back.
    for (method, params) in [
        ("repairs.save", json!({ "row": { "kind": "battery", "customer_name": "x", "mc_chassis_no": "ch-3" } })),
        ("repairs.add_problem", json!({ "job_id": id, "title": "x" })),
        ("repairs.delete_problem", json!({ "id": problem_id })),
        ("repairs.set_status", json!({ "id": id, "status": "delivered" })),
    ] {
        assert_eq!(app.call_as(&tech, method, params).unwrap_err().code, "FORBIDDEN", "{method} should be refused");
    }
}
