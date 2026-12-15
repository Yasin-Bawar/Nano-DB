//! The Supabase half of the protocol, against a real PostgreSQL.
//!
//! `supabase_schema.rs` checks the migrations *statically* — that every
//! registry column is there and that nothing but the sync functions is
//! granted. This suite actually runs them: it applies the migrations to a
//! throwaway database of its own and drives `sync_register`, `sync_push` and `sync_pull`
//! as a device would.
//!
//! It calls the functions over SQL rather than over PostgREST on purpose. The
//! plpgsql is the part that is new and can be wrong; `SupabaseTransport` is a
//! thin typed wrapper over these same calls.
//!
//! Skipped unless a connection string is given, so an ordinary `cargo test`
//! needs no database:
//!
//!     NANO_SUPABASE_TEST_URL=postgres://postgres:postgres@localhost:5432/postgres \
//!       cargo test -p nano-core --test supabase_e2e

use serde_json::{json, Value};
use tokio_postgres::{Client, NoTls};

const MIGRATIONS: &[(&str, &str)] = &[
    ("001_schema", include_str!("../../../db/supabase/migrations/001_schema.sql")),
    ("002_constraints", include_str!("../../../db/supabase/migrations/002_constraints.sql")),
    ("003_sync", include_str!("../../../db/supabase/migrations/003_sync.sql")),
    ("004_security", include_str!("../../../db/supabase/migrations/004_security.sql")),
    ("005_production", include_str!("../../../db/supabase/migrations/005_production_sales_approval.sql")),
    ("006_accounting", include_str!("../../../db/supabase/migrations/006_accounting.sql")),
];

const BOOTSTRAP: &str = "bootstrap-token-for-tests";

/// What PostgreSQL actually objected to.
///
/// `tokio_postgres::Error` displays as the bare words "db error": the severity,
/// SQLSTATE, message and position all sit in the wrapped `DbError`, so a
/// failing migration otherwise reports nothing a reader can act on.
fn explain(e: &tokio_postgres::Error) -> String {
    let Some(db) = e.as_db_error() else { return e.to_string() };
    let mut out = format!("[{}] {}", db.code().code(), db.message());
    for (label, value) in [("detail", db.detail()), ("hint", db.hint()), ("where", db.where_())] {
        if let Some(v) = value {
            out.push_str(&format!("\n    {label}: {v}"));
        }
    }
    out
}

