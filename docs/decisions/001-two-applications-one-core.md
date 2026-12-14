# Two applications, one core

**Status:** accepted · **Date:** 2026-12-10

## What was asked for

A second desktop application for the person who runs the store house: enter
what is on the shelves, record what a shop worker carries away, and report on
it. Each application keeps its own offline database. Both eventually feed one
online database so an owner's application can read everything in one place.

## The situation we started from

NANO Sales is an offline-first Dari/RTL Windows application that writes
invoices. Its README is explicit that it holds **no inventory**: "the goods are
typed onto the invoice rather than picked from stock, so there is no inventory
to keep." The eight synchronized entities are `users`, `settings`, `customers`,
`invoices`, `ownership_transfers`, `free_service_visits`, `attachments` and
`audit_logs`.

So there was no stock system to integrate with — only a well-built offline sync
engine worth reusing: an outbox of change groups, optimistic concurrency on a
`version` column, human conflict resolution, and detection of a server restored
from an older backup.

## Decisions

### 1. One registry, tagged by application

Every `EntityDef` in `crates/nano-shared/src/entities.rs` carries a `Domain`:
`Shared`, `Sales` or `Stock`. An application materializes and synchronizes
`entities_for(domain)` — the shared entities plus its own.

The alternative was a second shared crate with its own registry, which would
have duplicated `validate_row`, the `Writer`, and the schema generator. One
registry with a tag means the warehouse inherits all of it and the two
applications provably cannot see each other's tables
(`nano-core/tests/stock.rs`).

`Permission::domain()` and the settings defaults are scoped the same way, so
the sales employee editor never offers warehouse permissions and the warehouse
never stores the warranty wording it has no screen for.

Three leaks had to be closed for this to be real, and each is now a test:

* `Api::call` held both applications' methods, so a sales method reached from
  the warehouse failed deep in SQLite with an opaque internal error. There is
  now a domain guard, and the classification is **derived from the registry**
  so adding an entity classifies its methods at the same time.
* `crates/nano-server` iterated the whole registry in `pull`, `check_schema`
  and its migration guard. It now filters by `routes::SERVES`, and rejects a
  push naming an entity it does not serve.
* `settings` is a shared table; its defaults are now per-application.

### 2. Supabase directly, with the protocol inside the database

The request was for "an online Supabase DB" that both applications feed.

Supabase was taken literally: NANO Parts Manager talks to it with no service of
our own in between. That removes the axum layer that, for NANO Sales, performs
transactional group-apply, optimistic concurrency and author-permission checks
— and those checks are the reason sync is safe. So rather than dropping them,
they moved **into PostgreSQL** as four `security definer` functions in
`db/supabase/migrations/003_sync.sql`.

This works because PL/pgSQL's `begin … exception` is a real subtransaction,
which is exactly the savepoint-per-group behaviour `nano-server/src/apply.rs`
relies on. A group applies completely or not at all.

The wire types are unchanged (`nano_shared::sync`), so `SupabaseTransport` is a
thin RPC client and everything above it — the outbox, group merging, conflict
storage, restore recovery — is shared with NANO Sales rather than written twice.

**What makes this safe without a service in front:** the credentials now live
in the client, so the database itself is the boundary. Every table has
row-level security enabled with **no policy**, and is revoked from `anon` and
`authenticated`. The only grants are the four sync functions, which
authenticate the calling device themselves. A client cannot reach a row except
through them. That is stricter than the arrangement for Sales, where the axum
service holds the only database credentials.

**The cost, stated plainly:** the apply logic now exists twice — in Rust for
Sales and in PL/pgSQL for the warehouse. The mitigation is that field
validation stays in Rust (`validate_row`) plus PostgreSQL constraints, so the
SQL does only structural, concurrency and permission work; and
`nano-core/tests/supabase_e2e.rs` drives the functions against a real
PostgreSQL in CI.

### 3. No stored quantity, anywhere

There is no `parts.quantity` and no `stock_balances` table. A balance is always
`sum(qty_delta)` over `stock_movements`, computed on read.

Nothing can overwrite stock because there is nothing to overwrite. The brief
asked that no screen be able to set a quantity without recording a movement;
making the quantity derived is how that becomes a property of the schema rather
than of a screen's discipline.

`stock_movements` is `insert_only` in the registry — enforced by the `Writer`,
by the SQL apply path, and by a trigger in PostgreSQL. A mistake is corrected
by posting the opposite movement, never by editing history.

Moving stock between the store house and the shop writes **two** rows: negative
where it left, positive where it arrived. The two always add up, so a dispatch
moves goods without changing how much the business owns — which is why a
dispatch must never be mistaken for a sale, including in the valuation.

### 4. The shop is a second location

Dispatch moves quantity from Warehouse to Shop, and a return moves it back, so
both figures are always known. The architecture carries several locations from
the start; set-up creates one of each.

### 5. Weighted average cost, computed not stored

Valuation replays the receipts in order, keeping a running quantity and value.
`parts.last_cost` is kept separately and is only a suggestion when receiving —
it is explicitly *not* what stock is valued at. A part that never had a priced
receipt is **reported as unpriced** rather than valued at zero, so the total is
never quietly wrong.

