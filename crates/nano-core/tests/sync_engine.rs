mod common;

use common::*;
use nano_shared::sync::{GroupStatus, ServerRow};
use serde_json::json;

fn register(app: &TestApp) {
    app.call("device.register", json!({ "server_url": "https://nano.example.com", "bootstrap_token": "x" }));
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
    let err = app.call_as(&app.admin, "device.register", json!({ "server_url": "http://nano.example.com" })).unwrap_err();
    assert_eq!(err.code, "VALIDATION");
}

#[test]
fn push_applies_and_marks_synced() {
    let app = TestApp::new();
    register(&app);
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0));
    // The first computer on an empty database keeps the first code. It used
    // to be a fixed "D07" because the fake server answered with one whatever
    // was asked; it now allocates the way the real one does.
    assert_eq!(st["device"]["code"], json!("D01"));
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

/// The server refuses an ownership transfer another computer already made.
/// Choosing the server copy must hide the local transfer and put the machine
/// back in the hands the server says it is in — without losing what was typed.
#[test]
fn rejected_transfer_accept_server_restores_the_owner() {
    let app = TestApp::new();
    register(&app);
    let out = app.invoice("CH-SYNC", 60_000);
    let invoice_id = out["invoice"]["id"].as_str().unwrap().to_string();
    let first_owner = out["invoice"]["customer_id"].as_str().unwrap().to_string();
    let buyer_two = app.customer("خریدار دوم");
    app.call("sync.run", json!({}));

    // This is the row the server will insist on: the one it was just sent, in
    // which the machine never moved.
    let server_invoice = {
        let pushes = app.server.pushes.lock().unwrap();
        pushes
            .iter()
            .flat_map(|p| p.groups.iter().flat_map(|g| g.changes.iter()))
            .find(|c| c.id == invoice_id)
            .expect("the invoice reached the server")
            .row
            .clone()
    };
    app.server.server_copies.lock().unwrap().insert(invoice_id.clone(), server_invoice);

    app.call("invoices.transfer", json!({ "invoice_id": invoice_id, "to_customer_id": buyer_two, "note": "فروش دوم" }));
    *app.server.push_status.lock().unwrap() = Some((GroupStatus::Rejected, "already transferred".into()));
    app.call("sync.run", json!({}));
    *app.server.push_status.lock().unwrap() = None;

    let conflicts = app.call("sync.conflicts", json!({}));
    let conflict = conflicts
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["kind"] == json!("rejected")
                && c["local_rows"].as_array().unwrap().iter().any(|r| r["entity"] == json!("ownership_transfers"))
        })
        .unwrap()
        .clone();

    app.call("sync.resolve", json!({ "id": conflict["id"], "resolution": "server" }));
    let after = app.call("invoices.get", json!({ "id": invoice_id }));
    assert_eq!(after["invoice"]["current_owner_id"], json!(first_owner), "owner must come back");
    assert_eq!(after["transfers"].as_array().unwrap().len(), 0, "the refused transfer is hidden");

    // Nothing was destroyed: the discarded rows live on in the conflict record.
    let all = app.call("sync.conflicts", json!({ "include_resolved": true }));
    let resolved = all.as_array().unwrap().iter().find(|c| c["id"] == conflict["id"]).unwrap();
    assert_eq!(resolved["resolution"], json!("server"));
    assert!(resolved["local_rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["row"]["note"] == json!("فروش دوم")));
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
    // Offline: an invoice is written, then the motorcycle changes hands. The
    // invoice's first group is sent with its current row, which already names
    // the new owner, so both operations must reach the server as one group.
    *app.server.offline.lock().unwrap() = true;
    let out = app.invoice("CH-PAIR", 70_000);
    let invoice_id = out["invoice"]["id"].as_str().unwrap().to_string();
    let next_owner = app.customer("مالک جدید");
    app.call("invoices.transfer", json!({ "invoice_id": invoice_id, "to_customer_id": next_owner }));
    let unrelated = app.customer("مستقل");
    *app.server.offline.lock().unwrap() = false;
    app.server.pushes.lock().unwrap().clear();
    app.call("sync.run", json!({}));

    let pushes = app.server.pushes.lock().unwrap();
    let groups: Vec<_> = pushes.iter().flat_map(|p| p.groups.iter()).collect();
    let with = |id: &str| groups.iter().filter(|g| g.changes.iter().any(|c| c.id == id)).count();
    assert_eq!(with(&invoice_id), 1, "the invoice is sent once");
    let g = groups.iter().find(|g| g.changes.iter().any(|c| c.id == invoice_id)).unwrap();
    assert!(
        g.changes.iter().any(|c| c.entity == "ownership_transfers"),
        "the transfer travels with the invoice it changed"
    );
    assert!(!g.changes.iter().any(|c| c.id == unrelated), "unrelated work stays separate");
    drop(pushes);
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(0), "{st}");
}