/// A database of this test's own, with the migrations applied, or `None` when
/// none was configured.
///
/// Every test gets a separate database, the way `nano-server/tests/e2e.rs`
/// already does. This suite used to share the one database named in the
/// connection string and begin each test by dropping the `stock` schema, which
/// holds together only while a single test runs: `cargo test` runs them
/// concurrently, so each was dropping the schema its siblings were still
/// migrating into, and all of them died partway through a migration.
async fn fresh() -> Option<Client> {
    let base = std::env::var("NANO_SUPABASE_TEST_URL").ok()?;
    let config: tokio_postgres::Config =
        base.parse().unwrap_or_else(|e| panic!("NANO_SUPABASE_TEST_URL is not a connection string: {e}"));
    let db_name = format!("nano_supabase_{}", uuid::Uuid::new_v4().simple());

    {
        let (admin, connection) = config.connect(NoTls).await.expect("connect to the configured database");
        let handle = tokio::spawn(async move {
            if let Err(e) = connection.await {
                eprintln!("admin connection error: {e}");
            }
        });
        // Deliberately not inside a transaction: PostgreSQL refuses CREATE
        // DATABASE in one, and `batch_execute` wraps nothing of its own.
        //
        // Creating a database copies a template, and PostgreSQL refuses while
        // anything else is connected to that template (SQLSTATE 55006). With
        // the whole suite starting at once some of these calls overlap, so a
        // refusal on that ground is waited out rather than failed on.
        let mut attempt = 0;
        loop {
            match admin.batch_execute(&format!("create database {db_name}")).await {
                Ok(()) => break,
                Err(e) if attempt < 20 && e.as_db_error().map(|d| d.code().code()) == Some("55006") => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(e) => panic!("create database {db_name}: {}", explain(&e)),
            }
        }
        drop(admin);
        let _ = handle.await;
    }

    let mut config = config;
    config.dbname(&db_name);
    let (client, connection) = config.connect(NoTls).await.expect("connect to the test database");
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            eprintln!("connection error: {e}");
        }
    });

    // Supabase has these roles and schema; a plain PostgreSQL does not, so
    // create what the migrations expect. Schemas belong to the new database and
    // cannot collide, but roles are shared by the whole cluster: with the tests
    // running at once, two can reach this at the same moment and the loser of
    // that race must carry on rather than fail.
    //
    // Which error that loser sees depends on how far the winner got. Once the
    // role is committed PostgreSQL reports `duplicate_object`; when both
    // statements are in flight the loser instead trips the unique index behind
    // `pg_authid`, which is a plain `unique_violation`. Both mean the role is
    // there, which is all this needs.
    client
        .batch_execute(
            "create schema if not exists extensions;
             do $$ begin create role anon;
               exception when duplicate_object or unique_violation then null; end $$;
             do $$ begin create role authenticated;
               exception when duplicate_object or unique_violation then null; end $$;",
        )
        .await
        .unwrap_or_else(|e| panic!("prepare: {}", explain(&e)));

    for (name, sql) in MIGRATIONS {
        client.batch_execute(sql).await.unwrap_or_else(|e| panic!("migration {name} failed: {}", explain(&e)));
    }
    // The bootstrap token is read with `current_setting`, which is how the
    // operator supplies it without putting it in a table.
    client
        .batch_execute(&format!("set stock.bootstrap_token = '{BOOTSTRAP}'"))
        .await
        .expect("set bootstrap token");
    Some(client)
}

async fn call(c: &Client, sql: &str, args: &[&(dyn tokio_postgres::types::ToSql + Sync)]) -> Value {
    c.query_one(sql, args).await.unwrap_or_else(|e| panic!("{sql}: {}", explain(&e))).get(0)
}

/// Register a first device the way a new warehouse computer does.
async fn register(c: &Client, device_id: &str, name: &str) -> Value {
    call(
        c,
        "select stock.sync_register($1::jsonb)",
        &[&json!({ "device_id": device_id, "device_name": name, "bootstrap_token": BOOTSTRAP })],
    )
    .await
}

fn meta(id: &str, version: i64, author: &str) -> Value {
    json!({
        "id": id, "version": version,
        "created_at": "2026-12-01T00:00:00.000Z", "updated_at": "2026-12-01T00:00:00.000Z",
        "created_by": author, "updated_by": author, "origin_device": "d1", "deleted": false
    })
}

