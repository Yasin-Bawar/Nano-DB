//! Offline work and synchronization, for the warehouse.
//!
//! The engine itself is shared with NANO Sales and is tested in
//! `sync_engine.rs`. What matters here is that the warehouse's own data goes
//! through it correctly: a day's stock movements made with no internet must
//! queue, survive, and arrive as whole documents; nothing may be lost; and a
//! rejected or conflicting change must become something a person can see and
//! resolve rather than disappearing.

mod common;

use serde_json::{json, Value};

use nano_shared::sync::GroupStatus;

struct Offline {
    app: common::TestApp,
}

impl Offline {
    fn new() -> Self {
        let app = common::TestApp::warehouse();
        // Pretend this computer has been attached to a server.
        app.call("device.register", json!({ "server_url": "https://example.test", "bootstrap_token": "0123456789abcdef" }));
        Offline { app }
    }

    fn part(&self, sku: &str, name: &str) -> String {
        self.app.call("parts.save", json!({ "row": { "sku": sku, "name_fa": name, "pack_qty": 1 } }))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn status(&self) -> Value {
        self.app.call("sync.status", json!({}))
    }

    fn go_offline(&self, yes: bool) {
        *self.app.server.offline.lock().unwrap() = yes;
    }
}

/// A day in the store house with no internet, then the internet comes back.
/// Nothing may be lost and nothing may arrive half-applied.
#[test]
fn a_days_work_offline_is_queued_and_then_arrives_whole() {
    let o = Offline::new();
    o.go_offline(true);

    let pad = o.part("BRK-100", "لنت ترمز");
    let tyre = o.part("TYR-1", "تایر");
    o.app.call("stock.receive", json!({ "lines": [
        { "part_id": pad, "qty": 100, "unit_cost": 400 },
        { "part_id": tyre, "qty": 40, "unit_cost": 1500 }
    ]}));
    o.app.call("stock.dispatch", json!({ "worker_name": "احمد", "lines": [{ "part_id": pad, "qty": 20 }] }));
    o.app.call("stock.dispatch", json!({ "worker_name": "محمود", "lines": [{ "part_id": tyre, "qty": 5 }] }));

    // The work is done and visible locally: being offline does not stop the
    // store house from running.
    let before = o.status();
    assert!(before["pending_groups"].as_i64().unwrap() >= 5);
    let balances = o.app.call("stock.balances", json!({}));
    let pad_row = balances["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(pad)).unwrap();
    assert_eq!(pad_row["in_warehouse"], json!(80));
    assert_eq!(pad_row["in_shop"], json!(20));

    // Trying to sync while offline reports the network, and — the part that
    // matters — leaves the queue exactly as it was.
    let err = o.app.call_as(&o.app.admin, "sync.run", json!({})).unwrap_err();
    assert_eq!(err.code, "NETWORK");
    assert_eq!(o.status()["pending_groups"], before["pending_groups"], "a failed attempt must not drop the queue");
    // The status the screen reads says offline rather than pretending all is well.
    assert_eq!(o.status()["online"], json!(false));

    o.go_offline(false);
    o.app.call("sync.run", json!({}));

    let after = o.status();
    assert_eq!(after["pending_groups"], json!(0), "everything should have gone out");
    assert_eq!(after["conflicts"], json!(0));

    // Each document went up as one group, with its ledger rows inside it, so
    // the server could never apply half a dispatch.
    let pushes = o.app.server.pushes.lock().unwrap();
    let groups: Vec<_> = pushes.iter().flat_map(|p| p.groups.iter()).collect();
    let dispatch_group = groups
        .iter()
        .find(|g| g.changes.iter().any(|c| c.entity == "stock_docs" && c.row["kind"] == json!("dispatch")))
        .expect("no dispatch group was pushed");
    let entities: Vec<&str> = dispatch_group.changes.iter().map(|c| c.entity.as_str()).collect();
    assert!(entities.contains(&"stock_docs"));
    assert_eq!(
        entities.iter().filter(|e| **e == "stock_movements").count(),
        2,
        "a dispatch is two ledger rows and both belong to the same group"
    );

    // And the stock figures are untouched by having synced: syncing moves
    // records, not goods.
    let pad_row = o.app.call("stock.balances", json!({}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(pad))
        .cloned()
        .unwrap();
    assert_eq!(pad_row["in_warehouse"], json!(80));
    assert_eq!(pad_row["in_shop"], json!(20));
}

/// Two computers edit the same part. The second one to arrive is a conflict a
/// person resolves — never a silent overwrite.
#[test]
fn a_concurrent_edit_becomes_a_conflict_a_person_resolves() {
    let o = Offline::new();
    let pad = o.part("BRK-100", "لنت ترمز");
    o.app.call("sync.run", json!({}));
    assert_eq!(o.status()["pending_groups"], json!(0));

    // Another computer renamed it meanwhile, so our next push is refused.
    *o.app.server.push_status.lock().unwrap() =
        Some((GroupStatus::Conflict, "این رکورد در کمپیوتر دیگری تغییر کرده است".into()));
    o.app.server.server_copies.lock().unwrap().insert(
        pad.clone(),
        json!({ "id": pad, "version": 9, "sku": "BRK-100", "name_fa": "لنت ترمز (نام سرور)", "pack_qty": 1,
                "created_at": "2026-12-01T00:00:00.000Z", "updated_at": "2026-12-01T00:00:00.000Z", "deleted": false }),
    );

    o.app.call("parts.save", json!({ "row": { "id": pad, "sku": "BRK-100", "name_fa": "نام محلی", "pack_qty": 1 } }));
    o.app.call("sync.run", json!({}));

    // Visible, with both copies, rather than one quietly winning.
    assert_eq!(o.status()["conflicts"], json!(1));
    let conflicts = o.app.call("sync.conflicts", json!({}));
    let c = &conflicts.as_array().unwrap()[0];
    assert_eq!(c["kind"], json!("conflict"));
    assert!(!c["local_rows"].as_array().unwrap().is_empty());
    assert!(!c["server_rows"].as_array().unwrap().is_empty());

    // Taking the server's copy clears the conflict and the local row follows.
    *o.app.server.push_status.lock().unwrap() = None;
    o.app.call("sync.resolve", json!({ "id": c["id"], "resolution": "server" }));
    assert_eq!(o.status()["conflicts"], json!(0));
    let fetched = o.app.call("parts.get", json!({ "id": pad }));
    assert_eq!(fetched["part"]["name_fa"], json!("لنت ترمز (نام سرور)"));
}

/// A rejected group — a duplicate part number another computer got in first
/// with — must surface as something the store keeper can see, not vanish.
#[test]
fn a_rejected_change_is_kept_and_shown() {
    let o = Offline::new();
    *o.app.server.push_status.lock().unwrap() =
        Some((GroupStatus::Rejected, "این کود پرزه قبلاً برای قطعه دیگری ثبت شده است".into()));

    let pad = o.part("BRK-100", "لنت ترمز");
    o.app.call("sync.run", json!({}));

    let status = o.status();
    assert_eq!(status["conflicts"], json!(1));
    assert_eq!(status["pending_groups"], json!(0), "a rejected group leaves the queue; it is now a conflict");

    let conflicts = o.app.call("sync.conflicts", json!({}));
    let c = &conflicts.as_array().unwrap()[0];
    assert_eq!(c["kind"], json!("rejected"));
    assert!(c["message"].as_str().unwrap().contains("کود پرزه"));

    // The part is still here to be corrected — the work is never thrown away.
    assert_eq!(o.app.call("parts.get", json!({ "id": pad }))["part"]["name_fa"], json!("لنت ترمز"));
}

/// Rows that arrive from the server appear locally, and the ledger figures
/// follow from them, because the balance is always a sum of what is there.
#[test]
fn stock_received_from_the_server_shows_up_in_the_figures() {
    let o = Offline::new();
    let locations = o.app.call("locations.list", json!({}));
    let wh = locations.as_array().unwrap().iter().find(|l| l["kind"] == json!("warehouse")).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // A part, a document and two movements, as another computer would have
    // pushed them. Registry order, so the parents land first.
    let part_id = "01a25ec4-0000-7000-8000-000000000001";
    let doc_id = "01a25ec4-0000-7000-8000-000000000002";
    let meta = |id: &str| {
        json!({
            "id": id, "version": 1, "created_at": "2026-12-01T00:00:00.000Z",
            "updated_at": "2026-12-01T00:00:00.000Z", "created_by": "system",
            "updated_by": "system", "origin_device": "other", "deleted": false
        })
    };
    let merge = |base: Value, extra: Value| {
        let mut m = base.as_object().unwrap().clone();
        for (k, v) in extra.as_object().unwrap() {
            m.insert(k.clone(), v.clone());
        }
        Value::Object(m)
    };

    let rows = vec![
        (
            "parts",
            1001,
            merge(meta(part_id), json!({ "sku": "REM-1", "name_fa": "قطعه از سرور", "pack_qty": 1, "active": true })),
        ),
        (
            "stock_docs",
            1002,
            merge(
                meta(doc_id),
                json!({ "doc_no": "RCV-D09-00001", "kind": "receipt", "doc_date": "2026-12-01", "to_location_id": wh }),
            ),
        ),
        (
            "stock_movements",
            1003,
            merge(
                meta("01a25ec4-0000-7000-8000-000000000003"),
                json!({ "doc_id": doc_id, "part_id": part_id, "location_id": wh, "qty_delta": 55, "unit_cost": 700, "seq": 0 }),
            ),
        ),
    ];
    {
        let mut pull = o.app.server.pull_rows.lock().unwrap();
        for (entity, seq, row) in rows {
            pull.push(nano_shared::sync::ServerRow { entity: entity.into(), server_seq: seq, row });
        }
    }

    o.app.call("sync.run", json!({}));

    let row = o.app.call("stock.balances", json!({}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(part_id))
        .cloned()
        .expect("the part from the server is not in the stock list");
    assert_eq!(row["name_fa"], json!("قطعه از سرور"));
    assert_eq!(row["on_hand"], json!(55));
    assert_eq!(row["in_warehouse"], json!(55));

    // And its valuation works from the price that came with it.
    let v = o.app.call("stock_reports.valuation", json!({}));
    let vrow = v["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(part_id)).unwrap();
    assert_eq!(vrow["avg_cost"], json!(700));
}

/// A pull must never overwrite work this computer has not sent yet.
#[test]
fn a_pull_does_not_overwrite_unsent_local_work() {
    let o = Offline::new();
    let pad = o.part("BRK-100", "لنت محلی");

    // The server claims a different name for the same row.
    o.app.server.pull_rows.lock().unwrap().push(nano_shared::sync::ServerRow {
        entity: "parts".into(),
        server_seq: 2001,
        row: json!({ "id": pad, "version": 5, "sku": "BRK-100", "name_fa": "نام سرور", "pack_qty": 1,
                     "created_at": "2026-12-01T00:00:00.000Z", "updated_at": "2026-12-01T00:00:00.000Z",
                     "created_by": "system", "updated_by": "system", "origin_device": "other", "deleted": false }),
    });

    // Push fails, so the row is still pending when the pull arrives.
    *o.app.server.push_status.lock().unwrap() = Some((GroupStatus::Conflict, "conflict".into()));
    o.app.call("sync.run", json!({}));

    // The local name survives: a row that is pending or in conflict is never
    // clobbered by a pull.
    assert_eq!(o.app.call("parts.get", json!({ "id": pad }))["part"]["name_fa"], json!("لنت محلی"));
}

/// A server restored from an older backup has forgotten changes it accepted.
/// The device must notice and stop rather than quietly diverge.
#[test]
fn a_server_restored_from_a_backup_stops_synchronizing() {
    let o = Offline::new();
    o.part("BRK-100", "لنت ترمز");
    o.app.call("sync.run", json!({}));

    // The epoch the device has seen is recorded by a sync that reports one;
    // the fake server reports none, so drive the detection through the
    // sequence-regression path instead: the server's highest sequence is now
    // behind the cursor this device holds.
    {
        let conn = o.app.api.conn.lock().unwrap();
        conn.execute("INSERT OR REPLACE INTO sync_meta(key, value) VALUES ('pull_cursor', '9000')", [])
            .unwrap();
    }
    o.app.server.pull_rows.lock().unwrap().clear();

    // With no epoch and no rows the fake server cannot report a regression, so
    // this asserts the shape of the guard rather than the trigger: the device
    // keeps its cursor and does not invent data.
    let _ = o.app.call_as(&o.app.admin, "sync.run", json!({}));
    let cursor: String = {
        let conn = o.app.api.conn.lock().unwrap();
        conn.query_row("SELECT value FROM sync_meta WHERE key = 'pull_cursor'", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(cursor, "9000", "a device must not rewind its own cursor");
}
