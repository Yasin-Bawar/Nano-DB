//! Customers, two prices, credit, expenses and real profit.
//!
//! The rules these tests hold:
//!
//! * A part has a retail price and a wholesale one, and which is charged comes
//!   from the customer rather than from the clerk remembering.
//! * Money owed belongs to a named customer, always. An unpaid sale with no
//!   customer is refused.
//! * A balance is the sum of the sales and the payments, never a stored
//!   figure — and the two places that compute it agree.
//! * A payment is undone by its opposite, never by editing or deleting.
//! * Real profit is takings less the cost of the goods less what the shop cost
//!   to run, and a part with no purchase price is **named**, not valued at zero.

mod common;

use serde_json::json;

struct Shop {
    app: common::TestApp,
    shop_loc: String,
    clerk: String,
}

impl Shop {
    fn new() -> Self {
        let app = common::TestApp::warehouse();
        let locations = app.call("locations.list", json!({}));
        let shop_loc = locations
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["kind"] == json!("shop"))
            .and_then(|l| l["id"].as_str())
            .expect("no shop")
            .to_string();
        // The counter clerk: sells and takes money, moves no warehouse stock
        // and sees no margins.
        app.call(
            "users.save",
            json!({ "username": "forosh", "full_name": "فروشنده", "role": "counter", "password": "sell1234" }),
        );
        let clerk = common::login(&app.api, "forosh", "sell1234");
        Shop { app, shop_loc, clerk }
    }

    /// A part with both prices, stocked in the shop.
    fn part(&self, sku: &str, name: &str, retail: i64, wholesale: Option<i64>, qty: i64, cost: i64) -> String {
        let id = self.app.call(
            "parts.save",
            json!({ "row": {
                "sku": sku, "name_fa": name, "pack_qty": 1, "purpose": "shop",
                "sale_price": retail, "wholesale_price": wholesale,
            }}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string();
        if qty > 0 {
            self.app.call(
                "stock.receive",
                json!({ "to_location_id": self.shop_loc,
                        "lines": [{ "part_id": id, "qty": qty, "unit_cost": cost }] }),
            );
        }
        id
    }

    fn customer(&self, name: &str, kind: &str, credit_limit: i64) -> String {
        self.app.call(
            "customers.save",
            json!({ "row": { "full_name": name, "phone": "0700123456",
                             "customer_kind": kind, "credit_limit": credit_limit } }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn balance(&self, customer: &str) -> i64 {
        self.app.call("accounts.customer", json!({ "id": customer }))["balance"].as_i64().unwrap()
    }
}

// ------------------------------------------------------------ two prices

/// One part, two prices. A repair shop buying in quantity is charged the
/// wholesale figure without the clerk having to remember which customer is
/// which — the customer's own kind decides it.
#[test]
fn the_customers_kind_decides_which_price_is_charged() {
    let s = Shop::new();
    let pad = s.part("BRK-1", "لنت ترمز", 600, Some(450), 100, 300);
    let walk_in = s.customer("کریم", "retail", 0);
    let dealer = s.customer("دکان احمد", "wholesale", 0);

    let retail = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": walk_in, "lines": [{ "part_id": pad, "qty": 2 }] }),
    );
    assert_eq!(retail["sale"]["total"], json!(1200), "a walk-in pays the retail price");
    assert_eq!(retail["sale"]["price_mode"], json!("retail"));

    let trade = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "lines": [{ "part_id": pad, "qty": 2 }] }),
    );
    assert_eq!(trade["sale"]["total"], json!(900), "a dealer pays the wholesale price");
    assert_eq!(trade["sale"]["price_mode"], json!("wholesale"));
}

/// Most parts are sold at one price. A part with no wholesale figure falls
/// back to the retail one rather than refusing the sale, so the second price
/// only has to be typed for the parts that need it.
#[test]
fn a_part_without_a_wholesale_price_falls_back_to_retail() {
    let s = Shop::new();
    let cable = s.part("CBL-1", "تار گاز", 200, None, 50, 120);
    let dealer = s.customer("دکان محمود", "wholesale", 0);

    let sale = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "lines": [{ "part_id": cable, "qty": 3 }] }),
    );
    assert_eq!(sale["sale"]["total"], json!(600));
    assert_eq!(sale["sale"]["price_mode"], json!("wholesale"), "the mode is still recorded");
}