fn merge(a: Value, b: Value) -> Value {
    let mut m = a.as_object().unwrap().clone();
    for (k, v) in b.as_object().unwrap() {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}

fn change(entity: &str, id: &str, base: i64, row: Value) -> Value {
    json!({ "entity": entity, "id": id, "base_version": base, "row": row })
}

fn group(id: &str, changes: Vec<Value>) -> Value {
    json!({ "group_id": id, "changes": changes })
}

async fn push(c: &Client, token: &str, groups: Vec<Value>) -> Value {
    call(
        c,
        "select stock.sync_push($1, $2::jsonb)",
        &[&token, &json!({ "protocol": 1, "device_id": "d1", "groups": groups })],
    )
    .await
}

async fn pull(c: &Client, token: &str, cursor: i64) -> Value {
    call(c, "select stock.sync_pull($1, $2, $3)", &[&token, &cursor, &500i32]).await
}

const WH: &str = "01a25ec4-0000-7000-8000-00000000a001";
const PART: &str = "01a25ec4-0000-7000-8000-00000000a002";
const DOC: &str = "01a25ec4-0000-7000-8000-00000000a003";
const SHOP: &str = "01a25ec4-0000-7000-8000-00000000a004";
const ADMIN: &str = "01a25ec4-0000-7000-8000-00000000a005";

/// An admin account and the two places stock can sit — what a first run
/// pushes before any goods exist.
async fn seed(c: &Client, token: &str) {
    let r = push(
        c,
        token,
        vec![group(
            "g-seed",
            vec![
                change(
                    "users",
                    ADMIN,
                    0,
                    merge(
                        meta(ADMIN, 0, "system"),
                        json!({ "username": "admin", "full_name": "مدیر", "role": "admin",
                                "password_hash": "$argon2id$v=19$m=1,t=1,p=1$c2FsdA$aaaa", "active": true,
                                "must_change_password": false }),
                    ),
                ),
                change(
                    "locations",
                    WH,
                    0,
                    merge(meta(WH, 0, ADMIN), json!({ "code": "WH", "name": "انبار مرکزی", "kind": "warehouse", "active": true })),
                ),
                change(
                    "locations",
                    SHOP,
                    0,
                    merge(meta(SHOP, 0, ADMIN), json!({ "code": "SHOP", "name": "فروشگاه", "kind": "shop", "active": true })),
                ),
            ],
        )],
    )
    .await;
    assert_eq!(r["results"][0]["status"], json!("applied"), "seed failed: {r}");
}

fn part_row(sku: &str) -> Value {
    merge(
        meta(PART, 0, ADMIN),
        json!({ "code": "PRT-D01-00001", "sku": sku, "name_fa": "لنت ترمز", "unit": "piece",
                "item_kind": "part", "purpose": "shop", "pack_qty": 1, "min_stock": 10, "active": true }),
    )
}

#[tokio::test]
async fn the_protocol_version_and_epoch_are_reported() {
    let Some(c) = fresh().await else { return };
    let health: Value = call(&c, "select stock.sync_health()", &[]).await;
    assert_eq!(health["status"], json!("ok"));
    assert_eq!(health["protocol"], json!(nano_shared::SYNC_PROTOCOL_VERSION));

    let reg = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await;
    assert_eq!(reg["device_code"], json!("D01"));
    assert_eq!(reg["server_empty"], json!(true));
    let token = reg["device_token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);

    let p = pull(&c, &token, 0).await;
    assert!(p["epoch"].as_str().is_some(), "a device needs an epoch to detect a restore");
}

/// Only the first computer may use the bootstrap token, and only while the
/// warehouse has no accounts.
#[tokio::test]
async fn the_bootstrap_token_stops_working_once_an_account_exists() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();

    // A wrong token is refused even while the warehouse is empty.
    let err = c
        .query_one(
            "select stock.sync_register($1::jsonb)",
            &[&json!({ "device_id": "01a25ec4-0000-7000-8000-00000000b002", "bootstrap_token": "wrong-token-aaaa" })],
        )
        .await
        .err()
        .expect("a wrong bootstrap token must be refused");
    assert_eq!(err.code().map(|c| c.code()), Some("42501"));

    seed(&c, &token).await;

    // Now that an admin exists, the bootstrap route is closed.
    let err = c
        .query_one(
            "select stock.sync_register($1::jsonb)",
            &[&json!({ "device_id": "01a25ec4-0000-7000-8000-00000000b003", "bootstrap_token": BOOTSTRAP })],
        )
        .await
        .err()
        .expect("the bootstrap token must stop working once an account exists");
    assert_eq!(err.code().map(|c| c.code()), Some("42501"));
}

/// An unknown or revoked device gets nothing.
#[tokio::test]
async fn a_revoked_device_cannot_sync() {
    let Some(c) = fresh().await else { return };
    let dev = "01a25ec4-0000-7000-8000-00000000b001";
    let token = register(&c, dev, "Store-1").await["device_token"].as_str().unwrap().to_string();
    pull(&c, &token, 0).await;

    c.execute("update stock.devices set revoked_at = now() where id::text = $1", &[&dev]).await.unwrap();
    let err = c
        .query_one("select stock.sync_pull($1, 0, 10)", &[&token])
        .await
        .err()
        .expect("a revoked device must be refused");
    assert_eq!(err.code().map(|c| c.code()), Some("42501"));

    let err = c
        .query_one("select stock.sync_push($1, $2::jsonb)", &[&"0".repeat(64), &json!({ "protocol": 1, "groups": [] })])
        .await
        .err()
        .expect("an unknown token must be refused");
    assert_eq!(err.code().map(|c| c.code()), Some("42501"));
}

/// The whole point: a dispatch is one group of five rows, applied together,
/// and it comes back on a pull in an order that satisfies the foreign keys.
#[tokio::test]
async fn a_dispatch_applies_as_one_group_and_pulls_back() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;

    let mv = |id: &str, loc: &str, qty: i64, seq: i64| {
        change(
            "stock_movements",
            id,
            0,
            merge(
                meta(id, 0, ADMIN),
                json!({ "doc_id": DOC, "part_id": PART, "location_id": loc, "qty_delta": qty, "seq": seq }),
            ),
        )
    };

    let r = push(
        &c,
        &token,
        vec![
            group("g-part", vec![change("parts", PART, 0, part_row("BRK-100"))]),
            // The document and both ledger legs in one group, pointing at each
            // other: only deferred foreign keys make this possible.
            group(
                "g-dispatch",
                vec![
                    change(
                        "stock_docs",
                        DOC,
                        0,
                        merge(
                            meta(DOC, 0, ADMIN),
                            json!({ "doc_no": "DSP-D01-00001", "kind": "dispatch", "doc_date": "2026-12-02",
                                    "from_location_id": WH, "to_location_id": SHOP, "worker_name": "احمد" }),
                        ),
                    ),
                    mv("01a25ec4-0000-7000-8000-00000000c001", WH, -20, 0),
                    mv("01a25ec4-0000-7000-8000-00000000c002", SHOP, 20, 1),
                ],
            ),
        ],
    )
    .await;
    for g in r["results"].as_array().unwrap() {
        assert_eq!(g["status"], json!("applied"), "group {} was not applied: {g}", g["group_id"]);
    }

    // The balance is the sum of the ledger, and the two legs cancel out, so
    // the business still owns all twenty.
    let total: i64 = c
        .query_one("select coalesce(sum(qty_delta), 0)::bigint from stock.stock_movements where part_id::text = $1", &[&PART])
        .await
        .unwrap()
        .get(0);
    assert_eq!(total, 0);
    let in_shop: i64 = c
        .query_one(
            "select coalesce(sum(qty_delta), 0)::bigint from stock.stock_movements where part_id::text = $1 and location_id::text = $2",
            &[&PART, &SHOP],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(in_shop, 20);

    // Pulled back in sequence order, parents before children.
    let p = pull(&c, &token, 0).await;
    let entities: Vec<&str> = p["changes"].as_array().unwrap().iter().filter_map(|r| r["entity"].as_str()).collect();
    let pos = |e: &str| entities.iter().position(|x| *x == e).unwrap();
    assert!(pos("locations") < pos("parts"), "a part must arrive after the places: {entities:?}");
    assert!(pos("parts") < pos("stock_docs"));
    assert!(pos("stock_docs") < pos("stock_movements"));
    assert_eq!(p["has_more"], json!(false));
    assert!(p["next_cursor"].as_i64().unwrap() > 0);

    // A second pull from the new cursor is empty: nothing is sent twice.
    let p2 = pull(&c, &token, p["next_cursor"].as_i64().unwrap()).await;
    assert_eq!(p2["changes"].as_array().unwrap().len(), 0);
}

/// Two computers editing one row: the second is a conflict, with the server's
/// copy attached, not a silent overwrite.
#[tokio::test]
async fn a_stale_version_is_a_conflict_and_nothing_is_overwritten() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;
    push(&c, &token, vec![group("g1", vec![change("parts", PART, 0, part_row("BRK-100"))])]).await;

    // Version 1 is on the server now. A device still holding version 1 edits
    // it successfully...
    let mut v1 = part_row("BRK-100");
    v1["name_fa"] = json!("نام اول");
    let ok = push(&c, &token, vec![group("g2", vec![change("parts", PART, 1, v1)])]).await;
    assert_eq!(ok["results"][0]["status"], json!("applied"));

    // ...and a second device, also holding version 1, is refused.
    let mut v2 = part_row("BRK-100");
    v2["name_fa"] = json!("نام دوم");
    let conflict = push(&c, &token, vec![group("g3", vec![change("parts", PART, 1, v2)])]).await;
    assert_eq!(conflict["results"][0]["status"], json!("conflict"));
    // The server's copy comes back so a person can choose.
    let rows = conflict["results"][0]["server_rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["row"]["name_fa"], json!("نام اول"));

    let stored: String = c
        .query_one("select name_fa from stock.parts where id::text = $1", &[&PART])
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, "نام اول", "the refused push must not have changed anything");
}

