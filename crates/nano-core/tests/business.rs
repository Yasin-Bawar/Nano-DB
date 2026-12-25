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
    let err = app
        .api
        .call(
            None,
            "setup.create_store",
            json!({
                "store_name": "x", "device_name": "x", "admin_username": "x2", "admin_full_name": "x", "admin_password": "abc12345"
            }),
        )
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    let me = app.call("auth.me", json!({}));
    assert_eq!(me["role"], json!("admin"));
}

#[test]
fn unauthenticated_and_bad_login() {
    let app = TestApp::new();
    assert_eq!(app.api.call(None, "customers.list", json!({})).unwrap_err().code, "UNAUTHENTICATED");
    assert_eq!(app.call_as("bogus", "customers.list", json!({})).unwrap_err().code, "UNAUTHENTICATED");
    for _ in 0..5 {
        assert_eq!(
            app.api.call(None, "auth.login", json!({ "username": "admin", "password": "wrong" })).unwrap_err().code,
            "INVALID_CREDENTIALS"
        );
    }
    // Locked out after five failures, even with the right password.
    assert_eq!(
        app.api.call(None, "auth.login", json!({ "username": "admin", "password": "admin1234" })).unwrap_err().code,
        "LOCKED"
    );
    let audit = app.call("audit.list", json!({ "q": "login" }));
    assert!(audit.as_array().unwrap().iter().any(|r| r["action"] == json!("auth.login_failed")));
}