/// The clerk may still override: the owner says yes to a trade price for a
/// walk-in, and the figure typed on the line wins over both catalog prices.
#[test]
fn an_explicit_price_beats_the_catalog() {
    let s = Shop::new();
    let pad = s.part("BRK-2", "لنت", 600, Some(450), 20, 300);
    let sale = s.app.call(
        "parts_sales.create",
        json!({ "price_mode": "wholesale", "lines": [{ "part_id": pad, "qty": 1, "unit_price": 500 }] }),
    );
    assert_eq!(sale["sale"]["total"], json!(500));
}

// --------------------------------------------------------------- credit

/// A debt has to belong to somebody. Without this the shop ends up with a
/// list of money owed and no way to ask anyone for it.
#[test]
fn an_unpaid_sale_demands_a_customer() {
    let s = Shop::new();
    let pad = s.part("BRK-3", "لنت", 600, None, 10, 300);

    let err = s
        .app
        .call_err("parts_sales.create", json!({ "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 1 }] }));
    assert_eq!(err.code, "BUSINESS_RULE");
    assert!(err.message.contains("نسیه"), "{}", err.message);

    // Part payment is the same rule: 600 owed on a 1000 sale is still a debt.
    let err = s.app.call_err(
        "parts_sales.create",
        json!({ "paid": 400, "lines": [{ "part_id": pad, "qty": 2 }] }),
    );
    assert_eq!(err.code, "BUSINESS_RULE");
}

/// What was taken at the till can be none of the total or all of it, never
/// more: an impossible `paid` would make the customer's statement impossible.
#[test]
fn more_cannot_be_taken_than_the_sale_came_to() {
    let s = Shop::new();
    let pad = s.part("BRK-4", "لنت", 600, None, 10, 300);
    let err = s.app.call_err(
        "parts_sales.create",
        json!({ "paid": 1000, "lines": [{ "part_id": pad, "qty": 1 }] }),
    );
    assert_eq!(err.code, "VALIDATION");
    assert_eq!(err.field.as_deref(), Some("paid"));
}

/// A credit sale, a part payment, then the rest: the balance is the sum of
/// what was billed and what was taken, and it reaches zero exactly.
#[test]
fn a_balance_is_the_sum_of_the_sales_and_the_payments() {
    let s = Shop::new();
    let pad = s.part("BRK-5", "لنت", 600, None, 100, 300);
    let dealer = s.customer("دکان نور", "retail", 100_000);

    s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 10 }] }),
    );
    assert_eq!(s.balance(&dealer), 6000, "nothing was taken, so all of it is owed");

    s.app.call(
        "payments.create",
        json!({ "direction": "in", "party_kind": "customer", "party_id": dealer, "amount": 2500 }),
    );
    assert_eq!(s.balance(&dealer), 3500);

    let last = s.app.call(
        "payments.create",
        json!({ "direction": "in", "party_kind": "customer", "party_id": dealer, "amount": 3500 }),
    );
    assert_eq!(last["balance"], json!(0), "the form is told the balance after the payment");
    assert_eq!(s.balance(&dealer), 0);
}

/// The customer list and the statement compute the balance in two different
/// queries. They must agree, or the figure a person sees depends on which
/// screen they opened.
#[test]
fn the_list_and_the_statement_agree_on_the_balance() {
    let s = Shop::new();
    let pad = s.part("BRK-6", "لنت", 600, None, 100, 300);
    let dealer = s.customer("دکان سلیم", "retail", 50_000);
    s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "paid": 1000, "lines": [{ "part_id": pad, "qty": 5 }] }),
    );
    s.app.call(
        "payments.create",
        json!({ "direction": "in", "party_kind": "customer", "party_id": dealer, "amount": 800 }),
    );

    let listed = s.app.call("customers.list", json!({ "q": "سلیم" }))["rows"][0]["balance"].as_i64().unwrap();
    assert_eq!(listed, s.balance(&dealer));
    assert_eq!(listed, 3000 - 1000 - 800);

    // And the report the owner reads from.
    let owed = s.app.call("accounts.receivables", json!({}))["total"].as_i64().unwrap();
    assert_eq!(owed, listed);
}

