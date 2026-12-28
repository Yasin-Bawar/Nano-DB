//! Registry of every synchronizable entity and its columns.
//!
//! The registry drives generic SQL generation on the desktop (SQLite) and on
//! the server (PostgreSQL), and the conversion between database rows and the
//! JSON documents exchanged by the sync protocol.

/// Logical column type. Maps to SQLite and PostgreSQL storage types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColKind {
    /// UTF-8 text.
    Text,
    /// 64-bit integer (money is stored as whole Afghani).
    Int,
    /// Boolean (SQLite: INTEGER 0/1, PostgreSQL: boolean).
    Bool,
    /// Calendar date `YYYY-MM-DD` (Gregorian, displayed as Solar Hijri).
    Date,
    /// RFC 3339 UTC timestamp.
    Timestamp,
    /// Floating point (battery voltage/capacity).
    Real,
}

#[derive(Debug, Clone, Copy)]
pub struct Col {
    pub name: &'static str,
    pub kind: ColKind,
}

/// Which application an entity belongs to.
///
/// One registry serves both NANO applications. `Shared` entities exist in every
/// application; the others belong to exactly one. An application creates and
/// synchronizes only its own domain, so the warehouse app never carries invoice
/// tables and NANO Sales never carries the stock ledger — even though both read
/// the same registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    /// Present in every application: accounts, settings, attachments, audit log.
    Shared,
    /// NANO Sales: customers and invoices.
    Sales,
    /// NANO Parts Manager: the parts catalog and the stock ledger.
    Stock,
    /// One application serving every domain: the shop and the warehouse in a
    /// single window.
    ///
    /// This is a value an *application* is opened with, never an entity's own
    /// domain -- no row in `ENTITIES` is `All`, because every entity belongs to
    /// a real part of the business. It exists so that one build can carry the
    /// invoice tables and the stock ledger at once.
    All,
}

impl Domain {
    /// Whether an entity of this domain belongs in an application serving `app`.
    pub fn belongs_to(self, app: Domain) -> bool {
        app == Domain::All || self == Domain::Shared || self == app
    }

    /// Whether an application serving `self` has `feature`'s screens and tables.
    ///
    /// The mirror of [`belongs_to`](Self::belongs_to), written from the
    /// application's side so a caller asking "does this build do sales?" reads
    /// as `app.has(Domain::Sales)` rather than inside out.
    pub fn has(self, feature: Domain) -> bool {
        feature.belongs_to(self)
    }
}

const fn c(name: &'static str, kind: ColKind) -> Col {
    Col { name, kind }
}

use ColKind::*;

/// Columns present on every synchronized table.
pub const META_COLUMNS: &[Col] = &[
    c("id", Text),
    c("version", Int),
    c("created_at", Timestamp),
    c("updated_at", Timestamp),
    c("created_by", Text),
    c("updated_by", Text),
    c("origin_device", Text),
    c("deleted", Bool),
];

#[derive(Debug)]
pub struct EntityDef {
    /// Wire name of the entity (also the table name).
    pub name: &'static str,
    /// Business columns (metadata columns are added automatically).
    pub columns: &'static [Col],
    /// Append-only entities can never be updated after creation.
    pub insert_only: bool,
    /// Permission required to create/update rows of this entity.
    pub write_permission: crate::Permission,
    /// Which application owns this entity.
    pub domain: Domain,
}

impl EntityDef {
    pub fn table(&self) -> &'static str {
        self.name
    }

    /// All columns: metadata first, then business columns.
    pub fn all_columns(&self) -> impl Iterator<Item = &'static Col> + '_ {
        META_COLUMNS.iter().chain(self.columns.iter())
    }

    pub fn column(&self, name: &str) -> Option<&'static Col> {
        self.all_columns().find(|c| c.name == name)
    }
}

use crate::Permission as P;

