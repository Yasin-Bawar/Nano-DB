//! Customers.
//!
//! One list, shared by both applications: the parts counter sells to the same
//! people the motorcycle shop does, and two lists of one person would mean two
//! debts and two phone numbers.
//!
//! That is why the queries here are built per application. A customer's history
//! is invoices and tune-up visits in NANO Sales, and counter sales and account
//! balance in NANO Parts Manager — neither application has the other's tables,
//! so asking for them would fail on a missing table rather than return nothing.

use nano_shared::{Domain, Permission};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::writer::Writer;

/// Counts of the invoices a customer bought and the ones he owns today — the
/// two numbers the counter actually asks about.
const COUNTS_SQL: &str = "
  coalesce((SELECT count(*) FROM invoices i WHERE i.customer_id = c.id AND i.status = 'completed' AND i.deleted = 0), 0) AS invoice_count,
  coalesce((SELECT count(*) FROM invoices i WHERE i.current_owner_id = c.id AND i.status = 'completed' AND i.deleted = 0), 0) AS owned_count,
  (SELECT max(i.sale_date) FROM invoices i WHERE i.customer_id = c.id AND i.deleted = 0) AS last_invoice_date";

/// The same three questions on the parts side: how much he has bought over the
/// counter, when he last came, and what he still owes.
///
/// The balance repeats the arithmetic in `accounts::customer_balance` because
/// it has to be one expression inside a list query. The two are checked against
/// each other in `tests/accounting.rs`.
const STOCK_COUNTS_SQL: &str = "
  coalesce((SELECT count(*) FROM sales s WHERE s.customer_id = c.id AND s.deleted = 0), 0) AS sale_count,
  (SELECT max(s.sale_date) FROM sales s WHERE s.customer_id = c.id AND s.deleted = 0) AS last_sale_date,
  coalesce((SELECT sum(s.total - coalesce(s.paid, 0)) FROM sales s
            WHERE s.customer_id = c.id AND s.deleted = 0), 0)
  - coalesce((SELECT sum(CASE WHEN pm.direction = 'in' THEN pm.amount ELSE -pm.amount END)
              FROM payments pm WHERE pm.deleted = 0
                AND pm.party_kind = 'customer' AND pm.party_id = c.id), 0) AS balance";

const SEARCH_FILTER: &str = "c.deleted = 0 AND (c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\'
    OR coalesce(c.phone2,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.national_id,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(c.code,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.father_name,'') LIKE ?1 ESCAPE '\\')";

/// The same search, plus the cards on the machines he owns.
///
/// A customer is found by a card because the person at the counter has the
/// card in his hand and nothing else: no name spelled the way the shop spelled
/// it, often no telephone. The card belongs to a motorcycle, and a motorcycle
/// belongs to whoever has it now -- so the owner is searched, not only the
/// first buyer, or a machine that was sold on would bring up the wrong person.
///
/// Only where the build keeps invoices at all; the warehouse on its own has no
/// such table and asking would be an error rather than an empty answer.
const SEARCH_FILTER_WITH_CARDS: &str = "c.deleted = 0 AND (c.full_name LIKE ?1 ESCAPE '\\' OR c.phone LIKE ?1 ESCAPE '\\'
    OR coalesce(c.phone2,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.national_id,'') LIKE ?1 ESCAPE '\\'
    OR coalesce(c.code,'') LIKE ?1 ESCAPE '\\' OR coalesce(c.father_name,'') LIKE ?1 ESCAPE '\\'
    OR (?4 <> '' AND EXISTS (SELECT 1 FROM invoices i WHERE i.deleted = 0
        AND (i.current_owner_id = c.id OR i.customer_id = c.id)
        AND (upper(coalesce(i.nfc_uid,'')) LIKE ?4 ESCAPE '\\'
          OR upper(coalesce(i.nfc_uid2,'')) LIKE ?4 ESCAPE '\\'))))";