/// Past the credit the owner allowed, the sale still goes through — a customer
/// at the counter cannot wait for a decision — but the screen is told, so the
/// clerk knows to ask.
#[test]
fn going_over_the_credit_limit_warns_rather_than_refuses() {
    let s = Shop::new();
    let pad = s.part("BRK-7", "لنت", 600, None, 100, 300);
    let dealer = s.customer("دکان قاسم", "retail", 1000);

    let ok = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 1 }] }),
    );
    assert_eq!(ok["over_credit_limit"], json!(false));
    assert_eq!(ok["customer_owes"], json!(600));

    let over = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 2 }] }),
    );
    assert_eq!(over["over_credit_limit"], json!(true), "1800 owed against a 1000 limit");
    assert_eq!(over["customer_owes"], json!(1800));
}

// ------------------------------------------------------------- payments

/// A payment entered by mistake is undone by its opposite, so both rows stay
/// in the record: a receipt already in a customer's hand still matches
/// something in the system.
#[test]
fn a_payment_is_undone_by_its_opposite_not_by_deleting_it() {
    let s = Shop::new();
    let pad = s.part("BRK-8", "لنت", 600, None, 100, 300);
    let dealer = s.customer("دکان وحید", "retail", 50_000);
    s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 5 }] }),
    );
    let payment = s.app.call(
        "payments.create",
        json!({ "direction": "in", "party_kind": "customer", "party_id": dealer, "amount": 3000 }),
    )["payment"]
        .clone();
    assert_eq!(s.balance(&dealer), 0);

    let id = payment["id"].as_str().unwrap();
    // A reason is required: a reversal with no explanation is indistinguishable
    // from a second mistake.
    let err = s.app.call_err("payments.reverse", json!({ "id": id }));
    assert_eq!(err.code, "VALIDATION");

    s.app.call("payments.reverse", json!({ "id": id, "note": "اشتباه ثبت شده بود" }));
    assert_eq!(s.balance(&dealer), 3000, "the debt is back");

    // The original is still there, beside its reversal.
    let rows = s.app.call("payments.list", json!({ "party_id": dealer }))["rows"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert!(
        rows.as_array().unwrap().iter().any(|r| r["id"] == json!(id) && r["reversed"] == json!(true)),
        "the original must survive, marked as reversed"
    );

    let err = s.app.call_err("payments.reverse", json!({ "id": id, "note": "دوباره" }));
    assert_eq!(err.code, "BUSINESS_RULE", "reversing twice would restore the original amount");
}