/// A duplicate part number created on a disconnected computer is refused when
/// it arrives, with a message the store keeper can act on — the whole reason
/// the unique indexes exist on the server as well as the client.
#[tokio::test]
async fn a_duplicate_part_number_is_rejected_with_a_readable_message() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;
    push(&c, &token, vec![group("g1", vec![change("parts", PART, 0, part_row("BRK-100"))])]).await;

    let other = "01a25ec4-0000-7000-8000-00000000d001";
    let mut dup = merge(
        meta(other, 0, ADMIN),
        json!({ "code": "PRT-D02-00001", "sku": "brk-100", "name_fa": "لنت دیگر", "unit": "piece",
                "item_kind": "part", "purpose": "shop", "pack_qty": 1, "active": true }),
    );
    dup["id"] = json!(other);
    let r = push(&c, &token, vec![group("g2", vec![change("parts", other, 0, dup)])]).await;
    assert_eq!(r["results"][0]["status"], json!("rejected"));
    assert!(
        r["results"][0]["message"].as_str().unwrap().contains("کود پرزه"),
        "unhelpful message: {}",
        r["results"][0]["message"]
    );

    // And only one part exists.
    let n: i64 = c.query_one("select count(*)::bigint from stock.parts", &[]).await.unwrap().get(0);
    assert_eq!(n, 1);
}

