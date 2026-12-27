//! One application serving the shop and the warehouse from one database.
//!
//! Everything else in this suite opens either `Domain::Sales` or
//! `Domain::Stock`. Those two can each be wrong in ways the other hides: a
//! query naming a table the other half owns, a rule that only one side
//! enforces. This file opens `Domain::All` — the build that actually ships —
//! and holds the things that are only true there:
//!
//! * both halves' methods answer, and a customer's figures carry both lists;
//! * a customer who owes money over the parts counter cannot be deleted,
//!   which is the rule a merged build has to enforce for itself because
//!   neither half's own check covers the other's tables;
//! * the administration page is offered every role, permission and setting.

mod common;

use std::sync::Arc;

use nano_core::keystore::MemoryStore;
use nano_core::{Api, Domain};
use serde_json::json;

fn merged() -> common::TestApp {
    common::TestApp::for_domain(Domain::All, "NANO کابل", "Counter-1")
}

/// The shop house of a merged build: one part on the shelf, sold over the
/// counter, and one motorcycle invoice — the two halves in one database.
fn shop_location(app: &common::TestApp) -> String {
    app.call("locations.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["kind"] == json!("shop"))
        .and_then(|l| l["id"].as_str())
        .expect("a merged build still creates the shop location")
        .to_string()
}

// ------------------------------------------------------- both halves answer

/// The dispatch in `api/mod.rs` refuses a method whose domain does not belong
/// to the build. A merged build must accept both lists, or half the window is
/// dead however well the pages render.
#[test]
fn both_halves_of_the_application_answer() {
    let app = merged();

    // The shop: a motorcycle invoice, looked up by its chassis number.
    let invoice = app.invoice("MERGED-1", 180_000);
    let id = invoice["invoice"]["id"].as_str().unwrap().to_string();
    let found = app.call("invoices.lookup", json!({ "q": "MERGED-1" }));
    assert_eq!(found["rows"].as_array().unwrap().len(), 1, "the counter finds the machine by chassis");

    // The warehouse: a part received into the shop and sold over the counter.
    let loc = shop_location(&app);
    let part = app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-9", "name_fa": "لنت ترمز", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.call(
        "stock.receive",
        json!({ "to_location_id": loc, "lines": [{ "part_id": part, "qty": 10, "unit_cost": 300 }] }),
    );
    let sale = app.call("parts_sales.create", json!({ "lines": [{ "part_id": part, "qty": 2 }], "paid": 1200 }));
    assert_eq!(sale["sale"]["total"], json!(1200), "the parts counter prices the sale");

    // Both reporting sides, which are separate method groups.
    app.call("reports.dashboard", json!({}));
    app.call("stock_reports.dashboard", json!({}));

    // And the invoice is still readable after all of it.
    let back = app.call("invoices.get", json!({ "id": id }));
    assert_eq!(back["invoice"]["mc_chassis_no"], json!("MERGED-1"));
}

