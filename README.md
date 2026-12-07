# NANO — electric-bicycle store management for Windows

NANO is an offline-first Windows 10/11 desktop application for an electric-bicycle
store: customers, bicycle and battery stock (by serial number), parts, sales and
invoices, payments and receivables, warranties and warranty cards, service orders,
reports, employees and permissions. The interface is Dari (Persian), right-to-left,
with Afghani (AFN) amounts and the Solar Hijri calendar.

Every computer keeps a complete encrypted database and works without internet.
An online database on [Supabase](https://supabase.com) synchronizes the computers
of a store: changes go up within seconds and reach the other online computers right
away (Supabase Realtime), while every computer keeps working on its local copy when
the internet is down.

| Part | Technology | Location |
|---|---|---|
| Desktop shell | Tauri 2 | `apps/desktop/src-tauri` |
| Interface | React 19, TypeScript, Vite, Tailwind CSS 4 | `apps/desktop/src` |
| Desktop core (business logic, auth, sync, backups) | Rust, SQLite + SQLCipher | `crates/nano-core` |
| Shared data model, validation, permissions, sync protocol | Rust | `crates/nano-shared` |
| Online database (schema, RPC functions, validation, realtime) | Supabase / PostgreSQL | `supabase/migrations` |
| CI and Windows release | GitHub Actions | `.github/workflows` |

## Documentation

For store owners and administrators (Dari):

1. [Installation](docs/fa/01-installation.md)
2. [Backup and recovery](docs/fa/02-backup-and-recovery.md)
3. [Online database (Supabase)](docs/fa/03-server.md)
4. [Architecture, synchronization and security](docs/fa/04-architecture-and-security.md)
5. [Building installers and publishing updates](docs/fa/05-release-and-updates.md)

For developers (English): [DEVELOPMENT.md](DEVELOPMENT.md).

## Quick start (development)

```bash
cd apps/desktop
npm ci
npm run tauri dev
```

Build the Windows installers (.msi and .exe) on Windows, with the default
Supabase project built in (public URL and publishable key; never the secret key):

```powershell
cd apps/desktop
$env:NANO_SUPABASE_URL = "https://<project-ref>.supabase.co"
$env:NANO_SUPABASE_KEY = "sb_publishable_..."
npm run tauri build
```

Run all tests. The end-to-end sync tests apply `supabase/migrations` to a
throwaway PostgreSQL database; the user needs CREATEDB and membership of the roles
`anon` and `authenticated`:

```bash
NANO_TEST_DATABASE_URL=postgres://nano:nano@localhost:5432/postgres cargo test -p nano-shared -p nano-core
```

```bash
cd apps/desktop && npm test
```
