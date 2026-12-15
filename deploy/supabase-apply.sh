#!/usr/bin/env bash
# Apply the NANO Parts Manager schema to a Supabase project.
#
#   SUPABASE_DB_URL='postgresql://postgres:PASSWORD@db.PROJECT.supabase.co:5432/postgres' \
#   NANO_PARTS_BOOTSTRAP_TOKEN="$(openssl rand -hex 24)" \
#     deploy/supabase-apply.sh
#
# Get the connection string from Project settings → Database → Connection
# string (use the direct connection, not the pooler: the migrations create
# roles and set database-level settings).
#
# Safe to run again: every statement is `if not exists` or `or replace`, so
# this is also how an upgrade is applied.
set -euo pipefail

cd "$(dirname "$0")/.."
MIGRATIONS=db/supabase/migrations

: "${SUPABASE_DB_URL:?set SUPABASE_DB_URL to the project's direct connection string}"

if ! command -v psql >/dev/null 2>&1; then
  echo "psql is not installed. Install the PostgreSQL client tools, or run the" >&2
  echo "files in $MIGRATIONS in order through the Supabase SQL editor." >&2
  exit 1
fi

echo "Applying $MIGRATIONS to the project…"
for f in "$MIGRATIONS"/*.sql; do
  echo "  → $(basename "$f")"
  # ON_ERROR_STOP so a failure half way does not leave a partly-applied schema
  # and get mistaken for success.
  psql "$SUPABASE_DB_URL" --set ON_ERROR_STOP=on --quiet --file "$f"
done

# The bootstrap token lets the *first* warehouse computer attach itself. It is
# read with `current_setting`, so it lives in the database's own settings
# rather than in a table, and it stops working the moment an account exists.
if [ -n "${NANO_PARTS_BOOTSTRAP_TOKEN:-}" ]; then
  if [ "${#NANO_PARTS_BOOTSTRAP_TOKEN}" -lt 16 ]; then
    echo "NANO_PARTS_BOOTSTRAP_TOKEN must be at least 16 characters" >&2
    exit 1
  fi
  dbname=$(psql "$SUPABASE_DB_URL" -At -c 'select current_database()')
  psql "$SUPABASE_DB_URL" --set ON_ERROR_STOP=on --quiet -c \
    "alter database \"$dbname\" set stock.bootstrap_token = '$NANO_PARTS_BOOTSTRAP_TOKEN'"
  echo
  echo "Bootstrap token set. Give it to the first warehouse computer once, in"
  echo "Settings → Synchronization. It stops working as soon as an account exists."
else
  echo
  echo "NANO_PARTS_BOOTSTRAP_TOKEN was not set, so no computer can attach yet."
  echo "Set one and run again, or in the SQL editor:"
  echo "  alter database postgres set stock.bootstrap_token = '<at least 16 characters>';"
fi

echo
echo "Done. Verify with:"
echo "  psql \"\$SUPABASE_DB_URL\" -c 'select stock.sync_health()'"
echo
echo "The warehouse computer needs two things from Project settings → API:"
echo "  * the project URL      (https://PROJECT.supabase.co)"
echo "  * the anon/publishable key"
echo "Neither is a password: the tables are unreachable except through the four"
echo "sync functions, which authenticate the device themselves."