/// A scanned card arrives with whatever separators the reader's firmware uses,
/// and a clerk copying one off the back of a card adds their own spacing. The
/// stored number has none, so the typed one is stripped to match it.
fn card_pattern(q: &str) -> String {
    let uid = super::invoices::normalize_card_uid(q);
    // Three characters is where `invoices.lookup` starts too: fewer would make
    // every card in the shop a match.
    if uid.chars().count() < 3 {
        String::new()
    } else {
        format!("%{uid}%")
    }
}

/// Which filter this build can use, and the card pattern to go with it.
fn search_for(app: Domain, q: &str) -> (&'static str, String) {
    match app {
        Domain::Stock => (SEARCH_FILTER, String::new()),
        _ => (SEARCH_FILTER_WITH_CARDS, card_pattern(q)),
    }
}

/// What each application can say about a customer beyond the name and phone.
///
/// Nothing here is optional decoration: it is the figure the person at the
/// counter asks for before anything else — how many machines he bought, or how
/// much he owes.
fn counts_sql(app: Domain) -> std::borrow::Cow<'static, str> {
    match app {
        Domain::Stock => STOCK_COUNTS_SQL.into(),
        // Both lists. They name different columns -- machines bought on one
        // side, counter sales and what is owed on the other -- so a build
        // serving everything answers both questions in one query rather than
        // making the counter open a second screen.
        Domain::All => format!("{COUNTS_SQL},{STOCK_COUNTS_SQL}").into(),
        _ => COUNTS_SQL.into(),
    }
}

pub fn list(conn: &Connection, ctx: &Ctx, app: Domain, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    let a: ListParams = p(params)?;
    let counts = counts_sql(app);
    let (filter, card) = search_for(app, a.q_raw());
    let sql = format!(
        "SELECT c.id, c.code, c.full_name, c.father_name, c.grandfather_name, c.phone, c.phone2,
                c.national_id, c.province, c.address, c.shop_name, c.customer_kind, c.credit_limit,
                c.sync_state, c.created_at, {counts}
         FROM customers c WHERE {filter} ORDER BY c.full_name LIMIT ?2 OFFSET ?3"
    );
    // The warehouse on its own has no invoices table, so its filter names only
    // three parameters and must be given only three: a fourth is an error, not
    // a spare.
    let mut list_args: Vec<rusqlite::types::Value> = vec![a.q().into(), a.limit().into(), a.offset().into()];
    // The count has no limit or offset of its own, but SQLite counts parameters
    // up to the highest one named, so ?2 and ?3 still have to be filled when
    // the card at ?4 is there.
    let mut count_args: Vec<rusqlite::types::Value> = vec![a.q().into()];
    if filter == SEARCH_FILTER_WITH_CARDS {
        list_args.push(card.clone().into());
        count_args.extend([0.into(), 0.into(), card.into()]);
    }
    let rows = db::query_json(conn, &sql, &list_args, None)?;
    let total = db::scalar_i64(conn, &format!("SELECT count(*) FROM customers c WHERE {filter}"), &count_args)?;
    Ok(json!({ "rows": rows, "total": total }))
}