/// The whole counter workflow: type a new customer and his motorcycle onto one
/// invoice, photograph him, and get back the windows the shop will be asked
/// about later.
#[test]
fn full_invoice_flow() {
    let app = TestApp::new();

    let out = app.call(
        "invoices.create",
        json!({
            // The buyer does not exist yet: his details are typed on the invoice.
            "customer": {
                "full_name": "احمد كريمي", "father_name": "محمود", "grandfather_name": "رحيم",
                "phone": "۰۷۰۰ ۱۲۳ ۴۵۶", "national_id": "1401-1234-56789",
                "province": "کابل"
            },
            "row": {
                "amount": 95_000, "amount_usd": 300.0, "exchange_rate": 70.0,
                "mc_brand": "نانو", "mc_model": "City X", "mc_color": "سیاه",
                "mc_chassis_no": "ch-7781", "mc_motor_no": "mt-99",
                "mc_motor_power_w": 2000,
                "bat_brand": "Volta", "bat_serial": "bt-5500", "bat_chemistry": "lifepo4",
                "bat_voltage": 60.0, "bat_capacity_ah": 32.0, "bat_count": 1, "bat_warranty_months": 6,
                "notes": "تحویل همان روز"
            }
        }),
    );
    let inv = &out["invoice"];
    let id = inv["id"].as_str().unwrap().to_string();

    // Numbering carries this computer's code so offline devices never collide.
    assert_eq!(inv["invoice_no"], json!("INV-D01-00001"));
    assert_eq!(inv["amount"], json!(95_000));
    assert_eq!(inv["status"], json!("completed"));

    // The sale date is stamped by the server, not sent by the client.
    let today = nano_core::util::today();
    assert_eq!(inv["sale_date"], json!(today));

    // The guarantee belongs to the battery; the motorcycle carries none.
    assert!(inv.get("mc_warranty_end").is_none(), "the motorcycle has no warranty of its own");
    assert_eq!(inv["bat_warranty_end"], json!(nano_core::util::add_months(&today, 6).unwrap()));
    assert_eq!(inv["free_service_end"], json!(nano_core::util::add_months(&today, 12).unwrap()));
    // Defaults come from the store settings.
    assert_eq!(inv["free_service_visits"], json!(3));
    assert_eq!(inv["free_remaining"], json!(3));
    assert_eq!(inv["free_service_state"], json!("available"));
    assert_eq!(inv["bat_warranty_state"], json!("active"));

    // Money in both currencies, with the day's rate recorded alongside.
    assert_eq!(inv["amount_usd"], json!(300.0));
    assert_eq!(inv["exchange_rate"], json!(70.0));

    // Identifiers are upper-cased, Persian text and digits normalised.
    assert_eq!(inv["mc_chassis_no"], json!("CH-7781"));
    assert_eq!(inv["bat_serial"], json!("BT-5500"));
    assert_eq!(out["buyer"]["full_name"], json!("احمد کریمی"));
    assert_eq!(out["buyer"]["phone"], json!("0700 123 456"));
    assert!(out["buyer"]["code"].as_str().unwrap().starts_with("C-D01-"));

    // The buyer owns it until someone transfers it.
    assert_eq!(inv["current_owner_id"], inv["customer_id"]);
    assert_eq!(inv["is_transferred"], json!(false));
    assert_eq!(out["transfers"].as_array().unwrap().len(), 0);

    // Photograph the customer, his tazkira, and the signed paper factor.
    let customer_id = inv["customer_id"].as_str().unwrap().to_string();
    let photo = app.image("customers", &customer_id, "customer_photo");
    app.image("customers", &customer_id, "customer_id_card");
    app.image("invoices", &id, "invoice_paper");
    // Listings carry the metadata only, never the image itself.
    assert_eq!(photo["bytes"], json!(10));
    assert!(photo.get("data").is_none(), "a listing must not carry image bytes");

    let reloaded = app.call("invoices.get", json!({ "id": id }));
    let kinds: Vec<&str> =
        reloaded["buyer"]["attachments"].as_array().unwrap().iter().map(|a| a["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["customer_id_card", "customer_photo"]);
    assert_eq!(reloaded["attachments"].as_array().unwrap().len(), 1);
    assert!(reloaded["attachments"][0].get("data").is_none());

    // The bytes come back only when a picture is actually opened.
    let full = app.call("attachments.get", json!({ "id": photo["id"] }));
    assert_eq!(full["data"], json!("/9j/4AAQSkZJRg=="));
    assert_eq!(full["mime"], json!("image/jpeg"));

    // A second photo of the same kind replaces the first; the paper factor may
    // repeat, because a factor can run to several pages.
    app.image("customers", &customer_id, "customer_photo");
    app.image("invoices", &id, "invoice_paper");
    let after = app.call("invoices.get", json!({ "id": id }));
    assert_eq!(after["buyer"]["attachments"].as_array().unwrap().len(), 2);
    assert_eq!(after["attachments"].as_array().unwrap().len(), 2);

    // Every way the counter looks a machine up.
    for needle in ["ch-7781", "MT-99", "bt-5500", "INV-D01-00001", "0700 123 456", "1401-1234-56789"] {
        let found = app.call("invoices.lookup", json!({ "q": needle }));
        assert_eq!(found["rows"][0]["id"], json!(id), "lookup failed for {needle}");
    }
    assert_eq!(app.call("invoices.lookup", json!({ "q": "NOPE-0" }))["rows"].as_array().unwrap().len(), 0);
    assert_eq!(app.call_as(&app.admin, "invoices.lookup", json!({ "q": "ab" })).unwrap_err().code, "VALIDATION");

    // The same machine cannot be sold twice while the invoice stands.
    let err = app
        .call_as(
            &app.admin,
            "invoices.create",
            json!({ "customer_id": customer_id, "row": {
                "amount": 1, "mc_brand": "x", "mc_model": "y", "mc_chassis_no": "CH-7781" }}),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("mc_chassis_no"));

    // Editing the warranty length moves its expiry with it.
    let edited = app.call("invoices.update", json!({ "row": { "id": id, "bat_warranty_months": 24, "amount": 97_000 } }));
    assert_eq!(edited["invoice"]["bat_warranty_end"], json!(nano_core::util::add_months(&today, 24).unwrap()));
    assert_eq!(edited["invoice"]["amount"], json!(97_000));
    assert_eq!(edited["invoice"]["sale_date"], json!(today), "editing must not move the sale date");

    let listed = app.call("invoices.list", json!({}));
    assert_eq!(listed["total"], json!(1));
    assert_eq!(listed["amount_sum"], json!(97_000));
    assert_eq!(listed["rows"][0]["owner_name"], json!("احمد کریمی"));

    // Voiding needs a reason and releases the chassis number.
    assert_eq!(app.call_as(&app.admin, "invoices.void", json!({ "id": id, "reason": " " })).unwrap_err().code, "VALIDATION");
    let voided = app.call("invoices.void", json!({ "id": id, "reason": "مشتری پشیمان شد" }));
    assert_eq!(voided["invoice"]["status"], json!("voided"));
    assert_eq!(app.call_as(&app.admin, "invoices.void", json!({ "id": id, "reason": "دوباره" })).unwrap_err().code, "BUSINESS_RULE");
    assert_eq!(app.call_as(&app.admin, "invoices.update", json!({ "row": { "id": id, "amount": 1 } })).unwrap_err().code, "BUSINESS_RULE");
    app.call(
        "invoices.create",
        json!({ "customer_id": customer_id, "row": {
            "amount": 95_000, "mc_brand": "نانو", "mc_model": "City X", "mc_chassis_no": "CH-7781" }}),
    );

    // Reports read the same rows.
    app.call("reports.dashboard", json!({}));
    app.call("reports.invoices", json!({}));
    app.call("reports.windows", json!({}));
}

/// Three free tune-ups inside the year, then nothing — unless the customer pays.
#[test]
fn free_service_visits_are_counted_and_expire() {
    let app = TestApp::new();
    let out = app.invoice("CH-1", 80_000);
    let id = out["invoice"]["id"].as_str().unwrap().to_string();
    assert_eq!(out["invoice"]["free_service_visits"], json!(3));

    for n in 1..=3 {
        let after = app.call("invoices.add_visit", json!({ "invoice_id": id, "work_done": format!("آچارکشی {n}") }));
        assert_eq!(after["invoice"]["free_used"], json!(n));
        assert_eq!(after["invoice"]["free_remaining"], json!(3 - n));
    }
    assert_eq!(app.call("invoices.get", json!({ "id": id }))["invoice"]["free_service_state"], json!("used_up"));

    // The fourth free visit is refused, but a paid one is always allowed.
    let err = app.call_as(&app.admin, "invoices.add_visit", json!({ "invoice_id": id })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    let paid = app.call(
        "invoices.add_visit",
        json!({ "invoice_id": id, "is_free": false, "charge": 500, "work_done": "تبدیل بند" }),
    );
    assert_eq!(paid["invoice"]["free_used"], json!(3), "a paid visit does not consume a free one");
    assert_eq!(paid["visits"].as_array().unwrap().len(), 4);

    // A free visit may not be charged, and that cannot be edited in afterwards.
    let free_visit = paid["visits"].as_array().unwrap().iter().find(|v| v["is_free"] == json!(true)).unwrap().clone();
    let edited = app.call(
        "invoices.update_visit",
        json!({ "row": { "id": free_visit["id"], "charge": 900, "work_done": "اصلاح شد" } }),
    );
    let same = edited["visits"].as_array().unwrap().iter().find(|v| v["id"] == free_visit["id"]).unwrap();
    assert_eq!(same["charge"], json!(0));
    assert_eq!(same["work_done"], json!("اصلاح شد"));

    // Once the window closes, only paid visits remain possible.
    let old = app.invoice("CH-2", 80_000);
    let old_id = old["invoice"]["id"].as_str().unwrap().to_string();
    app.call("invoices.update", json!({ "row": { "id": old_id, "free_service_months": 0 } }));
    let err = app.call_as(&app.admin, "invoices.add_visit", json!({ "invoice_id": old_id })).unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
    app.call("invoices.add_visit", json!({ "invoice_id": old_id, "is_free": false, "charge": 300 }));

    // A mistaken visit can be removed and frees its slot again.
    app.call("invoices.delete_visit", json!({ "id": free_visit["id"] }));
    let back = app.call("invoices.get", json!({ "id": id }));
    assert_eq!(back["invoice"]["free_used"], json!(2));
    assert_eq!(back["invoice"]["free_service_state"], json!("available"));
}

/// The motorcycle is resold twice. The invoice has to show the whole chain, and
/// the windows must keep the dates the first sale set.
#[test]
fn ownership_chain_is_kept_and_windows_do_not_move() {
    let app = TestApp::new();
    let out = app.invoice("CH-9", 120_000);
    let inv = &out["invoice"];
    let id = inv["id"].as_str().unwrap().to_string();
    let first = inv["customer_id"].as_str().unwrap().to_string();
    let warranty_end = inv["bat_warranty_end"].clone();
    let free_end = inv["free_service_end"].clone();

    let second = app.customer("محمود");
    app.call("invoices.transfer", json!({ "invoice_id": id, "to_customer_id": second, "note": "فروش به محمود" }));

    // The third owner is typed in during the transfer itself.
    let after = app.call(
        "invoices.transfer",
        json!({ "invoice_id": id, "customer": { "full_name": "کریم", "phone": "0744555666" } }),
    );
    let third = after["invoice"]["current_owner_id"].as_str().unwrap().to_string();

    let chain: Vec<&str> =
        after["transfers"].as_array().unwrap().iter().map(|t| t["to_name"].as_str().unwrap()).collect();
    assert_eq!(chain, vec!["محمود", "کریم"]);
    assert_eq!(after["transfers"][0]["from_customer_id"], json!(first));
    assert_eq!(after["transfers"][1]["from_customer_id"], json!(second));
    assert_eq!(after["invoice"]["transfer_count"], json!(2));
    assert_eq!(after["invoice"]["is_transferred"], json!(true));
    assert_eq!(after["owner"]["full_name"], json!("کریم"));

    // The original buyer is still on the invoice: it is a record of a sale.
    assert_eq!(after["invoice"]["customer_id"], json!(first));
    assert_eq!(after["buyer"]["full_name"], json!("خریدار CH-9"));

    // Everything the machine carries continues unchanged.
    assert_eq!(after["invoice"]["bat_warranty_end"], warranty_end);
    assert_eq!(after["invoice"]["free_service_end"], free_end);
    assert_eq!(after["invoice"]["free_remaining"], json!(3));

    // The new owner gets the remaining free visits, credited to him.
    let visited = app.call("invoices.add_visit", json!({ "invoice_id": id, "work_done": "آچارکشی" }));
    assert_eq!(visited["visits"][0]["customer_id"], json!(third));
    assert_eq!(visited["visits"][0]["customer_name"], json!("کریم"));

    // Both sides of the chain can find the invoice again.
    for who in [&first, &second, &third] {
        let found = app.call("invoices.list", json!({ "customer_id": who }));
        assert_eq!(found["rows"].as_array().unwrap().len(), 1, "owner {who} lost the invoice");
    }
    let only_transferred = app.call("invoices.list", json!({ "transferred": "yes" }));
    assert_eq!(only_transferred["rows"].as_array().unwrap().len(), 1);
    assert_eq!(app.call("invoices.list", json!({ "transferred": "no" }))["rows"].as_array().unwrap().len(), 0);

    // Handing it to the person who already has it is a mistake, not a transfer.
    let err = app
        .call_as(&app.admin, "invoices.transfer", json!({ "invoice_id": id, "to_customer_id": third }))
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("to_customer_id"));
    // A buyer with history cannot be deleted either.
    assert_eq!(app.call_as(&app.admin, "customers.delete", json!({ "id": first })).unwrap_err().code, "BUSINESS_RULE");

    let detail = app.call("customers.get", json!({ "id": third }));
    assert_eq!(detail["invoices_as_buyer"].as_array().unwrap().len(), 0);
    assert_eq!(detail["invoices_as_owner"].as_array().unwrap().len(), 1);
    assert_eq!(detail["invoices_previously_owned"].as_array().unwrap().len(), 0);
    assert_eq!(detail["visits"].as_array().unwrap().len(), 1);

    // The owner in the middle of the chain no longer has the machine, but his
    // record still has to show that he once did.
    let middle = app.call("customers.get", json!({ "id": second }));
    assert_eq!(middle["invoices_as_owner"].as_array().unwrap().len(), 0);
    assert_eq!(middle["invoices_previously_owned"].as_array().unwrap().len(), 1);
}

#[test]
fn invalid_invoices_are_rejected_and_nothing_is_written() {
    let app = TestApp::new();
    let customer = app.customer("احمد");
    let base = json!({ "amount": 1000, "mc_brand": "نانو", "mc_model": "City", "mc_chassis_no": "CH-5" });

    for (patch, field) in [
        (json!({ "mc_brand": "" }), "mc_brand"),
        (json!({ "mc_chassis_no": "" }), "mc_chassis_no"),
        (json!({ "exchange_rate": 200_000.0 }), "exchange_rate"),
        (json!({ "amount_usd": -2.0 }), "amount_usd"),
        (json!({ "bat_chemistry": "potato" }), "bat_chemistry"),
        (json!({ "bat_count": 0 }), "bat_count"),
        (json!({ "amount": -5 }), "amount"),
        (json!({ "free_service_visits": 500 }), "free_service_visits"),
    ] {
        let mut row = base.clone();
        for (k, v) in patch.as_object().unwrap() {
            row[k] = v.clone();
        }
        let err = app
            .call_as(&app.admin, "invoices.create", json!({ "customer_id": customer, "row": row }))
            .unwrap_err();
        assert_eq!(err.field.as_deref(), Some(field), "expected {field} to be rejected");
    }

    // An unknown column is refused rather than silently dropped.
    let err = app
        .call_as(&app.admin, "invoices.create", json!({ "customer_id": customer, "row": { "hack": 1 } }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    // And a buyer is not optional.
    assert_eq!(
        app.call_as(&app.admin, "invoices.create", json!({ "row": base })).unwrap_err().field.as_deref(),
        Some("customer_id")
    );

    // Not one of those attempts may have left a row behind.
    assert_eq!(app.call("invoices.list", json!({}))["total"], json!(0));
    let queued = app.call("sync.queue", json!({}));
    assert!(
        !queued.as_array().unwrap().iter().any(|r| r["entity"] == json!("invoices")),
        "a rejected invoice must leave nothing queued for the server"
    );
}

#[test]
fn oversized_attachment_is_rejected() {
    let app = TestApp::new();
    let customer = app.customer("احمد");
    let huge = "A".repeat(nano_shared::MAX_ATTACHMENT_BASE64 + 4);
    let err = app
        .call_as(
            &app.admin,
            "attachments.put",
            json!({ "owner_entity": "customers", "owner_id": customer, "kind": "customer_photo",
                    "mime": "image/jpeg", "data": huge }),
        )
        .unwrap_err();
    assert_eq!(err.field.as_deref(), Some("data"));

    // A PDF is not a photo, and an image needs something to hang on.
    for (patch, field) in [
        (json!({ "mime": "application/pdf" }), "mime"),
        (json!({ "kind": "passport" }), "kind"),
        (json!({ "owner_id": "00000000-0000-0000-0000-000000000000" }), "owner_id"),
    ] {
        let mut params = json!({ "owner_entity": "customers", "owner_id": customer,
            "kind": "customer_photo", "mime": "image/jpeg", "data": "AAAA" });
        for (k, v) in patch.as_object().unwrap() {
            params[k] = v.clone();
        }
        let err = app.call_as(&app.admin, "attachments.put", params).unwrap_err();
        assert_eq!(err.field.as_deref(), Some(field));
    }

    // A real one can be removed again.
    let saved = app.image("customers", &customer, "customer_photo");
    app.call("attachments.delete", json!({ "id": saved["id"] }));
    assert_eq!(
        app.call("attachments.list", json!({ "owner_entity": "customers", "owner_id": customer }))["rows"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn role_permissions() {
    let app = TestApp::new();
    app.call(
        "users.save",
        json!({ "username": "sara", "full_name": "سارا", "role": "sales", "password": "sales1234" }),
    );
    let sales = login(&app.api, "sara", "sales1234");
    let out = app.invoice("CH-3", 50_000);
    let id = out["invoice"]["id"].as_str().unwrap().to_string();

    // A seller writes invoices and logs visits, but may not void or configure.
    app.call_as(&sales, "invoices.create", json!({ "customer": { "full_name": "نور", "phone": "0700999888" },
        "row": { "amount": 10, "mc_brand": "نانو", "mc_model": "C", "mc_chassis_no": "CH-4" }}))
        .unwrap();
    app.call_as(&sales, "invoices.add_visit", json!({ "invoice_id": id })).unwrap();
    assert_eq!(app.call_as(&sales, "invoices.void", json!({ "id": id, "reason": "x" })).unwrap_err().code, "FORBIDDEN");
    assert_eq!(app.call_as(&sales, "users.list", json!({})).unwrap_err().code, "FORBIDDEN");
    assert_eq!(app.call_as(&sales, "reports.invoices", json!({})).unwrap_err().code, "FORBIDDEN");

    // A technician records workshop visits but writes no invoices.
    app.call(
        "users.save",
        json!({ "username": "wali", "full_name": "ولی", "role": "technician", "password": "tech1234" }),
    );
    let tech = login(&app.api, "wali", "tech1234");
    app.call_as(&tech, "invoices.add_visit", json!({ "invoice_id": id, "is_free": false, "charge": 100 })).unwrap();
    assert_eq!(
        app.call_as(&tech, "invoices.create", json!({ "customer_id": out["invoice"]["customer_id"],
            "row": { "amount": 1, "mc_brand": "a", "mc_model": "b", "mc_chassis_no": "CH-X" }}))
            .unwrap_err()
            .code,
        "FORBIDDEN"
    );
    assert_eq!(
        app.call_as(&tech, "attachments.put", json!({ "owner_entity": "invoices", "owner_id": id,
            "kind": "invoice_paper", "mime": "image/jpeg", "data": "AAAA" }))
            .unwrap_err()
            .code,
        "FORBIDDEN"
    );

    // Narrowing a user's permissions takes effect at once, by ending his session.
    let users = app.call("users.list", json!({}));
    let sara = users.as_array().unwrap().iter().find(|u| u["username"] == json!("sara")).unwrap().clone();
    app.call(
        "users.save",
        json!({ "id": sara["id"], "username": "sara", "full_name": "سارا", "role": "sales",
                "permissions": ["customers.view"] }),
    );
    assert!(app.call_as(&sales, "invoices.list", json!({})).is_err());
    let sales = login(&app.api, "sara", "sales1234");
    assert_eq!(app.call_as(&sales, "invoices.list", json!({})).unwrap_err().code, "FORBIDDEN");
    app.call_as(&sales, "customers.list", json!({})).unwrap();
}

#[test]
fn last_admin_protected() {
    let app = TestApp::new();
    let users = app.call("users.list", json!({}));
    let id = users[0]["id"].clone();
    let err = app
        .call_as(&app.admin, "users.save", json!({ "id": id, "username": "admin", "full_name": "x", "role": "sales" }))
        .unwrap_err();
    assert_eq!(err.code, "BUSINESS_RULE");
}

#[test]
fn change_password_and_policy() {
    let app = TestApp::new();
    let err = app
        .call_as(&app.admin, "auth.change_password", json!({ "old_password": "admin1234", "new_password": "short" }))
        .unwrap_err();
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

    // The free-service defaults are settings, and a new invoice picks them up.
    app.call("settings.save", json!({ "values": { "free_service_months": "6", "free_service_visits": "2" } }));
    let inv = app.invoice("CH-77", 1000)["invoice"].clone();
    assert_eq!(inv["free_service_visits"], json!(2));
    assert_eq!(inv["free_service_end"], json!(nano_core::util::add_months(&nano_core::util::today(), 6).unwrap()));
    let err = app.call_as(&app.admin, "settings.save", json!({ "values": { "free_service_visits": "99" } })).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("free_service_visits"));
}

/// Every filter the invoice list offers, against one known data set.
#[test]
fn invoice_list_filters() {
    let app = TestApp::new();
    let a = app.invoice("CH-A", 10_000)["invoice"].clone();
    let b = app.invoice("CH-B", 20_000)["invoice"].clone();
    app.call("invoices.update", json!({ "row": { "id": b["id"], "mc_brand": "سوپر",
        "bat_warranty_months": 0, "free_service_months": 0 } }));

    let only = |params: serde_json::Value| -> Vec<String> {
        app.call("invoices.list", params)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["mc_chassis_no"].as_str().unwrap().to_string())
            .collect()
    };

    assert_eq!(only(json!({ "q": "CH-A" })), vec!["CH-A"]);
    assert_eq!(only(json!({ "q": "خریدار CH-A" })), vec!["CH-A"]);
    assert_eq!(only(json!({ "chassis_no": "ch-b" })), vec!["CH-B"]);
    assert_eq!(only(json!({ "bat_serial": "BT-CH-A" })), vec!["CH-A"]);
    assert_eq!(only(json!({ "mc_brand": "سوپر" })), vec!["CH-B"]);
    assert_eq!(only(json!({ "warranty_state": "active" })), vec!["CH-A"]);
    // CH-B was sold without a battery guarantee, which is not the same as one
    // that has run out, so neither bucket claims it.
    assert_eq!(only(json!({ "warranty_state": "expired" })), Vec::<String>::new());
    assert_eq!(only(json!({ "free_service_state": "available" })), vec!["CH-A"]);
    assert_eq!(only(json!({ "free_service_state": "none" })), vec!["CH-B"]);
    assert_eq!(only(json!({ "from": "2000-01-01", "to": "2000-12-31" })), Vec::<String>::new());

    app.call("invoices.void", json!({ "id": a["id"], "reason": "اشتباه" }));
    assert_eq!(only(json!({ "status": "voided" })), vec!["CH-A"]);
    assert_eq!(only(json!({ "status": "completed" })), vec!["CH-B"]);
    // Voided invoices are excluded from the money total but still listed.
    let all = app.call("invoices.list", json!({}));
    assert_eq!(all["total"], json!(2));
    assert_eq!(all["amount_sum"], json!(20_000));
}

// ------------------------------------------------------ the card on the bike

/// A card is scanned at the counter and the machine's factor comes up.
///
/// The reader is a keyboard: it types the uid and presses Enter. Which spelling
/// it types is the firmware's business -- `04 A2 2B 9C`, `04:a2:2b:9c`,
/// `04a22b9c` -- and a clerk reading one off the back of a card adds their own
/// spacing. Every one of them is the same card and must find the same factor.
#[test]
fn a_scanned_card_finds_its_factor() {
    let app = common::TestApp::new();
    let invoice = app.invoice("CARD-1", 90_000);
    let id = invoice["invoice"]["id"].as_str().unwrap().to_string();

    app.call("invoices.update", json!({ "row": { "id": id, "nfc_uid": "04:a2:2b:9c" } }));

    // Stored in one spelling, whatever was typed.
    let got = app.call("invoices.get", json!({ "id": id }));
    assert_eq!(got["invoice"]["nfc_uid"], json!("04A22B9C"));

    for typed in ["04A22B9C", "04a22b9c", "04 A2 2B 9C", "04-a2-2b-9c"] {
        let rows = app.call("invoices.lookup", json!({ "q": typed }));
        let rows = rows["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "`{typed}` should find exactly one factor");
        assert_eq!(rows[0]["id"], json!(id), "`{typed}` found the wrong factor");
    }
}

/// One card hangs on one motorcycle. Giving it to a second machine is refused
/// while the card is still in the shop's hand, naming the factor that has it --
/// not hours later when a sync rejects the row.
#[test]
fn a_card_cannot_hang_on_two_motorcycles() {
    let app = common::TestApp::new();
    let first = app.invoice("CARD-2", 80_000);
    let first_no = first["invoice"]["invoice_no"].as_str().unwrap().to_string();
    app.call("invoices.update", json!({ "row": { "id": first["invoice"]["id"], "nfc_uid": "AABBCCDD" } }));

    let second = app.invoice("CARD-3", 85_000);
    let err = app
        .call_as(&app.admin, "invoices.update", json!({ "row": { "id": second["invoice"]["id"], "nfc_uid": "aa:bb:cc:dd" } }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    assert!(err.message.contains(&first_no), "the message should name the factor holding the card: {}", err.message);

    // A card taken off a lost machine frees it for the next one.
    app.call("invoices.update", json!({ "row": { "id": first["invoice"]["id"], "nfc_uid": "" } }));
    assert_eq!(app.call("invoices.get", json!({ "id": first["invoice"]["id"] }))["invoice"]["nfc_uid"], json!(null));
    app.call("invoices.update", json!({ "row": { "id": second["invoice"]["id"], "nfc_uid": "AABBCCDD" } }));
}

/// A factor with no card must not be found by an empty search, and a card with
/// nothing but punctuation in it is nothing at all.
#[test]
fn a_factor_with_no_card_is_not_found_by_one() {
    let app = common::TestApp::new();
    app.invoice("CARD-4", 70_000);
    let rows = app.call("invoices.lookup", json!({ "q": "---" }));
    assert_eq!(rows["rows"].as_array().unwrap().len(), 0);
}


/// A motorcycle is sold with two cards -- one stays on the machine, one goes
/// in the owner's pocket -- and either of them brings up the same factor.
#[test]
fn either_of_a_motorcycles_two_cards_finds_it() {
    let app = common::TestApp::new();
    let invoice = app.invoice("CARD-5", 100_000);
    let id = invoice["invoice"]["id"].as_str().unwrap().to_string();

    app.call("invoices.update", json!({ "row": { "id": id, "nfc_uid": "0A0A0A0A", "nfc_uid2": "0b:0b:0b:0b" } }));

    for typed in ["0A0A0A0A", "0B0B0B0B", "0b 0b 0b 0b"] {
        let rows = app.call("invoices.lookup", json!({ "q": typed }));
        let rows = rows["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "`{typed}` should find exactly one factor");
        assert_eq!(rows[0]["id"], json!(id), "both cards belong to the same motorcycle");
    }
}

/// Scanning one card twice is a slip at the counter, and leaves a motorcycle
/// with one card while the screen shows two.
#[test]
fn the_same_card_cannot_fill_both_boxes() {
    let app = common::TestApp::new();
    let invoice = app.invoice("CARD-6", 100_000);
    let err = app
        .call_as(
            &app.admin,
            "invoices.update",
            json!({ "row": { "id": invoice["invoice"]["id"], "nfc_uid": "0C0C0C0C", "nfc_uid2": "0c0c0c0c" } }),
        )
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
}

/// A card on one motorcycle's second slot is still taken, and cannot be given
/// to another machine's first.
#[test]
fn a_second_card_is_as_taken_as_a_first() {
    let app = common::TestApp::new();
    let first = app.invoice("CARD-7", 100_000);
    let first_no = first["invoice"]["invoice_no"].as_str().unwrap().to_string();
    app.call("invoices.update", json!({ "row": { "id": first["invoice"]["id"], "nfc_uid2": "0D0D0D0D" } }));

    let second = app.invoice("CARD-8", 100_000);
    let err = app
        .call_as(&app.admin, "invoices.update", json!({ "row": { "id": second["invoice"]["id"], "nfc_uid": "0D0D0D0D" } }))
        .unwrap_err();
    assert_eq!(err.code, "VALIDATION");
    assert!(err.message.contains(&first_no), "{}", err.message);
}

/// The counter and the customer list both find a machine by its card.
///
/// Two separate searches had to learn it: the factor list's filter bar, and
/// the customer search, which reaches a person through the machine he owns.
#[test]
fn a_card_is_found_by_the_ordinary_searches_too() {
    let app = common::TestApp::new();
    let invoice = app.invoice("CARD-9", 100_000);
    let id = invoice["invoice"]["id"].as_str().unwrap().to_string();
    app.call("invoices.update", json!({ "row": { "id": id, "nfc_uid": "0E0E0E0E", "nfc_uid2": "0F0F0F0F" } }));

    // The filter bar, with either card and however it was typed.
    for typed in ["0E0E0E0E", "0f:0f:0f:0f", "0F0F"] {
        let out = app.call("invoices.list", json!({ "q": typed }));
        let rows = out["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "the factor list should find `{typed}`");
        assert_eq!(rows[0]["id"], json!(id));
    }

    // The customer search reaches the owner through his machine.
    let owner = invoice["invoice"]["current_owner_id"].as_str().unwrap().to_string();
    let out = app.call("customers.list", json!({ "q": "0e:0e:0e:0e" }));
    let rows = out["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "the customer list should find the owner by his card");
    assert_eq!(rows[0]["id"], json!(owner));

    // And a card nobody holds finds nobody, rather than everybody.
    assert_eq!(app.call("invoices.list", json!({ "q": "AAAAAAAA" }))["rows"].as_array().unwrap().len(), 0);
    assert_eq!(app.call("customers.list", json!({ "q": "AAAAAAAA" }))["rows"].as_array().unwrap().len(), 0);

    // An ordinary search is untouched by any of it.
    assert_eq!(app.call("invoices.list", json!({ "q": "CARD-9" }))["rows"].as_array().unwrap().len(), 1);
}
