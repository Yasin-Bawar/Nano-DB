# NANO — electric-motorcycle shop software for Windows

NANO is two offline-first Windows 10/11 desktop applications for an
electric-motorcycle shop, built on one shared Rust core.

## NANO Sales — `apps/desktop`

It does one thing: write the invoice.

Each invoice is one complete sale — the buyer, the motorcycle, the battery that
went with it, the money taken, and the two windows that open the moment it is
saved: the battery guarantee and a year of free tune-ups (آچارکشی). The goods are
typed onto the invoice rather than picked from stock, so there is no inventory to
keep.

It also holds what the shop needs afterwards: the customer photographed at the
counter with his tazkira and the signed paper invoice, a lookup by plate, chassis,
motor or battery serial, a log of every tune-up visit, and the chain of owners as
a motorcycle is resold from one person to the next.

The interface is Dari (Persian), right-to-left, with the Solar Hijri calendar.
Money is recorded in Afghani and dollars with the day's exchange rate.

## The store house

The same application, a different part of the day. One person enters what is on the shelves, records what
arrives from a supplier, and records what a shop worker carries away — who
took it, what, and when — so the owner can read it back later.

Stock is never a number anyone types. A balance is the sum of an append-only
ledger, so every change leaves a movement behind saying why, and the figures
can be answered for. Moving parts to the shop writes two ledger rows, out of
one place and into the other, so a move is never mistaken for a sale.

The motorcycles arrive from China in pieces and are assembled here, so the
catalog holds parts for building, parts for selling, and the finished machines
— one catalog with a tag, because a brake pad fitted during assembly and sold
over the counter is one physical part with one barcode. A day's assembly is
filed as one end-of-day report. Goods reach the shop only after the owner has
approved the request, and the person who sends them is never the person who
agreed to it.

It is also the shop's business system:

* **Counter sales** of parts, by QR or barcode scan, with a printed receipt.
  Each part carries a retail and a wholesale price, and which is charged
  follows the customer's kind.
* **Customers**, shared with NANO Sales so one man is one record, with a
  credit limit and an account statement.
* **Purchasing** with partial deliveries and what each supplier is owed —
  measured by what arrived, not by what was ordered.
* **Payments** in both directions, append-only: a mistake is undone by its
  opposite, never by deleting a receipt someone is holding.
* **Expenses** and **real profit** — takings less the cost of the goods sold
  less what the shop cost to run, with every part whose purchase price is
  unknown named rather than counted as free.
* **QR labels** for the shelf, generated from the part number on demand so a
  sticker can never disagree with the catalog.
* **Inventory counting**, stock valuation at weighted average cost, and
  reports by day, by month and by worker.

Motorcycle invoicing stays in NANO Sales: it owns the buyer, the chassis
number and the guarantee, and selling a motorcycle over the parts counter is
refused.

## Both halves, one application

Every computer keeps a complete encrypted database and works without internet.
It synchronizes directly with PostgreSQL (Supabase), where the server half of
the protocol runs inside the application rather than as a separate service.

The shop and the store house were two applications over one core until
2026-12-15. See
[docs/decisions/002-one-application.md](docs/decisions/002-one-application.md)
for why they became one, and
[001](docs/decisions/001-two-applications-one-core.md) for why splitting them
was cheap to undo.

| Part | Technology | Location |
|---|---|---|
| Desktop shell | Tauri 2 | `apps/desktop/src-tauri` |
| Interface | React 19, TypeScript, Vite, Tailwind CSS 4 | `apps/desktop/src` |
| Desktop core (business logic, auth, sync, backups) | Rust, SQLite + SQLCipher | `crates/nano-core` |
| Shared data model, validation, permissions, sync protocol | Rust | `crates/nano-shared` |
| Central server for Sales (REST API) | Rust (axum), PostgreSQL | `crates/nano-server` |
| PostgreSQL schema for Sales | SQL | `db/postgres` (same as `crates/nano-server/migrations`) |
| PostgreSQL schema, generated from the registry | SQL (Supabase) | `db/supabase/public` |
| Server deployment | Docker Compose, Caddy | `deploy` |
| CI and Windows release | GitHub Actions | `.github/workflows` |

## Documentation

For store owners and administrators (Dari):

1. [Installation](docs/fa/01-installation.md)
2. [Backup and recovery](docs/fa/02-backup-and-recovery.md)
3. [Central server](docs/fa/03-server.md)
4. [Architecture, synchronization and security](docs/fa/04-architecture-and-security.md)
5. [Building installers and publishing updates](docs/fa/05-release-and-updates.md)
6. [NANO Parts Manager — the store house](docs/fa/06-parts-manager.md)

For developers (English): [DEVELOPMENT.md](DEVELOPMENT.md).

## Quick start (development)

```bash
cd apps/desktop
npm ci
npm run tauri dev
```

Build the Windows installers (.msi and .exe) on Windows, from the same
directory:

```bash
npm run tauri build
```

Run all tests. PostgreSQL is needed for the two end-to-end suites — NANO Sales'
sync against its server, and NANO Parts Manager's sync functions — and both
are skipped when their variable is unset:

```bash
NANO_TEST_DATABASE_URL=postgres://nano:nano@localhost:5432/nano_test NANO_SUPABASE_TEST_URL=postgres://nano:nano@localhost:5432/nano_test   cargo test -p nano-shared -p nano-core -p nano-server
```

```bash
cd apps/desktop && npm test
```

Apply the schema to a Supabase project:

```bash
SUPABASE_DB_URL='postgresql://postgres:PASSWORD@db.PROJECT.supabase.co:5432/postgres' NANO_PARTS_BOOTSTRAP_TOKEN="$(openssl rand -hex 24)"   deploy/supabase-apply.sh
```
