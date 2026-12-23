#!/usr/bin/env bash
# Apply the NANO Sales schema to a PostgreSQL database — Supabase or your own.
#
#   SALES_DB_URL='postgresql://postgres:PASSWORD@db.PROJECT.supabase.co:5432/postgres' \
#     deploy/sales-apply.sh
#
# Get the connection string from Project settings → Database → Connection
# string. Use the **direct connection** or the **session pooler**, never the
# transaction pooler on port 6543: it does not keep prepared statements, which
# nano-server uses on every query.
#
# You do not have to run this. `nano-server` applies the same migrations when
# it starts. This is for setting the database up before the service exists, or
# for a database the service is not allowed to migrate itself.
#
# Safe to run again: each migration is recorded in schema_migrations and
# skipped on the next run.
set -euo pipefail

cd "$(dirname "$0")/.."
MIGRATIONS=crates/nano-server/migrations

: "${SALES_DB_URL:?set SALES_DB_URL to the database connection string}"

if ! command -v psql >/dev/null 2>&1; then
  echo "psql is not installed. Install the PostgreSQL client tools, or paste" >&2
  echo "db/supabase/nano-sales-schema.sql into the Supabase SQL editor." >&2
  exit 1
fi

psql "$SALES_DB_URL" --set ON_ERROR_STOP=on --quiet -c \
  'create table if not exists schema_migrations (version int primary key, applied_at timestamptz not null default now())'

echo "Applying $MIGRATIONS…"
for f in "$MIGRATIONS"/*.sql; do
  version=$(basename "$f" | cut -c1-3 | sed 's/^0*//')
  applied=$(psql "$SALES_DB_URL" -At -c "select 1 from schema_migrations where version = $version")
  if [ -n "$applied" ]; then
    echo "  · $(basename "$f") (already applied)"
    continue
  fi
  echo "  → $(basename "$f")"
  # One transaction per migration, so a failure half way cannot leave the
  # schema partly applied and still be recorded as done.
  psql "$SALES_DB_URL" --set ON_ERROR_STOP=on --quiet --single-transaction \
    --file "$f" -c "insert into schema_migrations(version) values ($version)"
done

echo
echo "Done. The service connects with:"
echo "  DATABASE_URL='$SALES_DB_URL?sslmode=require'"
echo
echo "If the certificate cannot be verified, download the project's CA from"
echo "Project settings → Database → SSL configuration and point the service at"
echo "it with NANO_DB_CA_CERT=/path/to/prod-ca.crt"
