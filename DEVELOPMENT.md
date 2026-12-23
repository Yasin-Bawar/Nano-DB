# NANO — developer guide

## Layout

```
apps/desktop/            NANO Sales — Tauri app (invoicing)
  src/                   React UI (pages, components, print layouts, lib)
  src-tauri/             Tauri shell: `rpc` command, background sync/backup thread,
                         capabilities, installer configuration
                         Same shape, own identifier, own database, own installer
crates/nano-shared/      Entity registry (columns, kinds, domains, permissions),
                         validation, roles/permissions, sync protocol types
crates/nano-core/        Desktop core for both applications: encrypted SQLite,
                         sessions, business API, outbox + sync engine, backups.
                         No Tauri dependency.
crates/nano-server/      NANO Sales' central REST API + PostgreSQL migrations + CLI
db/postgres/             Copy of the Sales server migrations (reference schema)
db/supabase/migrations/  NANO Parts Manager's PostgreSQL schema *and* the server
                         half of its sync protocol, as plpgsql functions
deploy/                  Docker Compose (PostgreSQL, API, Caddy), backup/restore
                         scripts, supabase-apply.sh
docs/fa/                 User and operator documentation (Dari)
docs/decisions/          Architectural decision records (English)
```

## Principles

- **One entry point.** The UI calls `invoke("rpc", { token, method, params })`.
  `nano_core::Api::call` resolves the session, checks permissions and dispatches.
  The Tauri capability file allows only `rpc`, `recovery_start_fresh`, file
  dialogs, the updater and restart.
- **One application, one registry.** The repository builds one desktop
  application, `apps/desktop`, covering the shop and the store house.

  Every `EntityDef` still carries a `Domain` — `Shared`, `Sales` or `Stock` —
  which records where a table belongs. What changed is the value an
  application is opened with: `Api::open(.., Domain::All)` makes `belongs_to`
  stop filtering, so the build materializes and synchronizes every entity.
  `Permission::domain()` scopes the same way, so `permissions.catalog` offers
  all 34.

  `Domain` is worth keeping even with one application. It is what made the
  merge a change of one value rather than a rewrite, and it is still how the
  registry says which half a table belongs to. But it is no longer a
  boundary: code that asks "is this the sales application?" is now wrong, and
  should ask `app.has(Domain::Sales)` — whether this build has that half.
  Three places asked the old question and had to be fixed, and one of them
  would have let a customer who owed money on a counter sale be deleted.

  `crates/nano-server` is NANO Sales' backend only. `routes::SERVES` names that,
  and every registry walk there is filtered by it — including the
  `every_registry_column_has_a_migration` test, so warehouse columns never
  demand a migration in that database. A push naming an entity the server does
  not serve is rejected as an unknown entity.

- **Entity registry.** `nano-shared/src/entities.rs` defines every synchronized
  table. The SQLite schema is generated from it, the server schema is checked
  against it at start-up (`nano-server check`), and both sides validate rows
  with the same rules.

  NANO Sales' eight entities are `users`, `settings`, `customers`, `invoices`,
  `ownership_transfers`, `free_service_visits`, `attachments` and `audit_logs`.
  One `invoices` row is one whole sale; there is no inventory, no payment ledger
  and no service order. Stock lives in the warehouse application instead.

  Adding a column means adding it to the registry *and* writing a PostgreSQL
  migration. SQLite needs nothing: `db::add_missing_columns` compares every table
  against the registry on each open and issues the `ALTER TABLE`. A unit test in
  `nano-server/src/db.rs` fails if a registry column has no migration, which is
  what `routes::check_schema` would otherwise only catch against a live database.

  Tables and columns that leave the registry are **left in place** on both sides.
  A column nothing selects is harmless; dropping it would destroy rows a device
  may still be holding unsynchronized. The former inventory, payment, warranty
  and service tables are still in the files for that reason, as are the
  motorcycle warranty columns and the four customer fields dropped later.
- **Metadata on every row:** `id` (UUID v7), `version`, `created_at`,
  `updated_at`, `created_by`, `updated_by`, `origin_device`, `deleted`. Locally
  also `sync_state` and `server_seq`.
- **Writes go through `Writer`**, which stamps metadata, writes the audit log and
  records the change in `sync_outbox` under one group per user action.
- **Never delete unsynchronized data.** Pull never overwrites rows that are
  pending or in conflict. Restores and recoveries move files aside instead of
  deleting them.

## Sync protocol

Two backends speak the same protocol with the same wire types
(`nano-shared/src/sync.rs`), so everything above the `Transport` trait —
the outbox, group merging, conflict storage, restore recovery — is shared.