pub fn get(conn: &Connection, ctx: &Ctx, app: Domain, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersView)?;
    let IdParam { id } = p(params)?;
    let counts = counts_sql(app);
    let c = db::query_one(
        conn,
        &format!("SELECT c.*, {counts} FROM customers c WHERE c.id = ?1 AND c.deleted = 0"),
        &[id.clone().into()],
        nano_shared::entity("customers"),
    )?
    .ok_or_else(|| ApiError::not_found("مشتری پیدا نشد"))?;

    let idv: Vec<rusqlite::types::Value> = vec![id.clone().into()];
    let today = crate::util::today();
    let invoice_cols = "i.id, i.invoice_no, i.sale_date, i.amount, i.status, i.mc_brand, i.mc_model,
         i.mc_chassis_no, i.bat_brand, i.bat_serial,
         i.bat_warranty_end, i.free_service_end, i.customer_id, i.current_owner_id";

    // Two lists, because they answer different questions: what he ever bought,
    // and what he is standing in the shop with today.
    //
    // The domain test is not redundant with the permission: an administrator
    // holds every permission in both applications, so without it the warehouse
    // would ask for an `invoices` table it has no reason to have.
    let (bought, owned, previously_owned) = if app.has(Domain::Sales) && ctx.can(Permission::SalesView) {
        let bought = db::query_json(
            conn,
            &format!(
                "SELECT {invoice_cols} FROM invoices i WHERE i.customer_id = ?1 AND i.deleted = 0
                 ORDER BY i.sale_date DESC, i.created_at DESC"
            ),
            &idv,
            None,
        )?;
        let owned = db::query_json(
            conn,
            &format!(
                "SELECT {invoice_cols} FROM invoices i
                 WHERE i.current_owner_id = ?1 AND i.customer_id <> ?1 AND i.deleted = 0
                 ORDER BY i.sale_date DESC, i.created_at DESC"
            ),
            &idv,
            None,
        )?;
        // Machines that passed through his hands and have since moved on.
        let past = db::query_json(
            conn,
            &format!(
                "SELECT {invoice_cols} FROM invoices i
                 WHERE i.deleted = 0 AND i.customer_id <> ?1 AND i.current_owner_id <> ?1
                   AND EXISTS (SELECT 1 FROM ownership_transfers t WHERE t.invoice_id = i.id AND t.deleted = 0
                               AND (t.from_customer_id = ?1 OR t.to_customer_id = ?1))
                 ORDER BY i.sale_date DESC, i.created_at DESC"
            ),
            &idv,
            None,
        )?;
        (json!(bought), json!(owned), json!(past))
    } else {
        (json!([]), json!([]), json!([]))
    };

    let visits = if app.has(Domain::Sales) && ctx.can(Permission::ServiceView) {
        json!(db::query_json(
            conn,
            "SELECT v.id, v.visit_date, v.is_free, v.charge, v.work_done, v.invoice_id, i.invoice_no
             FROM free_service_visits v LEFT JOIN invoices i ON i.id = v.invoice_id
             WHERE v.customer_id = ?1 AND v.deleted = 0 ORDER BY v.visit_date DESC",
            &idv,
            None,
        )?)
    } else {
        json!([])
    };

    // What he has bought over the parts counter, and what he still owes on it.
    let (parts_sales, payments, balance) = if app.has(Domain::Stock) && ctx.can(Permission::PartsSalesView) {
        let sales = db::query_json(
            conn,
            "SELECT s.id, s.doc_no, s.sale_date, s.total, s.discount, s.paid, s.price_mode,
                    s.payment_method, s.total - coalesce(s.paid, 0) AS owed,
                    coalesce((SELECT count(*) FROM sale_items i
                              WHERE i.sale_id = s.id AND i.deleted = 0), 0) AS line_count
             FROM sales s WHERE s.customer_id = ?1 AND s.deleted = 0
             ORDER BY s.sale_date DESC, s.created_at DESC",
            &idv,
            None,
        )?;
        let payments = if ctx.can(Permission::PaymentsView) {
            db::query_json(
                conn,
                "SELECT id, doc_no, payment_date, direction, amount, method, note FROM payments
                 WHERE deleted = 0 AND party_kind = 'customer' AND party_id = ?1
                 ORDER BY payment_date DESC, created_at DESC",
                &idv,
                None,
            )?
        } else {
            Vec::new()
        };
        (json!(sales), json!(payments), json!(super::accounts::customer_balance(conn, &id)?))
    } else {
        (json!([]), json!([]), json!(0))
    };

    Ok(json!({
        "customer": c,
        "invoices_as_buyer": bought,
        "invoices_as_owner": owned,
        "invoices_previously_owned": previously_owned,
        "visits": visits,
        "parts_sales": parts_sales,
        "payments": payments,
        "balance": balance,
        "attachments": super::attachments::list_for(conn, "customers", &id)?,
        "today": today,
    }))
}