pub const ENTITIES: &[EntityDef] = &[
    EntityDef {
        name: "users",
        columns: &[
            c("username", Text),
            c("full_name", Text),
            c("phone", Text),
            c("role", Text),
            c("permissions", Text),
            c("password_hash", Text),
            c("active", Bool),
            c("must_change_password", Bool),
        ],
        insert_only: false,
        write_permission: P::UsersManage,
        domain: Domain::Shared,
    },
    EntityDef {
        name: "settings",
        columns: &[c("value", Text)],
        insert_only: false,
        write_permission: P::SettingsManage,
        domain: Domain::Shared,
    },
    EntityDef {
        name: "customers",
        columns: &[
            c("code", Text),
            c("full_name", Text),
            c("father_name", Text),
            c("grandfather_name", Text),
            c("phone", Text),
            c("phone2", Text),
            c("national_id", Text),
            c("province", Text),
            c("address", Text),
            c("notes", Text),
            // The parts counter sells to repair shops and resellers as well as
            // to walk-in customers, so a trading name sits beside the person's
            // own name.
            c("shop_name", Text),
            // `retail` or `wholesale`; decides which of a part's two prices is
            // offered by default. See `models::CUSTOMER_KINDS`.
            c("customer_kind", Text),
            // How much credit this customer may run up, in whole Afghani. 0
            // means cash only; the sale screen warns past the limit rather
            // than refusing, because the owner may still say yes.
            c("credit_limit", Int),
        ],
        insert_only: false,
        write_permission: P::CustomersEdit,
        domain: Domain::Shared,
    },
    // One row is one complete invoice: the buyer, the electric motorcycle, its
    // battery, the money taken, and the warranty and free-service windows. The
    // goods are typed onto the invoice, not picked from stock.
    EntityDef {
        name: "invoices",
        columns: &[
            c("invoice_no", Text),
            // The original buyer. Never changes: this is the historical record.
            c("customer_id", Text),
            // Who owns the motorcycle now. Moves with every ownership transfer.
            c("current_owner_id", Text),
            c("sale_date", Date),
            // What was taken, in each currency, plus the rate that links them.
            // Afghani are whole; dollars and the rate are not.
            c("amount", Int),
            c("amount_usd", Real),
            c("exchange_rate", Real),
            c("status", Text),
            c("void_reason", Text),
            c("seller_id", Text),
            c("notes", Text),
            // The electric motorcycle.
            c("mc_brand", Text),
            c("mc_model", Text),
            c("mc_color", Text),
            c("mc_chassis_no", Text),
            c("mc_motor_no", Text),
            c("mc_motor_power_w", Int),
            // The card tied to the handlebars. Scanned at the counter to pull
            // this factor up, so what is stored is the card's own uid --
            // nothing is written to the card, which means a shop can use any
            // blank card it already has.
            c("nfc_uid", Text),
            // A second card, because a motorcycle is sold with two: one stays
            // on the machine and one goes in the owner's pocket. They are
            // different cards with different numbers and both must find this
            // same factor.
            c("nfc_uid2", Text),
            c("mc_notes", Text),
            // The battery sold with it.
            c("bat_brand", Text),
            c("bat_model", Text),
            c("bat_serial", Text),
            c("bat_chemistry", Text),
            c("bat_voltage", Real),
            c("bat_capacity_ah", Real),
            c("bat_count", Int),
            c("bat_warranty_months", Int),
            c("bat_warranty_end", Date),
            c("bat_notes", Text),
            // Free tune-ups (آچارکشی): a fixed number of visits inside a window.
            c("free_service_months", Int),
            c("free_service_visits", Int),
            c("free_service_end", Date),
        ],
        insert_only: false,
        write_permission: P::SalesCreate,
        domain: Domain::Sales,
    },
    // The owner chain of a motorcycle, oldest first. Append-only: an invoice
    // keeps every hand the machine passed through.
    EntityDef {
        name: "ownership_transfers",
        columns: &[
            c("invoice_id", Text),
            c("from_customer_id", Text),
            c("to_customer_id", Text),
            c("transfer_date", Date),
            c("note", Text),
        ],
        insert_only: true,
        write_permission: P::SalesCreate,
        domain: Domain::Sales,
    },
    // Every آچارکشی visit against an invoice, free or paid.
    EntityDef {
        name: "free_service_visits",
        columns: &[
            c("invoice_id", Text),
            c("customer_id", Text),
            c("visit_date", Date),
            c("work_done", Text),
            c("is_free", Bool),
            c("charge", Int),
            c("technician", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permission: P::ServiceEdit,
        domain: Domain::Sales,
    },
    // Images: the customer photo taken at the counter, his tazkira, the scan of
    // the signed paper invoice, and later his fingerprint. Stored as base64 in
    // the encrypted database so that backups and sync carry them.
    EntityDef {
        name: "attachments",
        columns: &[
            c("owner_entity", Text),
            c("owner_id", Text),
            c("kind", Text),
            c("mime", Text),
            c("data", Text),
            c("bytes", Int),
            c("width", Int),
            c("height", Int),
            c("note", Text),
        ],
        insert_only: false,
        write_permission: P::CustomersEdit,
        domain: Domain::Shared,
    },
    // A machine left at the shop to be mended. One row per visit, whether it is
    // a battery or a whole motorcycle; `kind` says which, and only the columns
    // of that kind are filled in. The chassis number is recorded either way,
    // because that is how the shop recognises the customer's machine again.
    EntityDef {
        name: "repair_jobs",
        columns: &[
            c("job_no", Text),
            c("kind", Text),
            // Either a customer already on file, or just the name the person
            // gave at the counter. One of the two is always present.
            c("customer_id", Text),
            c("customer_name", Text),
            c("customer_phone", Text),
            c("mc_chassis_no", Text),
            c("mc_brand", Text),
            c("mc_model", Text),
            c("mc_color", Text),
            c("mc_motor_no", Text),
            c("bat_brand", Text),
            c("bat_model", Text),
            c("bat_serial", Text),
            c("bat_chemistry", Text),
            c("bat_voltage", Real),
            c("bat_capacity_ah", Real),
            c("bat_count", Int),
            c("received_date", Date),
            c("status", Text),
            c("work_done", Text),
            c("charge", Int),
            c("technician", Text),
            c("fixed_date", Date),
            c("delivered_date", Date),
            c("notes", Text),
        ],
        insert_only: false,
        write_permission: P::RepairsEdit,
        domain: Domain::Sales,
    },
    // What the customer said is wrong with it. Several per job, each ticked off
    // on its own as the repair team works through them.
    EntityDef {
        name: "repair_problems",
        columns: &[
            c("job_id", Text),
            c("title", Text),
            c("detail", Text),
            c("is_fixed", Bool),
            c("fixed_date", Date),
            c("fixed_note", Text),
        ],
        insert_only: false,
        write_permission: P::RepairsEdit,
        domain: Domain::Sales,
    },
    // ---------------------------------------------------------------- NANO
    // Parts Manager. The catalog first, then the places stock can sit.
    EntityDef {
        name: "categories",
        columns: &[c("name_fa", Text), c("name_en", Text), c("active", Bool)],
        insert_only: false,
        write_permission: P::PartsEdit,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "brands",
        columns: &[c("name", Text), c("active", Bool)],
        insert_only: false,
        write_permission: P::PartsEdit,
        domain: Domain::Stock,
    },
    // Where stock can sit. One warehouse and one shop are created at set-up;
    // the architecture carries more from the start so a second store house
    // needs no schema change. Only an administrator may add one — the store
    // keeper must not be able to invent a place for stock to disappear into.
    EntityDef {
        name: "locations",
        columns: &[c("code", Text), c("name", Text), c("kind", Text), c("active", Bool)],
        insert_only: false,
        write_permission: P::SettingsManage,
        domain: Domain::Stock,
    },
    // One spare part. Deliberately carries no quantity: the balance is the sum
    // of `stock_movements`, so there is no number here for a screen to
    // overwrite without leaving a trace.
    EntityDef {
        name: "parts",
        columns: &[
            // Internal number, `PRT-D01-00042`. Issued by this computer.
            c("code", Text),
            // What this row is. The motorcycles arrive from China in pieces
            // and are assembled here, so a finished motorcycle is stock the
            // store house holds just like a part is — one catalog, so
            // dispatching, counting and valuation work for both without a
            // second ledger. `part` or `motorcycle`; see `models::ITEM_KINDS`.
            c("item_kind", Text),
            // What the part is for: `assembly` (goes into a motorcycle being
            // built), `shop` (sold to a customer or used in a repair), or
            // `both`. The two parts screens are two views of this one column,
            // so a part that serves both purposes exists once and keeps one
            // barcode and one stock figure.
            c("purpose", Text),
            // The supplier's or manufacturer's part number. Unique.
            c("sku", Text),
            c("name_fa", Text),
            c("name_en", Text),
            // The barcode printed on the piece, if it has one. Unique.
            // Further barcodes (a pack, a relabelled box) go in `part_barcodes`.
            c("barcode", Text),
            c("category_id", Text),
            c("brand_id", Text),
            // Which motorcycles and scooters the part fits, as free text:
            // the shop thinks in model names, not in a model table.
            c("compatible_models", Text),
            c("description", Text),
            // `piece`, `pack`, `set`, … see `models::PART_UNITS`.
            c("unit", Text),
            // How many pieces are in one pack, for parts bought by the pack
            // and handed out by the piece. 1 when the two are the same.
            c("pack_qty", Int),
            // Below this the part is reported as low. 0 disables the alert.
            c("min_stock", Int),
            // Shelf or bin inside the store house, written on the rack.
            c("storage_location", Text),
            // The last purchase price paid, in whole Afghani. Shown as a
            // suggestion when receiving; the valuation uses the weighted
            // average of the receipts in the ledger, not this.
            c("last_cost", Int),
            // What the shop asks a walk-in customer for it. Offered as the
            // price on a counter sale, where the clerk may still change it.
            c("sale_price", Int),
            // What a repair shop or reseller buying in quantity is asked. The
            // sale screen picks between the two from the customer's kind, so
            // one part carries both prices rather than existing twice.
            c("wholesale_price", Int),
            c("active", Bool),
            c("notes", Text),
        ],
        insert_only: false,
        write_permission: P::PartsEdit,
        domain: Domain::Stock,
    },
    // Extra barcodes for one part: the pack, the box, a supplier's own label.
    EntityDef {
        name: "part_barcodes",
        columns: &[c("part_id", Text), c("barcode", Text), c("label", Text)],
        insert_only: false,
        write_permission: P::PartsEdit,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "suppliers",
        columns: &[
            c("name", Text),
            c("phone", Text),
            c("address", Text),
            c("notes", Text),
            c("active", Bool),
        ],
        insert_only: false,
        write_permission: P::SuppliersEdit,
        domain: Domain::Stock,
    },
    // Purchasing exists only as a source of stock: what was ordered, what
    // arrived, what went back. There is no sales or invoicing side to it.
    EntityDef {
        name: "purchases",
        columns: &[
            c("doc_no", Text),
            c("supplier_id", Text),
            c("purchase_date", Date),
            // `draft`, `open`, `partial`, `closed`, `cancelled`. Derived from
            // how much has been received, and stored so the list can filter.
            c("status", Text),
            // Supplier's own reference, written on their invoice.
            c("supplier_ref", Text),
            c("notes", Text),
        ],
        insert_only: false,
        write_permission: P::PurchasingEdit,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "purchase_items",
        columns: &[
            c("purchase_id", Text),
            c("part_id", Text),
            c("qty_ordered", Int),
            c("unit_cost", Int),
            // How much has arrived so far. A partial delivery leaves this
            // below `qty_ordered`; the rest can come later.
            c("qty_received", Int),
            c("seq", Int),
        ],
        insert_only: false,
        write_permission: P::PurchasingEdit,
        domain: Domain::Stock,
    },
    // Counting the shelves. While a count is open the figures are just
    // written down; posting it turns the differences into adjustment
    // movements, so even a correction after a count leaves a trail.
    EntityDef {
        name: "stock_counts",
        columns: &[
            c("doc_no", Text),
            c("location_id", Text),
            c("count_date", Date),
            // `open`, `posted` or `cancelled`.
            c("status", Text),
            // The adjustment document posting produced, so the count and its
            // correction can always be read together.
            c("posted_doc_id", Text),
            c("note", Text),
        ],
        insert_only: false,
        write_permission: P::StockCount,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "stock_count_items",
        columns: &[
            c("count_id", Text),
            c("part_id", Text),
            // What the person on the ladder actually counted.
            c("counted_qty", Int),
            // What the ledger said at the moment the line was entered, kept so
            // the sheet still shows the difference it was posted against.
            c("system_qty", Int),
            c("note", Text),
        ],
        insert_only: false,
        write_permission: P::StockCount,
        domain: Domain::Stock,
    },
    // One thing a person did at the store house: goods arrived, a worker took
    // parts to the shop, something was found broken, a count was corrected.
    // The document is what the store keeper fills in and prints; its lines are
    // the ledger rows it produced.
    EntityDef {
        name: "stock_docs",
        columns: &[
            // `DSP-D01-00042` and the like. Issued by this computer.
            c("doc_no", Text),
            // See `models::DOC_KINDS`.
            c("kind", Text),
            c("doc_date", Date),
            // Where the goods left and where they arrived. A receipt has no
            // origin and a loss no destination, so both are optional.
            c("from_location_id", Text),
            c("to_location_id", Text),
            // The shop worker who carried the parts away, typed by the store
            // keeper. Free text on purpose: the men who come to the counter
            // have no accounts in this system.
            c("worker_name", Text),
            c("supplier_id", Text),
            // What this document was raised for — a purchase, a count, a
            // transfer request, a counter sale, and later a sale in NANO Sales.
            c("ref_entity", Text),
            c("ref_id", Text),
            c("note", Text),
            // `production` documents only: how many motorcycles the workers
            // finished that day, and which model. The parts consumed are the
            // document's lines, so one row answers "what went into how many
            // machines" — the end-of-day report the warehouse manager files.
            c("motorcycles_built", Int),
            c("motorcycle_part_id", Text),
        ],
        insert_only: false,
        write_permission: P::StockMove,
        domain: Domain::Stock,
    },
    // The manager asks to send goods to the shop; the owner decides.
    //
    // Kept apart from `stock_docs` on purpose. A request has a life — waiting,
    // approved, refused — and stock must not move until it is approved, so it
    // cannot be a stock document with a status: that would mean ledger rows
    // existing which are not supposed to count yet. Posting an approved
    // request creates an ordinary `dispatch` document, and the ledger stays
    // append-only and always true.
    EntityDef {
        name: "transfer_requests",
        columns: &[
            c("doc_no", Text),
            c("request_date", Date),
            c("from_location_id", Text),
            c("to_location_id", Text),
            // The shop worker who will carry the goods away.
            c("worker_name", Text),
            c("note", Text),
            // `pending`, `approved`, `rejected` or `posted`.
            c("status", Text),
            // Who decided, when, and — if refused — why. The manager sees the
            // reason rather than a request that silently never moves.
            c("decided_by", Text),
            c("decided_at", Timestamp),
            c("decision_note", Text),
            // The dispatch document posting produced, so the request and the
            // goods that actually moved can always be read together.
            c("posted_doc_id", Text),
        ],
        insert_only: false,
        write_permission: P::StockMove,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "transfer_request_items",
        columns: &[c("request_id", Text), c("part_id", Text), c("qty", Int), c("seq", Int)],
        insert_only: false,
        write_permission: P::StockMove,
        domain: Domain::Stock,
    },
    // A part sold over the counter. Not a motorcycle: those are NANO Sales'
    // business and are invoiced there.
    //
    // A sale over the parts counter. The buyer may be a recorded customer or
    // just a name on the receipt; what was taken at the till is stored on the
    // sale, and anything still owed is settled through `payments`.
    EntityDef {
        name: "sales",
        columns: &[
            c("doc_no", Text),
            c("sale_date", Date),
            // Set when the buyer is a recorded customer; the name and phone
            // are still copied onto the sale so a reprinted receipt shows what
            // was written at the time.
            c("customer_id", Text),
            c("customer_name", Text),
            c("customer_phone", Text),
            // `retail` or `wholesale`: which of the part's two prices the
            // lines were filled from. Recorded so a figure can be explained
            // later without guessing at the customer's kind today.
            c("price_mode", Text),
            // Whole Afghani. Stored as well as derivable, so a receipt
            // reprinted years later shows the figure the customer actually
            // paid even if a price has since been corrected.
            c("total", Int),
            c("discount", Int),
            // Taken at the till at the moment of the sale. Less than the total
            // means the rest is owed; the balance is this plus any later
            // `payments` against the sale, so part payment needs no second
            // writable figure.
            c("paid", Int),
            // `cash`, `bank`, `hawala` or `credit`; see `models::PAYMENT_METHODS`.
            c("payment_method", Text),
            c("note", Text),
            // Who served the customer, and where the goods left from.
            c("location_id", Text),
            c("sold_by", Text),
        ],
        insert_only: false,
        write_permission: P::PartsSalesCreate,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "sale_items",
        columns: &[
            c("sale_id", Text),
            c("part_id", Text),
            c("qty", Int),
            // What this customer was charged, which may differ from the
            // catalog price.
            c("unit_price", Int),
            c("seq", Int),
        ],
        insert_only: false,
        write_permission: P::PartsSalesCreate,
        domain: Domain::Stock,
    },
    // Money the business spent that is not the price of goods: rent, power,
    // wages, transport. Kept here rather than inferred from anything, because
    // real profit is takings less the cost of what was sold less these.
    EntityDef {
        name: "expenses",
        columns: &[
            c("doc_no", Text),
            c("expense_date", Date),
            // `rent`, `power`, `wages`, … see `models::EXPENSE_CATEGORIES`.
            c("category", Text),
            // Whole Afghani, always positive.
            c("amount", Int),
            // Who was paid. Free text: the electricity office is not a
            // supplier we keep a record of.
            c("paid_to", Text),
            c("method", Text),
            c("note", Text),
        ],
        insert_only: false,
        write_permission: P::ExpensesEdit,
        domain: Domain::Stock,
    },
    // Money moving between the business and a customer or a supplier, apart
    // from what was handed over at the moment of a sale.
    //
    // **Append-only**, like the stock ledger and for the same reason: an
    // account balance is the sum of these rows, so there is no stored debt
    // figure anywhere for a screen to overwrite. A payment entered by mistake
    // is reversed by entering its opposite, which leaves both in the record.
    EntityDef {
        name: "payments",
        columns: &[
            c("doc_no", Text),
            c("payment_date", Date),
            // `in` (a customer paid us) or `out` (we paid a supplier).
            // See `models::PAYMENT_DIRECTIONS`.
            c("direction", Text),
            // `customer` or `supplier`, and the row it points at.
            c("party_kind", Text),
            c("party_id", Text),
            // Copied at the time, so a receipt still reads correctly if the
            // party is later renamed.
            c("party_name", Text),
            c("amount", Int),
            // `cash`, `bank`, `hawala`; see `models::PAYMENT_METHODS`.
            c("method", Text),
            // The sale or purchase being settled, when the payment is against
            // one document rather than the account as a whole.
            c("ref_entity", Text),
            c("ref_id", Text),
            c("note", Text),
        ],
        insert_only: true,
        write_permission: P::PaymentsEdit,
        domain: Domain::Stock,
    },
    // The stock ledger. **Append-only**: this is the whole reason the stock
    // figures can be trusted. A balance is `sum(qty_delta)` over these rows,
    // so there is no stored quantity anywhere for a screen to overwrite, and
    // correcting a mistake means adding an opposite movement rather than
    // editing history.
    EntityDef {
        name: "stock_movements",
        columns: &[
            c("doc_id", Text),
            c("part_id", Text),
            c("location_id", Text),
            // Signed: positive into the location, negative out of it. Moving
            // stock from the store house to the shop writes two rows.
            c("qty_delta", Int),
            // What one piece cost, on the rows that bring stock in. The
            // weighted average is computed from these.
            c("unit_cost", Int),
            // Position within the document, so the lines keep their order.
            c("seq", Int),
        ],
        insert_only: true,
        write_permission: P::StockMove,
        domain: Domain::Stock,
    },
    EntityDef {
        name: "audit_logs",
        columns: &[
            c("user_id", Text),
            c("username", Text),
            c("action", Text),
            c("entity", Text),
            c("entity_id", Text),
            c("details", Text),
        ],
        insert_only: true,
        write_permission: P::None,
        domain: Domain::Shared,
    },
];

/// Look up an entity definition by its wire name.
pub fn entity(name: &str) -> Option<&'static EntityDef> {
    ENTITIES.iter().find(|e| e.name == name)
}

/// The entities an application serving `app` owns: the shared ones plus its own.
///
/// Registry order is preserved, which matters: parents come before children, so
/// walking this iterator writes rows in an order foreign keys accept.
pub fn entities_for(app: Domain) -> impl Iterator<Item = &'static EntityDef> {
    ENTITIES.iter().filter(move |e| e.domain.belongs_to(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_names_unique_and_lookup_works() {
        let mut names: Vec<_> = ENTITIES.iter().map(|e| e.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), ENTITIES.len());
        assert!(entity("customers").is_some());
        assert!(entity("nope").is_none());
    }

    #[test]
    fn each_application_sees_the_shared_entities_and_only_its_own() {
        let sales: Vec<_> = entities_for(Domain::Sales).map(|e| e.name).collect();
        let stock: Vec<_> = entities_for(Domain::Stock).map(|e| e.name).collect();

        for shared in ENTITIES.iter().filter(|e| e.domain == Domain::Shared) {
            assert!(sales.contains(&shared.name), "{} missing from sales", shared.name);
            assert!(stock.contains(&shared.name), "{} missing from stock", shared.name);
        }
        assert!(sales.contains(&"invoices"));
        assert!(!stock.contains(&"invoices"));
        // `customers` is tagged `Shared` on purpose: the parts counter sells to
        // the same people the motorcycle shop does, so both applications
        // materialize and synchronize the one list. The tables that must stay
        // apart are the ones only one application has screens for.
        assert!(sales.contains(&"customers") && stock.contains(&"customers"));
        for sales_only in ["invoices", "ownership_transfers", "free_service_visits", "repair_jobs"] {
            assert!(!stock.contains(&sales_only), "{sales_only} must not reach the warehouse");
        }
        for stock_only in ["parts", "stock_movements", "expenses", "payments"] {
            assert!(!sales.contains(&stock_only), "{stock_only} must not reach NANO Sales");
        }

        // Together the two applications still cover the whole registry: an
        // entity tagged with a domain no application serves would never get a
        // table anywhere.
        for def in ENTITIES {
            assert!(
                sales.contains(&def.name) || stock.contains(&def.name),
                "{} belongs to no application",
                def.name
            );
        }
    }

    #[test]
    fn no_business_column_shadows_metadata() {
        for e in ENTITIES {
            for col in e.columns {
                assert!(
                    !META_COLUMNS.iter().any(|m| m.name == col.name),
                    "{}.{} shadows a metadata column",
                    e.name,
                    col.name
                );
            }
        }
    }
}
