# NANO — developer guide

## Layout

```
apps/desktop/            Tauri app
  src/                   React UI (pages, components, print layouts, lib)
  src-tauri/             Tauri shell: `rpc` command, background worker (sync, realtime, backups),
                         capabilities, installer configuration
crates/nano-shared/      Entity registry (columns, kinds, permissions), validation,
                         roles/permissions, sync protocol types
crates/nano-core/        Desktop core: encrypted SQLite, sessions, business API,
                         outbox + sync engine (Supabase transport), realtime
                         listener, background worker, backups. No Tauri dependency.
supabase/migrations/     Online database: schema `nano`, RPC functions, validation,
                         generated registry (`*_nano_registry.sql`)
docs/fa/                 User and operator documentation (Dari)
```

## Principles

- **One entry point.** The UI calls `invoke("rpc", { token, method, params })`.
  `nano_core::Api::call` resolves the session, checks permissions and dispatches.
  The Tauri capability file allows only `rpc`, `recovery_start_fresh`, file
  dialogs, the updater and restart.
- **Entity registry.** `nano-shared/src/entities.rs` defines every synchronized
  table. The SQLite schema is generated from it; the online registry
  (`nano.entities`, `nano.columns`, permissions) is generated from it with
  `cargo run -p nano-shared --example registry_sql > supabase/migrations/<newest>_nano_registry.sql`
  (a test fails when that file is stale). Row validation exists twice —
  `nano-shared/src/models.rs` and `supabase/migrations/*_nano_validation.sql` —
  and `online_schema_and_validation_match_registry` checks they agree.
- **Metadata on every row:** `id` (UUID v7), `version`, `created_at`,
  `updated_at`, `created_by`, `updated_by`, `origin_device`, `deleted`. Locally
  also `sync_state` and `server_seq`.
- **Writes go through `Writer`**, which stamps metadata, writes the audit log and
  records the change in `sync_outbox` under one group per user action.
- **Never delete unsynchronized data.** Pull never overwrites rows that are
  pending or in conflict. Restores and recoveries move files aside instead of
  deleting them.

## Online database and sync protocol

The online database is a Supabase project. All data lives in the private schema
`nano` (RLS on, no policies, not exposed by the Data API). Clients call only
`SECURITY DEFINER` functions through the Data API:
`POST {project}/rest/v1/rpc/<function>` with body `{"body": {...}}`, header
`apikey` (publishable/anon key; also `Authorization: Bearer` for legacy JWT
keys) and `x-nano-device-token` (device key; the database stores its SHA-256).
Errors are raised with SQLSTATE `PTxxx`, which the Data API returns as HTTP
`xxx`.

| Function | Purpose |
|---|---|
| `nano_health` | protocol version |
| `nano_shops` | listed shops (id, name, city) for the setup page |
| `nano_create_shop` | new shop + first device; needs the signup code (`nano.set_signup_code`) |
| `nano_join` | add a device to a shop; checks an admin's password against the synced bcrypt copy (`users.password_bcrypt`), throttled |
| `nano_push` | change groups, applied atomically each |
| `nano_pull` | this shop's rows with `server_seq > cursor`, plus `epoch` and `realtime_topic` |

Each sync cycle:

1. `nano_health`, then a `nano_pull` probe comparing `epoch` and `latest_seq`
   with what the device knows; a mismatch stops with `SERVER_RESTORED` (see
   `sync::recover_after_server_restore`).
2. `nano_push` — groups, oldest first. Groups that share a row are merged (a row
   is always sent in its current state). The database applies each group in a
   subtransaction: registry columns only, validation, author permission,
   optimistic concurrency on `version`, deferred foreign keys checked at the end
   of the group, business rules (e.g. a serial item sold once). Result per
   group: applied, conflict or rejected (with the database's copy of the rows).
3. `nano_pull` until `has_more` is false.

**When it runs** (`nano_core::worker`): ~1.5 s after a call that added to the
outbox (`Api::call` compares the outbox before and after and calls
`request_sync`), as soon as a Realtime broadcast arrives, and every 60 s. After
each applied push the database calls `realtime.send` on the public channel
`nano-<realtime_topic>` (random per shop, only handed to registered devices);
the payload carries no data. `nano_core::realtime` is a small Phoenix-channel
client (tungstenite + rustls) with heartbeats and reconnect backoff. Pages in
the UI reload when the shell emits `data-changed` after a pull with rows.

The default project is compiled in from `NANO_SUPABASE_URL` / `NANO_SUPABASE_KEY`
(`option_env!`); it can be overridden in the setup and sync pages. Secret keys
(`sb_secret_…`, JWTs with role `service_role`) are refused.

Conflicts are stored in `sync_conflicts` and resolved by a person
(`sync.resolve` with `mine` or `server`).

## Secrets

`nano_core::keystore::SecretStore` abstracts secret storage. The desktop uses
Windows Credential Manager (`keyring`); the dev bridge uses `FileStore` (dev
only); tests use `MemoryStore`. Stored secrets: the SQLCipher key and the
device token. The Supabase publishable key is public and kept in `sync_meta`.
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

### Online database

Create a Supabase project and apply `supabase/migrations` (SQL editor or
`npx supabase db push`), then `select nano.set_signup_code('...')`. See
[docs/fa/03-server.md](docs/fa/03-server.md). To build the app against it:

```bash
export NANO_SUPABASE_URL=https://<project-ref>.supabase.co
export NANO_SUPABASE_KEY=sb_publishable_...
```

Desktop clients refuse plain `http://` except for `localhost`/`127.0.0.1`, or
when `NANO_ALLOW_INSECURE_HTTP=1` is set (testing only).

## Tests

| Suite | Command |
|---|---|
| Shared rules | `cargo test -p nano-shared` |
| Core: unit, business, backups, sync engine | `cargo test -p nano-core` |
| End-to-end (desktop cores ↔ the Supabase SQL on real PostgreSQL, realtime) | `NANO_TEST_DATABASE_URL=postgres://nano:nano@localhost:5432/postgres cargo test -p nano-core --test supabase_e2e` |
| Frontend | `cd apps/desktop && npm test` |

The end-to-end tests create a throwaway database per test, apply
`supabase/migrations`, and serve the functions through a tiny stand-in for the
Data API and Realtime (`crates/nano-core/tests/support/supabase.rs`). The
database user needs CREATEDB and membership of the roles `anon` and
`authenticated` (`CREATE ROLE anon NOLOGIN; CREATE ROLE authenticated NOLOGIN;
GRANT anon, authenticated TO nano;`). They are skipped when
`NANO_TEST_DATABASE_URL` is not set. CI runs all suites (`.github/workflows/ci.yml`).

## Release

See [docs/fa/05-release-and-updates.md](docs/fa/05-release-and-updates.md).
In short: bump the version in `tauri.conf.json`, `src-tauri/Cargo.toml` and
`package.json`, set the updater public key and endpoint, push a `v*` tag; the
release workflow builds the MSI and NSIS installers on `windows-latest`.

## Online database restore

After restoring the online database from a backup, run
`select nano.mark_restored();` in the SQL editor. Each desktop then
stops syncing until an administrator runs “ارسال دوباره اطلاعات به سرور”
(`sync.recover_server_restore`), which re-uploads what the server lost.