/// A group that fails part-way leaves nothing behind: the document must not
/// survive its own movements being refused.
#[tokio::test]
async fn a_refused_group_is_rolled_back_entirely() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;
    push(&c, &token, vec![group("g1", vec![change("parts", PART, 0, part_row("BRK-100"))])]).await;

    // The movement points at a part that does not exist, so the deferred
    // foreign key fails when the group ends — after the document was inserted.
    let missing_part = "01a25ec4-0000-7000-8000-00000000e999";
    let r = push(
        &c,
        &token,
        vec![group(
            "g-bad",
            vec![
                change(
                    "stock_docs",
                    DOC,
                    0,
                    merge(
                        meta(DOC, 0, ADMIN),
                        json!({ "doc_no": "DSP-D01-00009", "kind": "dispatch", "doc_date": "2026-12-02",
                                "from_location_id": WH, "to_location_id": SHOP, "worker_name": "احمد" }),
                    ),
                ),
                change(
                    "stock_movements",
                    "01a25ec4-0000-7000-8000-00000000c009",
                    0,
                    merge(
                        meta("01a25ec4-0000-7000-8000-00000000c009", 0, ADMIN),
                        json!({ "doc_id": DOC, "part_id": missing_part, "location_id": WH, "qty_delta": -5, "seq": 0 }),
                    ),
                ),
            ],
        )],
    )
    .await;
    assert_eq!(r["results"][0]["status"], json!("rejected"));

    let docs: i64 = c.query_one("select count(*)::bigint from stock.stock_docs", &[]).await.unwrap().get(0);
    let moves: i64 = c.query_one("select count(*)::bigint from stock.stock_movements", &[]).await.unwrap().get(0);
    assert_eq!((docs, moves), (0, 0), "a refused group must leave no trace");
}

