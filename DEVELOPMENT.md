# NANO — developer guide

## Layout

```
apps/desktop/            Tauri app
  src/                   React UI (pages, components, print layouts, lib)
  src-tauri/             Tauri shell: `rpc` command, background sync/backup thread,
                         capabilities, installer configuration
crates/nano-shared/      Entity registry (columns, kinds, permissions), validation,
                         roles/permissions, sync protocol types
crates/nano-core/        Desktop core: encrypted SQLite, sessions, business API,
                         outbox + sync engine, backups. No Tauri dependency.
crates/nano-server/      Central REST API + PostgreSQL migrations + CLI
db/postgres/             Copy of the server migrations (reference schema)
deploy/                  Docker Compose (PostgreSQL, API, Caddy), backup/restore scripts
docs/fa/                 User and operator documentation (Dari)
```

## Principles

- **One entry point.** The UI calls `invoke("rpc", { token, method, params })`.
  `nano_core::Api::call` resolves the session, checks permissions and dispatches.
  The Tauri capability file allows only `rpc`, `recovery_start_fresh`, file
  dialogs, the updater and restart.
- **Entity registry.** `nano-shared/src/entities.rs` defines every synchronized
  table. The SQLite schema is generated from it, the server schema is checked
  against it at start-up (`nano-server check`), and both sides validate rows
  with the same rules.
- **Metadata on every row:** `id` (UUID v7), `version`, `created_at`,
  `updated_at`, `created_by`, `updated_by`, `origin_device`, `deleted`. Locally
  also `sync_state` and `server_seq`.
- **Writes go through `Writer`**, which stamps metadata, writes the audit log and
  records the change in `sync_outbox` under one group per user action.
- **Never delete unsynchronized data.** Pull never overwrites rows that are
  pending or in conflict. Restores and recoveries move files aside instead of
  deleting them.

## Sync protocol

1. `GET /api/v1/health` — protocol version.
2. `GET /api/v1/sync/pull?cursor=N&limit=1` probe — compares `epoch` and
   `latest_seq` with what the device knows; a mismatch stops with
   `SERVER_RESTORED` (see `sync::recover_after_server_restore`).
3. `POST /api/v1/sync/push` — groups, oldest first. Groups that share a row are
   merged (a row is always sent in its current state). The server applies each
   group in a savepoint: validation, author permission, optimistic concurrency
   on `version`, deferred foreign keys checked at the end of the group, business
   rules (e.g. a serial item sold once). Result per group: applied, conflict or
   rejected (with the server's copy of the rows).
4. `GET /api/v1/sync/pull?cursor=N` — rows with `server_seq > N`.

Conflicts are stored in `sync_conflicts` and resolved by a person
(`sync.resolve` with `mine` or `server`).

## Secrets

`nano_core::keystore::SecretStore` abstracts secret storage. The desktop uses
Windows Credential Manager (`keyring`); the dev bridge uses `FileStore` (dev
only); tests use `MemoryStore`. Stored secrets: the SQLCipher key and the
device token. Nothing else secret is persisted.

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
| Server unit + end-to-end (two desktop cores, real PostgreSQL) | `NANO_TEST_DATABASE_URL=postgres://nano:nano@localhost:5432/nano_test cargo test -p nano-server` |
| Frontend | `cd apps/desktop && npm test` |

The end-to-end tests create a throwaway database per test and are skipped when
`NANO_TEST_DATABASE_URL` is not set. CI runs all suites (`.github/workflows/ci.yml`).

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