### 6. Worker names are free text, with autocomplete

The men who collect parts have no accounts in this system, so the name is typed
and the dispatch is also stamped with the warehouse user who recorded it. Typed
names fragment a per-worker report, so `stock.workers` offers the names used
before and the form picks from them.

## What was deliberately not built

* **Sales → stock deduction.** NANO Sales has no inventory, so there is nothing
  to deduct from today. Doing it means adding product picking to the invoice
  form and transactional deduction on the server; it is a separate phase.
  Until then, shop stock drifts upward against reality — visible and expected,
  not a bug.
* **Barcode label printing and the phone scanner web app.** Barcode fields,
  scanner-style lookup and the search-box-as-scanner behaviour are in; label
  generation and `apps/scanner-web` are not.
* **User management in Parts Manager**, as the brief required. Set-up creates
  the one account.

## The convergence to one online database

Supabase hands out an ordinary PostgreSQL connection string, so NANO Sales can
converge with **no code change**: point `nano-server`'s `DATABASE_URL` at the
same project, in its own schema. Both applications then live in one database
and the owner's application reads across both schemas.
`stock.v_stock_on_hand` is the first piece of that contract — a read-only view
rather than table access, so the shape stays deliberate and the password hashes
in `users` are never exposed.

## Shared frontend code

`apps/parts` copies the generic primitives from `apps/desktop` (`lib/api.ts`,
`lib/format.ts`, `lib/jalali.ts`, `components/ui.tsx`, `DataTable`, …) rather
than importing them. The repository has no npm workspace, and introducing one
would have changed the working application's build and CI — which the brief
asked us to preserve.

The cost is real: those files now exist twice and can drift. Extracting a
shared package is the right cleanup if that drift starts to hurt; it was not
worth destabilising a working installer for during this work.

---

## Addendum, 2026-12-10: assembly, approval, and counter sales

The owner clarified how the store house actually works, which added four
things. All go into NANO Parts Manager; merging the two applications into one
with roles is still a later piece of work, and this was built so that merge is
wiring rather than a rewrite.

### Two parts screens, one catalog

The motorcycles arrive from China in pieces and are assembled here, so the
store house holds parts for building and parts for selling, and the two must
not be confused. `parts.purpose` is `assembly`, `shop` or `both`, and the two
screens are two filters over it.

The alternative — two separate catalogs — was rejected. A brake pad fitted
during assembly and sold over the counter is one physical part: two rows would
mean two barcodes (and a scanner cannot tell them apart), two stock figures,
and no way to say which is right. `both` solves it with one row.

### A third stock location

`assembly` joins `warehouse` and `shop`. It is a real location rather than a
label on the part, so "how many brake pads are set aside for production" is a
question with an answer. It costs nothing extra: the ledger already records a
location per movement.

### Finished motorcycles are catalog rows

`parts.item_kind` is `part` or `motorcycle`. A built machine is stock the store
house holds, so putting it in the same catalog means dispatching, counting,
valuation and the approval flow all work for it with no second ledger — and a
shop worker collecting a built motorcycle is an ordinary transfer request.

Tracked by quantity per model for now; per-chassis tracking was deferred to
when the two applications merge and the link to an invoice actually matters.
Selling one over the parts counter is refused and points at NANO Sales, which
owns the buyer, the chassis number and the guarantee.

### The end-of-day production report

One `production` stock document per day: parts out of the assembly store,
finished machines into the warehouse, and `motorcycles_built` on the document.
A unique partial index allows one per day — filing twice would count the parts
twice.

The owner asked for manual part entry plus a single total, not a bill of
materials, so that is what it is. A recipe per model would reduce the daily
typing and is the obvious next improvement if the list grows long.

### Approval before goods reach the shop

This reverses the earlier "record is final" decision at the owner's request.
The manager raises a `transfer_request`; the owner approves or refuses it with
a reason; the manager then posts it, which writes the dispatch.

**The request is a separate record from the stock document, deliberately.** A
request has a life — waiting, approved, refused — and stock must not move until
it is approved. Giving `stock_docs` a status would mean ledger rows existing
that are not supposed to count yet, and every balance query would have to
remember to exclude them. Keeping them apart leaves the ledger append-only and
always true.

Stock is checked twice: when the request is raised, and again at posting,
because days may pass and the shelf may have changed. Approval is permission to
move the goods, not a promise they are still there.

`stock.approve` is **not** one of the warehouse role's defaults, in Rust and in
`stock.author_can` on the server. `stock.dispatch` — the one-step path — now
requires it too, so the shortcut is available only to someone who could have
approved the request anyway.

### Counter sales of parts

`sales` + `sale_items`, posting a `sale` document that removes stock from the
shop. A name and a phone number on the receipt, no customer records and no
payment ledger: those belong to NANO Sales. The total is stored as well as
derivable, so a receipt reprinted a year later shows what was actually paid.

No approval: a customer at the counter cannot wait for one, and the owner sees
every sale in the reports.