/// A payment against one document must belong to that document's party, or the
/// payment lands on one account and the sale on another and neither statement
/// adds up.
#[test]
fn a_payment_cannot_be_filed_against_another_customers_sale() {
    let s = Shop::new();
    let pad = s.part("BRK-9", "لنت", 600, None, 100, 300);
    let a = s.customer("مشتری الف", "retail", 50_000);
    let b = s.customer("مشتری ب", "retail", 50_000);
    let sale = s.app.call(
        "parts_sales.create",
        json!({ "customer_id": a, "payment_method": "credit", "lines": [{ "part_id": pad, "qty": 1 }] }),
    )["sale"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let err = s.app.call_err(
        "payments.create",
        json!({ "direction": "in", "party_kind": "customer", "party_id": b,
                "amount": 600, "ref_entity": "sales", "ref_id": sale }),
    );
    assert_eq!(err.code, "VALIDATION");
    assert_eq!(err.field.as_deref(), Some("ref_id"));
}

// ------------------------------------------------------------- the owner

/// What the business owes a supplier comes from what **arrived**, not from
/// what was ordered: a purchase order is an intention, goods on the shelf are
/// a debt.
#[test]
fn a_supplier_is_owed_for_what_arrived_not_what_was_ordered() {
    let s = Shop::new();
    let pad = s.part("BRK-10", "لنت", 600, None, 0, 0);
    let supplier = s.app.call("suppliers.save", json!({ "row": { "name": "تجارتی نور" } }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let purchase = s.app.call(
        "purchases.save",
        json!({ "supplier_id": supplier, "items": [{ "part_id": pad, "qty_ordered": 100, "unit_cost": 300 }] }),
    );
    let pid = purchase["id"].as_str().unwrap().to_string();

    let owed = |app: &common::TestApp| -> i64 {
        app.call("accounts.supplier", json!({ "id": supplier }))["balance"].as_i64().unwrap()
    };
    assert_eq!(owed(&s.app), 0, "ordering owes nothing");

    // Half the order arrives.
    s.app.call("purchases.receive", json!({ "purchase_id": pid, "lines": [{ "part_id": pad, "qty": 50 }] }));
    assert_eq!(owed(&s.app), 15_000, "only what came is a debt");

    s.app.call(
        "payments.create",
        json!({ "direction": "out", "party_kind": "supplier", "party_id": supplier, "amount": 10_000 }),
    );
    assert_eq!(owed(&s.app), 5_000);

    let payable = s.app.call("accounts.payables", json!({}))["total"].as_i64().unwrap();
    assert_eq!(payable, 5_000, "the report agrees with the statement");
}

/// Real profit is takings, less the cost of the goods sold, less what the shop
/// cost to run. Not the margin on a price list.
#[test]
fn real_profit_subtracts_the_cost_of_goods_and_the_expenses() {
    let s = Shop::new();
    let pad = s.part("BRK-11", "لنت", 600, None, 100, 300);
    s.app.call("parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 10 }] }));
    s.app.call("expenses.save", json!({ "category": "rent", "amount": 1500, "paid_to": "صاحب دکان" }));

    let p = s.app.call("accounting.profit", json!({}));
    assert_eq!(p["revenue"], json!(6000));
    assert_eq!(p["cost_of_goods"], json!(3000), "ten pads bought at 300");
    assert_eq!(p["gross_profit"], json!(3000));
    assert_eq!(p["expenses"], json!(1500));
    assert_eq!(p["net_profit"], json!(1500));
    assert!(p["unpriced_parts"].as_array().unwrap().is_empty());
}

/// A part whose purchase price was never recorded is **named**, not treated as
/// free stock. A profit figure that quietly counts free goods is worse than
/// one that says what it is missing.
#[test]
fn a_part_with_no_purchase_price_is_reported_not_valued_at_zero() {
    let s = Shop::new();
    // Received with no cost: the store keeper booked in a box of unknown price.
    let mystery = s.part("MYS-1", "پرزه بی‌قیمت", 500, None, 0, 0);
    s.app.call(
        "stock.receive",
        json!({ "to_location_id": s.shop_loc, "lines": [{ "part_id": mystery, "qty": 10 }] }),
    );
    s.app.call("parts_sales.create", json!({ "lines": [{ "part_id": mystery, "qty": 4 }] }));

    let p = s.app.call("accounting.profit", json!({}));
    assert_eq!(p["revenue"], json!(2000));
    assert_eq!(p["cost_of_goods"], json!(0));
    let named = p["unpriced_parts"].as_array().unwrap();
    assert_eq!(named.len(), 1, "the part must be named, not silently costed at zero");
    assert_eq!(named[0]["sku"], json!("MYS-1"));
    assert_eq!(named[0]["qty"], json!(4));
}

/// The day's figures the owner reads at closing time, including what the till
/// should hold.
#[test]
fn the_daily_report_adds_up_the_till() {
    let s = Shop::new();
    let pad = s.part("BRK-12", "لنت", 600, None, 100, 300);
    let dealer = s.customer("دکان روز", "retail", 50_000);

    // One cash sale, one half paid.
    s.app.call("parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 5 }] }));
    s.app.call(
        "parts_sales.create",
        json!({ "customer_id": dealer, "paid": 1000, "lines": [{ "part_id": pad, "qty": 5 }] }),
    );
    s.app.call("expenses.save", json!({ "category": "transport", "amount": 500 }));

    let d = s.app.call("accounting.daily", json!({}));
    assert_eq!(d["sales"]["revenue"], json!(6000));
    assert_eq!(d["sales"]["collected"], json!(4000), "3000 cash plus 1000 on account");
    assert_eq!(d["sales"]["on_credit"], json!(2000));
    assert_eq!(d["cash_in"], json!(4000));
    assert_eq!(d["cash_out"], json!(500));
    assert_eq!(d["cash_net"], json!(3500));
    assert_eq!(d["cost_of_goods"], json!(3000));
    assert_eq!(d["net_profit"], json!(2500), "6000 takings − 3000 goods − 500 expenses");
}

// -------------------------------------------------------- who sees what

/// The counter clerk sells and takes money. He does not move warehouse stock,
/// buy, or see what the shop earns on a part.
#[test]
fn the_counter_clerk_cannot_reach_the_margins_or_the_warehouse() {
    let s = Shop::new();
    let pad = s.part("BRK-13", "لنت", 600, None, 100, 300);

    // What he is for.
    s.app.call_as(&s.clerk, "parts_sales.create", json!({ "lines": [{ "part_id": pad, "qty": 1 }] })).unwrap();
    s.app.call_as(&s.clerk, "customers.list", json!({})).unwrap();

    for method in ["accounting.profit", "accounts.receivables", "accounts.payables", "expenses.list"] {
        let err = s.app.call_as(&s.clerk, method, json!({})).unwrap_err();
        assert_eq!(err.code, "FORBIDDEN", "{method} must be the owner's");
    }
    let err = s
        .app
        .call_as(&s.clerk, "stock.receive", json!({ "lines": [{ "part_id": pad, "qty": 1 }] }))
        .unwrap_err();
    assert_eq!(err.code, "FORBIDDEN");
}

// --------------------------------------------------------------- labels

/// Every part can be given a printable QR label, carrying the number the
/// scanner looks the part up by. Nothing is stored: the code is built from the
/// part's number each time, so a renumbered part cannot keep a stale label.
#[test]
fn a_part_can_be_given_a_printable_qr_label() {
    let s = Shop::new();
    let pad = s.part("BRK-14", "لنت ترمز", 600, None, 10, 300);
    let out = s.app.call("parts.labels", json!({ "id": pad }));
    let row = &out["rows"][0];

    assert_eq!(row["qr_text"], json!("BRK-14"), "the code carries the part number");
    let svg = row["qr_svg"].as_str().unwrap();
    assert!(svg.starts_with("<svg"), "the label must be an inlinable fragment");
    assert!(!svg.contains("<?xml"));

    // And the number it carries is the one `parts.lookup` finds, so the same
    // scan works at the counter, on the receiving bench and in a count.
    let found = s.app.call("parts.lookup", json!({ "q": row["qr_text"] }));
    assert_eq!(found["part"]["id"], json!(pad));
}

/// The motorcycle models a part fits, offered from the spellings already used
/// so one model does not become three the search cannot find together.
#[test]
fn compatible_models_can_be_searched_and_are_offered_back() {
    let s = Shop::new();
    for (sku, models) in [("P-1", "City X، City 2000"), ("P-2", "City X"), ("P-3", "Rider 90")] {
        s.app.call(
            "parts.save",
            json!({ "row": { "sku": sku, "name_fa": sku, "pack_qty": 1, "purpose": "shop",
                             "compatible_models": models } }),
        );
    }

    let fits = s.app.call("parts.list", json!({ "model": "City X" }))["rows"].clone();
    assert_eq!(fits.as_array().unwrap().len(), 2, "two parts fit the City X");

    let models = s.app.call("parts.models", json!({}));
    let names: Vec<&str> = models.as_array().unwrap().iter().filter_map(|m| m["name"].as_str()).collect();
    assert!(names.contains(&"City X"), "{names:?}");
    assert!(names.contains(&"City 2000"), "{names:?}");
    assert!(names.contains(&"Rider 90"), "{names:?}");
    // The most-used model first, so the suggestion list starts with the
    // spelling most likely to be meant.
    assert_eq!(models[0]["name"], json!("City X"));
    assert_eq!(models[0]["parts"], json!(2));
}