/// Permission is re-checked against the replicated accounts, so a tampered
/// client cannot write what its user may not.
#[tokio::test]
async fn the_server_rechecks_what_the_author_may_write() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;

    // A warehouse account, created by the admin.
    let keeper = "01a25ec4-0000-7000-8000-00000000f001";
    let r = push(
        &c,
        &token,
        vec![group(
            "g-keeper",
            vec![change(
                "users",
                keeper,
                0,
                merge(
                    meta(keeper, 0, ADMIN),
                    json!({ "username": "anbardar", "full_name": "انباردار", "role": "warehouse",
                            "password_hash": "$argon2id$v=19$m=1,t=1,p=1$c2FsdA$bbbb", "active": true,
                            "must_change_password": false }),
                ),
            )],
        )],
    )
    .await;
    assert_eq!(r["results"][0]["status"], json!("applied"));

    // The store keeper may create a part: `parts` needs `parts.edit`, which is
    // one of the warehouse role's defaults.
    let ok = push(&c, &token, vec![group("g-part", vec![change("parts", PART, 0, part_row("BRK-100"))])]).await;
    let mut as_keeper = part_row("BRK-200");
    as_keeper["id"] = json!("01a25ec4-0000-7000-8000-00000000f002");
    as_keeper["code"] = json!("PRT-D01-00002");
    as_keeper["updated_by"] = json!(keeper);
    assert_eq!(ok["results"][0]["status"], json!("applied"));
    let ok = push(
        &c,
        &token,
        vec![group("g-part2", vec![change("parts", "01a25ec4-0000-7000-8000-00000000f002", 0, as_keeper)])],
    )
    .await;
    assert_eq!(ok["results"][0]["status"], json!("applied"), "the warehouse role may edit parts: {ok}");

    // But he may not create an account: `users` needs `users.manage`, which he
    // does not have, however the row is labelled.
    let intruder = "01a25ec4-0000-7000-8000-00000000f003";
    let r = push(
        &c,
        &token,
        vec![group(
            "g-bad",
            vec![change(
                "users",
                intruder,
                0,
                merge(
                    meta(intruder, 0, keeper),
                    json!({ "username": "hacker", "full_name": "x", "role": "admin",
                            "password_hash": "$argon2id$v=19$m=1,t=1,p=1$c2FsdA$cccc", "active": true,
                            "must_change_password": false }),
                ),
            )],
        )],
    )
    .await;
    assert_eq!(r["results"][0]["status"], json!("rejected"));
    let n: i64 = c
        .query_one("select count(*)::bigint from stock.users where username = 'hacker'", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(n, 0);
}