/// Images make rows big. A push has to stay inside the server's request limit,
/// so a large backlog goes out over several requests instead of one huge body.
#[test]
fn large_attachments_are_pushed_in_several_requests() {
    let app = TestApp::new();
    register(&app);
    let out = app.invoice("CH-BIG", 10_000);
    let invoice_id = out["invoice"]["id"].as_str().unwrap().to_string();

    // Scans of a long paper factor, each one at the maximum accepted size.
    let big = "A".repeat(nano_shared::MAX_ATTACHMENT_BASE64 - 4);
    *app.server.offline.lock().unwrap() = true;
    for _ in 0..20 {
        app.call(
            "attachments.put",
            json!({ "owner_entity": "invoices", "owner_id": invoice_id, "kind": "invoice_paper",
                    "mime": "image/jpeg", "data": big }),
        );
    }
    *app.server.offline.lock().unwrap() = false;
    app.server.pushes.lock().unwrap().clear();
    app.call("sync.run", json!({}));

    let pushes = app.server.pushes.lock().unwrap();
    assert!(pushes.len() > 1, "a 14 MB backlog must be split, got {} request(s)", pushes.len());
    for req in pushes.iter() {
        let size: usize = req.groups.iter().flat_map(|g| g.changes.iter()).map(|c| c.row.to_string().len()).sum();
        assert!(size <= nano_core::sync::PUSH_BYTE_BUDGET * 2, "one request carried {size} bytes");
    }
    drop(pushes);
    // And everything still gets there.
    assert_eq!(app.call("sync.status", json!({}))["pending_groups"], json!(0));
    assert_eq!(
        app.call("attachments.list", json!({ "owner_entity": "invoices", "owner_id": invoice_id }))["rows"]
            .as_array()
            .unwrap()
            .len(),
        20
    );
}


/// A build with the shop's database compiled into it shows no address box, so
/// the connect form must not send one.
///
/// It did: the hidden box kept its "https://" placeholder and sent it, and the
/// address was refused for being too short. The shop saw an error about an
/// address on a screen that never asked for one, with nothing to correct.
///
/// What is compiled in differs between a developer's machine and a release
/// build, so the test asks which this is rather than assuming.
#[test]
fn connecting_without_an_address_uses_the_one_compiled_in() {
    let app = common::TestApp::new();
    let built_in = app.call("app.status", json!({}))["online_built_in"] == json!(true);
    let out =
        app.call_as(&app.admin, "device.register", json!({ "admin_username": "admin", "admin_password": "admin1234" }));
    if built_in {
        out.expect("an address is compiled in, so none needs typing");
    } else {
        // Nothing to fall back on, so an address really is required -- and the
        // form that asks for one is shown in such a build.
        assert_eq!(out.unwrap_err().field.as_deref(), Some("server_url"));
    }

    // An address that is typed is still checked, whichever kind of build this
    // is: a shop running its own server must be told when it is wrong rather
    // than have it quietly dropped.
    let app = common::TestApp::new();
    let bad =
        app.call_as(&app.admin, "device.register", json!({ "server_url": "http://nano.example.com" })).unwrap_err();
    assert!(bad.message.contains("https"), "{}", bad.message);
}

/// A factor and its service visit, both refused, must go back as ONE group.
///
/// This is what kept a shop's pile from ever emptying: answered one at a time,
/// each row went up in a group of its own, and the central database checks a
/// group's references as that group lands. The visit was sent before its own
/// factor, refused for pointing at a factor that was not there yet, and
/// returned to the pile -- every single round.
#[test]
fn a_whole_pile_goes_back_as_one_group_parents_first() {
    let app = TestApp::new();
    register(&app);
    let inv = app.invoice("CH-PILE-1", 120_000);
    let invoice_id = inv["invoice"]["id"].as_str().expect("the new factor's id").to_string();
    app.call(
        "invoices.add_visit",
        json!({ "invoice_id": invoice_id, "work_done": "آچارکشی اول", "is_free": true }),
    );

    // The server refuses everything, as it did while the old permission recheck
    // was in place: the factor, its customer and its visit all land in the pile.
    *app.server.push_status.lock().unwrap() = Some((GroupStatus::Rejected, "refused".into()));
    app.call("sync.run", json!({}));
    *app.server.push_status.lock().unwrap() = None;
    let open = app.call("sync.conflicts", json!({}));
    let waiting = open.as_array().unwrap().len();
    assert!(waiting >= 2, "expected a pile, got {waiting}");

    app.call("sync.resolve_all", json!({ "resolution": "mine" }));

    // One group, whatever was in the pile.
    let st = app.call("sync.status", json!({}));
    assert_eq!(st["pending_groups"], json!(1), "the pile must travel as one group");

    // And inside it, the factor before the visit that points at it.
    let rank = |ent: &str| {
        nano_shared::entities::ENTITIES.iter().position(|d| d.name == ent).unwrap()
    };
    let order: Vec<String> = app.outbox_entities();
    let mut ranks = order.iter().map(|e| rank(e)).collect::<Vec<_>>();
    let sorted = {
        let mut s = ranks.clone();
        s.sort_unstable();
        s
    };
    assert_eq!(ranks, sorted, "rows must be queued parents first: {order:?}");
    ranks.dedup();
    assert!(order.iter().any(|e| e == "invoices"), "the factor itself must be queued: {order:?}");

    // It now goes up and the pile is empty for good.
    app.call("sync.run", json!({}));
    assert_eq!(app.call("sync.conflicts", json!({})).as_array().unwrap().len(), 0);
    assert_eq!(app.call("sync.status", json!({}))["pending_groups"], json!(0));
    let got = app.call("invoices.get", json!({ "id": invoice_id }));
    assert_eq!(got["invoice"]["sync_state"], json!("synced"));
}
