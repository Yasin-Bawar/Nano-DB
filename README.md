# NANO — electric-bicycle store management for Windows

NANO is an offline-first Windows 10/11 desktop application for an electric-bicycle
store: customers, bicycle and battery stock (by serial number), parts, sales and
invoices, payments and receivables, warranties and warranty cards, service orders,
reports, employees and permissions. The interface is Dari (Persian), right-to-left,
with Afghani (AFN) amounts and the Solar Hijri calendar.

Every computer keeps a complete encrypted database and works without internet.
An optional central server synchronizes several computers of the same store.

| Part | Technology | Location |
|---|---|---|
| Desktop shell | Tauri 2 | `apps/desktop/src-tauri` |
| Interface | React 19, TypeScript, Vite, Tailwind CSS 4 | `apps/desktop/src` |
| Desktop core (business logic, auth, sync, backups) | Rust, SQLite + SQLCipher | `crates/nano-core` |
| Shared data model, validation, permissions, sync protocol | Rust | `crates/nano-shared` |
| Central server (REST API) | Rust (axum), PostgreSQL | `crates/nano-server` |
| PostgreSQL schema | SQL | `db/postgres` (same as `crates/nano-server/migrations`) |
| Server deployment | Docker Compose, Caddy | `deploy` |
| CI and Windows release | GitHub Actions | `.github/workflows` |

## Documentation

For store owners and administrators (Dari):

1. [Installation](docs/fa/01-installation.md)
2. [Backup and recovery](docs/fa/02-backup-and-recovery.md)
3. [Central server](docs/fa/03-server.md)
4. [Architecture, synchronization and security](docs/fa/04-architecture-and-security.md)
5. [Building installers and publishing updates](docs/fa/05-release-and-updates.md)

For developers (English): [DEVELOPMENT.md](DEVELOPMENT.md).

## Quick start (development)

```bash
cd apps/desktop
npm ci
npm run tauri dev
```

Build the Windows installers (.msi and .exe) on Windows:

```bash
cd apps/desktop
npm run tauri build
```

Run all tests (PostgreSQL needed for the end-to-end sync tests):

```bash
NANO_TEST_DATABASE_URL=postgres://nano:nano@localhost:5432/nano_test cargo test -p nano-shared -p nano-core -p nano-server
```

```bash
cd apps/desktop && npm test
```