/// The ledger cannot be rewritten, even by a direct database connection: a
/// mistake is corrected by posting the opposite movement.
#[tokio::test]
async fn the_ledger_is_append_only_in_the_database() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    seed(&c, &token).await;
    push(&c, &token, vec![group("g1", vec![change("parts", PART, 0, part_row("BRK-100"))])]).await;
    let mv = "01a25ec4-0000-7000-8000-00000000c101";
    push(
        &c,
        &token,
        vec![group(
            "g2",
            vec![
                change(
                    "stock_docs",
                    DOC,
                    0,
                    merge(
                        meta(DOC, 0, ADMIN),
                        json!({ "doc_no": "RCV-D01-00001", "kind": "receipt", "doc_date": "2026-12-02",
                                "to_location_id": WH }),
                    ),
                ),
                change(
                    "stock_movements",
                    mv,
                    0,
                    merge(
                        meta(mv, 0, ADMIN),
                        json!({ "doc_id": DOC, "part_id": PART, "location_id": WH, "qty_delta": 100, "unit_cost": 400, "seq": 0 }),
                    ),
                ),
            ],
        )],
    )
    .await;

    let err = c
        .execute("update stock.stock_movements set qty_delta = 1 where id::text = $1", &[&mv])
        .await
        .err()
        .expect("the ledger must refuse an update to a quantity");
    assert_eq!(err.code().map(|c| c.code()), Some("23514"));

    // A re-sent append-only row is the same row, not a conflict: a retry after
    // a dropped connection must not look like a disagreement.
    let again = push(
        &c,
        &token,
        vec![group(
            "g2-again",
            vec![change(
                "stock_movements",
                mv,
                0,
                merge(
                    meta(mv, 0, ADMIN),
                    json!({ "doc_id": DOC, "part_id": PART, "location_id": WH, "qty_delta": 100, "unit_cost": 400, "seq": 0 }),
                ),
            )],
        )],
    )
    .await;
    assert_eq!(again["results"][0]["status"], json!("applied"));
    let n: i64 = c.query_one("select count(*)::bigint from stock.stock_movements", &[]).await.unwrap().get(0);
    assert_eq!(n, 1, "a re-sent movement must not be written twice");
}

/// After a restore from an older backup the epoch changes, which is how every
/// device learns the server has forgotten changes it had already accepted.
#[tokio::test]
async fn marking_the_server_restored_changes_the_epoch() {
    let Some(c) = fresh().await else { return };
    let token = register(&c, "01a25ec4-0000-7000-8000-00000000b001", "Store-1").await["device_token"]
        .as_str()
        .unwrap()
        .to_string();
    let before = pull(&c, &token, 0).await["epoch"].as_str().unwrap().to_string();
    let after: String = c.query_one("select stock.mark_restored()", &[]).await.unwrap().get(0);
    assert_ne!(before, after);
    assert_eq!(pull(&c, &token, 0).await["epoch"], json!(after));
}

/// A client talking straight to the database must not be able to reach a
/// table: with row-level security on and no policy, and the grants revoked,
/// the functions are the only door.
#[tokio::test]
async fn client_roles_cannot_touch_the_tables() {
    let Some(c) = fresh().await else { return };

    for table in ["parts", "stock_movements", "users"] {
        let rls: bool = c
            .query_one(
                "select relrowsecurity from pg_class
                  where oid = ('stock.' || $1)::regclass",
                &[&table],
            )
            .await
            .unwrap()
            .get(0);
        assert!(rls, "row-level security is off for stock.{table}");

        let policies: i64 = c
            .query_one(
                "select count(*)::bigint from pg_policies where schemaname = 'stock' and tablename = $1",
                &[&table],
            )
            .await
            .unwrap()
            .get(0);
        assert_eq!(policies, 0, "stock.{table} has a policy; the functions are the only intended door");

        for role in ["anon", "authenticated"] {
            let allowed: bool = c
                .query_one(
                    "select has_table_privilege($1, 'stock.' || $2, 'SELECT')",
                    &[&role, &table],
                )
                .await
                .unwrap()
                .get(0);
            assert!(!allowed, "{role} can select from stock.{table}");
        }
    }

    // The four doors are open, and the helpers behind them are not.
    for (f, open) in [
        ("sync_health()", true),
        ("sync_register(jsonb)", true),
        ("sync_push(text, jsonb)", true),
        ("sync_pull(text, bigint, int)", true),
        ("apply_change(text, text, bigint, jsonb)", false),
        ("auth_device(text)", false),
        ("mark_restored()", false),
    ] {
        let granted: bool = c
            .query_one(&format!("select has_function_privilege('anon', 'stock.{f}', 'EXECUTE')"), &[])
            .await
            .unwrap_or_else(|e| panic!("checking stock.{f}: {e}"))
            .get(0);
        assert_eq!(granted, open, "stock.{f} execute-grant for anon should be {open}");
    }
}