/// A customer is one row shared by both halves, so in a merged build his
/// figures have to answer both questions at once: how many machines he bought,
/// and what he still owes at the parts counter. Each half alone names only its
/// own columns.
#[test]
fn a_customers_figures_carry_both_halves() {
    let app = merged();
    let loc = shop_location(&app);
    let part = app.call(
        "parts.save",
        json!({ "row": { "sku": "CBL-1", "name_fa": "تار گاز", "pack_qty": 1, "purpose": "shop", "sale_price": 200 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.call(
        "stock.receive",
        json!({ "to_location_id": loc, "lines": [{ "part_id": part, "qty": 20, "unit_cost": 120 }] }),
    );

    // One man, a machine bought in the shop and a part taken on credit.
    let invoice = app.invoice("MERGED-2", 200_000);
    let customer = invoice["invoice"]["customer_id"].as_str().unwrap().to_string();
    app.call(
        "parts_sales.create",
        json!({ "customer_id": customer, "lines": [{ "part_id": part, "qty": 1 }], "paid": 0, "payment_method": "credit" }),
    );

    let row = &app.call("customers.get", json!({ "id": customer }))["customer"];
    assert_eq!(row["invoice_count"], json!(1), "the machine he bought");
    assert_eq!(row["sale_count"], json!(1), "the part he took");
    assert_eq!(row["balance"], json!(200), "and what he still owes on it");

    let detail = app.call("customers.get", json!({ "id": customer }));
    assert_eq!(detail["invoices_as_buyer"].as_array().unwrap().len(), 1);
    assert_eq!(detail["parts_sales"].as_array().unwrap().len(), 1);
    assert_eq!(detail["balance"], json!(200));

    // The list query names the same columns, and it is a different statement.
    let listed = app.call("customers.list", json!({ "q": "" }));
    let found = listed["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(customer)).expect("listed");
    assert_eq!(found["invoice_count"], json!(1));
    assert_eq!(found["sale_count"], json!(1));
    assert_eq!(found["balance"], json!(200));
}

// --------------------------------------------------- the rule only this build has

/// While the shop and the warehouse were separate programs, each refused a
/// deletion on the history it could see and trusted the other to do the same.
/// In one database that reasoning no longer holds: the tables recording an
/// unpaid counter sale are right there, so this build has to refuse on both.
#[test]
fn a_customer_who_owes_at_the_parts_counter_cannot_be_deleted() {
    let app = merged();
    let loc = shop_location(&app);
    let part = app.call(
        "parts.save",
        json!({ "row": { "sku": "OIL-1", "name_fa": "روغن", "pack_qty": 1, "purpose": "shop", "sale_price": 400 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.call(
        "stock.receive",
        json!({ "to_location_id": loc, "lines": [{ "part_id": part, "qty": 10, "unit_cost": 200 }] }),
    );

    // A man with nothing but a parts sale: no invoice, so the motorcycle
    // side's own check would find nothing and let him go.
    let customer = app.customer("کریم");
    app.call(
        "parts_sales.create",
        json!({ "customer_id": customer, "lines": [{ "part_id": part, "qty": 1 }], "paid": 0, "payment_method": "credit" }),
    );

    let err = app.call_err("customers.delete", json!({ "id": customer }));
    assert_eq!(err.code, "BUSINESS_RULE", "refused as a rule, not as a crash: {err:?}");

    // And he is still there to be billed.
    let back = app.call("customers.get", json!({ "id": customer }));
    assert_eq!(back["customer"]["full_name"], json!("کریم"));
    assert_eq!(back["balance"], json!(400));
}

/// The same refusal from the other side, which the warehouse half alone would
/// have missed: a buyer with an invoice and no parts history.
#[test]
fn a_customer_with_an_invoice_cannot_be_deleted() {
    let app = merged();
    let invoice = app.invoice("MERGED-3", 150_000);
    let customer = invoice["invoice"]["customer_id"].as_str().unwrap().to_string();
    let err = app.call_err("customers.delete", json!({ "id": customer }));
    assert_eq!(err.code, "BUSINESS_RULE", "refused as a rule, not as a crash: {err:?}");
}

/// A customer with no history on either side still goes, so the rule above is
/// a rule and not a wall.
#[test]
fn a_customer_with_no_history_is_still_deleted() {
    let app = merged();
    let customer = app.customer("کسی که چیزی نخریده");
    app.call("customers.delete", json!({ "id": customer }));
    let err = app.call_err("customers.get", json!({ "id": customer }));
    assert_eq!(err.code, "NOT_FOUND", "{err:?}");
}

// ----------------------------------------------- what the administrator sees

/// The administration page is built from this catalogue. In a merged build it
/// has to offer every permission and every role in the business, or an
/// administrator cannot grant a job that the application can perform.
#[test]
fn the_administrator_is_offered_every_role_and_permission() {
    let app = merged();
    let catalog = app.call("permissions.catalog", json!({}));
    let perms = catalog["permissions"].as_array().unwrap();
    let roles = catalog["roles"].as_array().unwrap();

    assert_eq!(
        perms.len(),
        nano_shared::Permission::ALL.len(),
        "a merged build grants every permission there is"
    );
    assert_eq!(roles.len(), 8, "every job in the shop and the warehouse");

    // Named jobs from each half, so a reordering of the enum cannot hide one.
    for expected in ["sales", "technician", "warehouse", "counter", "admin", "owner"] {
        assert!(roles.iter().any(|r| r["role"] == json!(expected)), "role `{expected}` is offered");
    }
    // A permission from each half, by name.
    for expected in ["sales.create", "stock.move", "parts_sales.create", "customers.view"] {
        assert!(perms.iter().any(|p| p == expected), "permission `{expected}` is offered");
    }

    // The warehouse keeper's own defaults survive the merge: he runs the
    // store house and has no business writing motorcycle invoices.
    let warehouse = roles.iter().find(|r| r["role"] == json!("warehouse")).unwrap();
    let granted = warehouse["permissions"].as_array().unwrap();
    assert!(granted.iter().any(|p| p == "stock.move"));
    assert!(!granted.iter().any(|p| p == "sales.create"), "the store keeper writes no invoices");

    // The owner reads the business without running the day's work. The pair
    // that matters is `stock.view` without `stock.move`: he sees what is on
    // the shelf and what it is worth, and the ledger stays the store
    // keeper's to write.
    let owner = roles.iter().find(|r| r["role"] == json!("owner")).unwrap();
    let his = owner["permissions"].as_array().unwrap();
    for may in ["stock.view", "stock_reports.view", "reports.view", "accounting.view", "settings.manage"] {
        assert!(his.iter().any(|p| p == may), "the owner may `{may}`");
    }
    for may_not in ["stock.move", "stock.count", "production.record", "parts.edit", "users.manage", "audit.view"] {
        assert!(!his.iter().any(|p| p == may_not), "the owner does not `{may_not}`");
    }
}

/// Settings are two lists chained. A merged build has to see both, because one
/// window prints the dispatch slip and the warranty card alike.
#[test]
fn settings_carry_both_halves() {
    let app = merged();
    let s = app.call("settings.get", json!({}));
    assert!(s.get("warranty_terms_motorcycle").is_some(), "the shop's warranty wording");
    assert!(s.get("dispatch_note_footer").is_some(), "the warehouse's dispatch slip");
    assert!(s.get("store_name").is_some(), "and the shared ones");

    // Both are editable from the one settings page.
    app.call(
        "settings.save",
        json!({ "values": { "dispatch_note_footer": "تحویل گرفتم.", "currency_label": "افغانی" } }),
    );
    let after = app.call("settings.get", json!({}));
    assert_eq!(after["dispatch_note_footer"], json!("تحویل گرفتم."));
    assert_eq!(after["currency_label"], json!("افغانی"));
}

/// The indexes and tables are generated per domain. A merged build carries
/// both halves' entities in one file, and a missing index is invisible until
/// a query is slow — so this asserts the tables themselves are all there.
#[test]
fn one_database_holds_every_entity() {
    let app = merged();
    for def in nano_shared::ENTITIES {
        let conn = app.api.conn.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [def.name], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "entity `{}` has no table in a merged build", def.name);
    }
}

// ------------------------------------------- the shop that was here already

/// Open a file-backed application twice over one database, the way an update
/// does: the first call is the build the shop had, the second the build it
/// has now.
fn reopen(dir: &std::path::Path, secrets: Arc<MemoryStore>, server: Arc<common::FakeServer>, domain: Domain) -> Api {
    Api::open(dir, secrets, common::factory(server), domain).unwrap()
}

/// The upgrade every existing shop actually performs.
///
/// NANO was installed when it sold motorcycles and nothing else, so set-up
/// wrote no storage locations -- that build had no warehouse to keep. The
/// merged build serves both halves against the same database, and until this
/// was fixed every stock movement was refused with "the storage location
/// «warehouse» is not defined": a thing the shop was never given the chance
/// to define, named in a message that offers nowhere to go.
#[test]
fn a_shop_upgraded_from_the_motorcycle_application_can_still_move_stock() {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemoryStore::default());
    let server = Arc::new(common::FakeServer::default());

    // Yesterday: the motorcycle application, set up and used.
    {
        let api = reopen(dir.path(), secrets.clone(), server.clone(), Domain::Sales);
        api.call(
            None,
            "setup.create_store",
            json!({ "store_name": "NANO کابل", "device_name": "Counter-1",
                    "admin_username": "Admin", "admin_full_name": "مدیر", "admin_password": "admin1234" }),
        )
        .unwrap();
        let conn = api.conn.lock().unwrap();
        // Not merely empty: the motorcycle application keeps no stock, so the
        // table it would be kept in is not part of its schema at all.
        let n: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'locations'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "the motorcycle application has nowhere to keep stock");
    }

    // Today: the same database, opened by the one application.
    let api = reopen(dir.path(), secrets, server.clone(), Domain::All);
    let app = common::TestApp { admin: common::login(&api, "admin", "admin1234"), api, server };

    let listed = app.call("locations.list", json!({}));
    let places = listed.as_array().unwrap();
    assert_eq!(places.len(), 3, "the store house, the assembly store and the shop are put back");
    for kind in ["warehouse", "assembly", "shop"] {
        assert!(places.iter().any(|l| l["kind"] == json!(kind)), "`{kind}` is defined");
    }

    // And the movement that used to be refused now goes through, without the
    // screen naming a location: with one store house there is nothing to pick.
    let part = app.call(
        "parts.save",
        json!({ "row": { "sku": "BRK-1", "name_fa": "لنت ترمز", "pack_qty": 1, "purpose": "shop", "sale_price": 600 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.call("stock.receive", json!({ "lines": [{ "part_id": part, "qty": 10, "unit_cost": 300 }] }));
    let balances = app.call("stock.balances", json!({ "q": "" }));
    let rows = balances["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["on_hand"], json!(10), "ten pads in the store house");
}

/// Putting them back must not make a second set, and must not undo a renaming.
/// A shop that calls its store house something else still has exactly one.
#[test]
fn a_renamed_store_house_is_left_alone_when_the_application_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemoryStore::default());
    let server = Arc::new(common::FakeServer::default());

    let id = {
        let api = reopen(dir.path(), secrets.clone(), server.clone(), Domain::All);
        let app = common::TestApp {
            admin: {
                api.call(
                    None,
                    "setup.create_store",
                    json!({ "store_name": "NANO کابل", "device_name": "Counter-1",
                            "admin_username": "Admin", "admin_full_name": "مدیر", "admin_password": "admin1234" }),
                )
                .unwrap();
                common::login(&api, "admin", "admin1234")
            },
            api,
            server: server.clone(),
        };
        let listed = app.call("locations.list", json!({}));
        let house = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["kind"] == json!("warehouse"))
            .cloned()
            .expect("set-up defined a store house");
        // The shop renames it and gives it a code of its own.
        app.call(
            "locations.save",
            json!({ "row": { "id": house["id"], "code": "GDM", "name": "گدام کلان", "kind": "warehouse", "active": true } }),
        );
        house["id"].as_str().unwrap().to_string()
    };

    // Reopening runs the repair again.
    let api = reopen(dir.path(), secrets, server.clone(), Domain::All);
    let app = common::TestApp { admin: common::login(&api, "admin", "admin1234"), api, server };
    let listed = app.call("locations.list", json!({}));
    let places = listed.as_array().unwrap();
    assert_eq!(places.len(), 3, "still three places, not six");
    let houses: Vec<_> = places.iter().filter(|l| l["kind"] == json!("warehouse")).collect();
    assert_eq!(houses.len(), 1, "one store house, not two");
    assert_eq!(houses[0]["id"], json!(id), "the same row");
    assert_eq!(houses[0]["name"], json!("گدام کلان"), "keeping the name the shop gave it");
}

// ------------------------------------------------- connecting without asking

/// A shop that never visited the synchronization page is still connected.
///
/// A release build carries the database address, and the first computer on an
/// empty database needs no password -- so there is nothing to decide and
/// nothing to type, and the form the shop was expected to find and submit was
/// a step that could only be forgotten. When it was forgotten the shop worked
/// away locally believing it was backed up.
#[test]
fn the_first_computer_connects_itself() {
    let app = merged();
    assert_eq!(app.call("sync.status", json!({}))["device"]["registered"], json!(false));

    let connected = app.api.connect_online("postgresql://nano@example.test:5432/nano").unwrap();
    assert!(connected, "nothing to ask, so it connected");

    let asked = app.server.registrations.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].admin_username.is_none(), "an empty database asks for no password");
    assert!(asked[0].bootstrap_token.is_none(), "and for no token");
    drop(asked);

    let status = app.call("sync.status", json!({}));
    assert_eq!(status["device"]["registered"], json!(true));
    assert_eq!(status["device"]["code"], json!("D01"), "the first computer keeps the first code");

    // And it stays connected rather than registering again on every tick.
    assert!(!app.api.connect_online("postgresql://nano@example.test:5432/nano").unwrap());
    assert_eq!(app.server.registrations.lock().unwrap().len(), 1);
}

/// It must not connect a computer that has nothing to send and may be about to
/// join a shop that already exists -- that path asks for an administrator and
/// pulls the shop down, and a device registered behind its back would have
/// claimed a code first.
#[test]
fn a_computer_with_no_shop_on_it_connects_to_nothing() {
    let server = Arc::new(common::FakeServer::default());
    let api = Api::open_memory(
        Arc::new(MemoryStore::default()),
        common::factory(server.clone()),
        Domain::All,
    )
    .unwrap();

    assert!(!api.connect_online("postgresql://nano@example.test:5432/nano").unwrap());
    assert!(server.registrations.lock().unwrap().is_empty(), "the database was never contacted");
}

/// A database that already holds a shop refuses a computer that brings no
/// password, and that refusal must not be swallowed: the synchronization page
/// is where the administrator's password is asked for, and the shop has to be
/// told to go there.
#[test]
fn a_database_that_already_holds_a_shop_still_wants_a_password() {
    let app = merged();
    *app.server.register_error.lock().unwrap() = Some("اطلاعات ورود مدیر لازم است".into());

    let err = app.api.connect_online("postgresql://nano@example.test:5432/nano").unwrap_err();
    assert_eq!(err.code, "BAD_REQUEST");
    assert_eq!(app.call("sync.status", json!({}))["device"]["registered"], json!(false));
}

// ------------------------------------------------------------- one shop only

/// Three computers, each set up on its own, become one shop.
///
/// Every one of them called itself `D01` and started its invoice numbers at
/// one, because each believed it was the whole shop. Bringing them together
/// used to be impossible: the second computer asked to keep `D01`, the
/// database said that code was taken, and registration was refused -- leaving
/// a shop with three sets of books and no way to join them.
///
/// A taken code is now simply replaced. What the computer already wrote keeps
/// the numbers that were printed on paper and handed to customers; what it
/// writes from now on carries the new code.
#[test]
fn a_computer_that_kept_its_own_books_joins_the_shop() {
    let app = merged();
    app.invoice("OWNBOOKS-1", 120_000);

    // The database already holds another computer's shop, and that computer
    // took D01 first.
    *app.server.taken_codes.lock().unwrap() = vec!["D01".into()];

    let before = app.call("sync.status", json!({}))["device"]["registered"].clone();
    assert_eq!(before, json!(false));

    app.call("setup.join_with_login", json!({ "username": "admin", "password": "admin1234", "server_url": "postgresql://nano@example.test:5432/nano" }));

    let status = app.call("sync.status", json!({}));
    assert_eq!(status["device"]["registered"], json!(true));
    assert_ne!(status["device"]["code"], json!("D01"), "it must not keep a code another computer holds");

    // And its own work went up rather than being left behind.
    let pushed = app.server.pushes.lock().unwrap();
    let entities: Vec<&str> =
        pushed.iter().flat_map(|r| r.groups.iter()).flat_map(|g| g.changes.iter()).map(|c| c.entity.as_str()).collect();
    assert!(entities.contains(&"invoices"), "the invoices it wrote alone must reach the database");
    assert!(entities.contains(&"users"), "and so must the users who wrote them");
}

/// The invoice numbers already on paper are left exactly as they are.
///
/// A customer holds a printed factor. Renumbering it to make a database tidy
/// would break the only link between the paper in their hand and the record,
/// so two factors from two computers may carry the same number, and a search
/// returns both -- which is what actually happened.
#[test]
fn joining_does_not_renumber_what_was_already_printed() {
    let app = merged();
    let invoice = app.invoice("OWNBOOKS-2", 95_000);
    let number = invoice["invoice"]["invoice_no"].as_str().unwrap().to_string();

    *app.server.taken_codes.lock().unwrap() = vec!["D01".into()];
    app.call("setup.join_with_login", json!({ "username": "admin", "password": "admin1234", "server_url": "postgresql://nano@example.test:5432/nano" }));

    let after = app.call("invoices.get", json!({ "id": invoice["invoice"]["id"] }));
    assert_eq!(after["invoice"]["invoice_no"], json!(number), "a printed number is a record, not a key");
}

/// Merging must not lock the shop out of its own program.
///
/// All three computers called their owner `admin`, each with a different
/// password. Once they are one shop the name is no longer unique, and looking
/// up a single row returned whichever one SQLite reached first -- so two of
/// the three owners were told their own password was wrong, on their own
/// machine, with nothing on screen to say why.
#[test]
fn two_people_called_admin_can_both_still_sign_in() {
    let app = merged();

    // The second computer's owner, arriving with the rest of its shop.
    app.call(
        "users.save",
        json!({ "username": "admin2", "full_name": "مدیر دوم", "role": "admin", "password": "Second123!" }),
    );
    // Renamed to collide the way a pull from another computer would: that one
    // was created on a machine where no `admin` existed to object.
    {
        let conn = app.api.conn.lock().unwrap();
        conn.execute("UPDATE users SET username = 'admin' WHERE username = 'admin2'", []).unwrap();
    }

    for password in ["admin1234", "Second123!"] {
        let out = app
            .api
            .call(None, "auth.login", json!({ "username": "admin", "password": password }))
            .unwrap_or_else(|e| panic!("`{password}` was refused: {}", e.message));
        assert!(out["token"].as_str().is_some_and(|t| !t.is_empty()));
    }

    // And a wrong password is still a wrong password.
    let err = app.api.call(None, "auth.login", json!({ "username": "admin", "password": "Nope123!" })).unwrap_err();
    assert_eq!(err.code, "INVALID_CREDENTIALS");
}

/// Which card reader is plugged into this computer is a fact about this
/// computer. The shop's settings are one set that every computer shares, so a
/// reader kept there would be overwritten by whichever counter chose last.
#[test]
fn the_card_reader_choice_stays_on_this_computer() {
    let app = merged();
    app.call("nfc.choose", json!({ "reader": "ACS ACR122U 0" }));

    let settings = app.call("settings.get", json!({}));
    assert!(settings.get("nfc_reader").is_none(), "the reader must not be one of the shop's settings");

    let conn = app.api.conn.lock().unwrap();
    let stored: Option<String> = conn.query_row("SELECT nfc_reader FROM device", [], |r| r.get(0)).unwrap();
    assert_eq!(stored.as_deref(), Some("ACS ACR122U 0"));
}