* **NANO Sales** → `crates/nano-server`, over HTTPS. Steps below.
* **NANO Parts Manager** → Supabase, over PostgREST RPC. The server half is
  `db/supabase/migrations/003_sync.sql`: `sync_health`, `sync_register`,
  `sync_push`, `sync_pull`. A group applies inside a PL/pgSQL
  `begin … exception` block, which is a real subtransaction and so behaves
  exactly like the savepoint-per-group in `apply.rs`. No client can reach a
  table — RLS is on with no policy and the grants are revoked, so those four
  functions are the only door (`004_security.sql`).

  The schema is generated from the registry:

  ```bash
  cargo run -p nano-core --example gen_stock_schema > db/supabase/migrations/001_schema.sql
  ```

  `nano-core/tests/supabase_schema.rs` fails if the committed file and the
  registry disagree; `nano-core/tests/supabase_e2e.rs` runs the functions
  against a real PostgreSQL when `NANO_SUPABASE_TEST_URL` is set.

### NANO Sales

1. `GET /api/v1/health` — protocol version.
2. `GET /api/v1/sync/pull?cursor=N&limit=1` probe — compares `epoch` and
   `latest_seq` with what the device knows; a mismatch stops with
   `SERVER_RESTORED` (see `sync::recover_after_server_restore`).
3. `POST /api/v1/sync/push` — groups, oldest first. Groups that share a row are
   merged (a row is always sent in its current state). The server applies each
   group in a savepoint: validation, author permission, optimistic concurrency
   on `version`, deferred foreign keys checked at the end of the group, business
   rules (an attachment must have a real owner; the last active admin cannot be
   removed). Result per group: applied, conflict or rejected (with the server's
   copy of the rows).

   Images travel as base64 inside their row, so both sides cap a push and a pull
   at about 8 MB (`sync::PUSH_BYTE_BUDGET`, `routes::MAX_PULL_BYTES`) and whatever
   does not fit goes in the next round. A single attachment is limited to
   `MAX_ATTACHMENT_BASE64`. They live in the database rather than beside it
   because a backup is a SQLCipher export of `nano.db` alone.
4. `GET /api/v1/sync/pull?cursor=N` — rows with `server_seq > N`.

Conflicts are stored in `sync_conflicts` and resolved by a person
(`sync.resolve` with `mine` or `server`).

## Secrets

`nano_core::keystore::SecretStore` abstracts secret storage. The desktop uses
Windows Credential Manager (`keyring`); the dev bridge uses `FileStore` (dev
only); tests use `MemoryStore`. Stored secrets: the SQLCipher key, the device
token, and — for the warehouse application only — the backend's publishable
API key (`keystore::API_KEY`). `Api::transport_secret` composes the last two
as `key|token` for `SupabaseTransport`; with no API key stored, which is every
NANO Sales install, the device token travels alone and nothing changes.
Nothing else secret is persisted.

## Running

### Desktop app

```bash
cd apps/desktop
npm ci
npm run tauri dev
```

On Linux the Tauri crate needs the WebKitGTK development packages; the core
crates do not.

### UI in a normal browser (no Tauri)

Useful for quick UI work and Playwright checks:

```bash
cargo run -p nano-core --example dev_bridge -- /tmp/nano-dev
```

```bash
cd apps/desktop && npm run dev:browser
```

The bridge serves the core on `127.0.0.1:1421`; Vite proxies `/rpc` to it. This
path exists only in development builds (`import.meta.env.DEV`) and is not in the
production bundle.

### Local server

```bash
export DATABASE_URL=postgres://nano:nano@localhost:5432/nano
export NANO_BOOTSTRAP_TOKEN=$(cargo run -q -p nano-server -- gen-token)
cargo run -p nano-server -- serve
```

Desktop clients refuse plain `http://` except for `localhost`/`127.0.0.1`, or
when `NANO_ALLOW_INSECURE_HTTP=1` is set (testing only).

## Tests

| Suite | Command |
|---|---|
| Shared rules | `cargo test -p nano-shared` |
| Core: unit, business, backups, sync engine | `cargo test -p nano-core` |
| Warehouse: catalog, ledger, purchasing, counting, reports, offline sync | `cargo test -p nano-core --test catalog --test ledger --test purchasing --test stock --test stock_sync` |
| Sales server unit + end-to-end (two desktop cores, real PostgreSQL) | `NANO_TEST_DATABASE_URL=… cargo test -p nano-server` |
| Warehouse sync functions against real PostgreSQL | `NANO_SUPABASE_TEST_URL=… cargo test -p nano-core --test supabase_e2e` |
| Frontend | `cd apps/desktop && npm test` |

Both end-to-end suites are skipped when their variable is unset, so a plain
`cargo test` needs no database. CI runs everything
(`.github/workflows/ci.yml`), including both suites against a PostgreSQL
service.

## Release

See [docs/fa/05-release-and-updates.md](docs/fa/05-release-and-updates.md).
In short: bump the version in `tauri.conf.json`, `src-tauri/Cargo.toml` and
`package.json`, set the updater public key and endpoint, push a `v*` tag; the
release workflow builds the MSI and NSIS installers on `windows-latest`.

## Server restore

After restoring the server database from a backup, run
`nano-server mark-restored` (`deploy/restore-db.sh` does it). Each desktop then
stops syncing until an administrator runs “ارسال دوباره اطلاعات به سرور”
(`sync.recover_server_restore`), which re-uploads what the server lost.