pub(crate) const FIELDS: &[&str] = &[
    "shop_name",
    "customer_kind",
    "credit_limit",
    "full_name",
    "father_name",
    "grandfather_name",
    "phone",
    "phone2",
    "national_id",
    "province",
    "address",
    "notes",
];

pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let input = row_param(&params)?;
    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let row = match input.get("id").and_then(Value::as_str) {
        Some(id) => {
            let r = w.update("customers", id, m)?;
            w.audit("customers.updated", "customers", id, json!({ "name": r["full_name"] }))?;
            r
        }
        None => {
            m.insert("code".into(), json!(next_doc_no(&tx, "C")?));
            let r = w.create("customers", m)?;
            w.audit("customers.created", "customers", r["id"].as_str().unwrap_or_default(), json!({ "name": r["full_name"] }))?;
            r
        }
    };
    tx.commit()?;
    Ok(Value::Object(row))
}

pub fn delete(conn: &Connection, ctx: &Ctx, app: Domain, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::CustomersEdit)?;
    let IdParam { id } = p(params)?;
    // Each application can only see its own half of the customer's history, so
    // each refuses on what it can see. The other half is protected by the same
    // check running there — and, because one list is shared, a customer with an
    // invoice can still be removed from the warehouse. That is why removal is a
    // soft delete which synchronizes: the sales side then refuses the push and
    // raises it as a conflict rather than losing the invoice's buyer.
    let refs = match app {
        Domain::Stock => db::scalar_i64(
            conn,
            "SELECT (SELECT count(*) FROM sales WHERE customer_id = ?1 AND deleted = 0)
                  + (SELECT count(*) FROM payments
                     WHERE party_kind = 'customer' AND party_id = ?1 AND deleted = 0)",
            &[id.clone().into()],
        )?,
        // A build serving everything has to ask both halves. Falling through to
        // the invoice check alone would let a customer who owes money on a
        // counter sale be deleted, because the tables that record it are right
        // there in the same database -- the comment above only holds while the
        // two halves are separate applications that cannot see each other.
        Domain::All => db::scalar_i64(
            conn,
            "SELECT (SELECT count(*) FROM invoices WHERE customer_id = ?1 OR current_owner_id = ?1)
                  + (SELECT count(*) FROM ownership_transfers WHERE from_customer_id = ?1 OR to_customer_id = ?1)
                  + (SELECT count(*) FROM free_service_visits WHERE customer_id = ?1)
                  + (SELECT count(*) FROM sales WHERE customer_id = ?1 AND deleted = 0)
                  + (SELECT count(*) FROM payments
                     WHERE party_kind = 'customer' AND party_id = ?1 AND deleted = 0)",
            &[id.clone().into()],
        )?,
        _ => db::scalar_i64(
            conn,
            "SELECT (SELECT count(*) FROM invoices WHERE customer_id = ?1 OR current_owner_id = ?1)
                  + (SELECT count(*) FROM ownership_transfers WHERE from_customer_id = ?1 OR to_customer_id = ?1)
                  + (SELECT count(*) FROM free_service_visits WHERE customer_id = ?1)",
            &[id.clone().into()],
        )?,
    };
    if refs > 0 {
        return Err(ApiError::business("این مشتری در فاکتور یا سابقه مراجعه ثبت است و حذف نمی‌شود"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    // The customer's photo and tazkira scan go with him.
    for a in super::attachments::list_for(&tx, "customers", &id)? {
        if let Some(aid) = a["id"].as_str() {
            w.soft_delete("attachments", aid)?;
        }
    }
    w.soft_delete("customers", &id)?;
    w.audit("customers.deleted", "customers", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}
