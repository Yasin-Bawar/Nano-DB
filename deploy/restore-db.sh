#!/usr/bin/env bash
# Restore the NANO server database from a dump made by backup-db.sh.
#   ./restore-db.sh /var/backups/nano/nano-2026-12-01_0215.dump
#
# The store computers keep working offline while the API is stopped. After the
# restore, the database is marked as restored so every computer stops
# synchronizing until an administrator runs "ارسال دوباره اطلاعات به سرور" on
# it, which uploads again everything made after this backup.
set -euo pipefail
DUMP="${1:?usage: restore-db.sh <file.dump>}"
[ -f "$DUMP" ] || { echo "file not found: $DUMP" >&2; exit 1; }
cd "$(dirname "$0")"

# Check the dump is readable before touching anything.
docker compose exec -T db pg_restore --list < "$DUMP" > /dev/null

read -r -p "The current server database will be replaced by $DUMP. Type RESTORE to continue: " answer
[ "$answer" = "RESTORE" ] || { echo "cancelled"; exit 1; }

docker compose stop api
# Keep the current database as a safety copy.
STAMP="$(date +%Y-%m-%d_%H%M)"
docker compose exec -T db pg_dump -U nano -d nano --format=custom > "nano-before-restore-$STAMP.dump"
echo "safety copy written: $(pwd)/nano-before-restore-$STAMP.dump"

docker compose exec -T db dropdb -U nano --if-exists nano_restore
docker compose exec -T db createdb -U nano nano_restore
docker compose exec -T db pg_restore -U nano -d nano_restore --no-owner --exit-on-error < "$DUMP"
docker compose exec -T db psql -U nano -d postgres -v ON_ERROR_STOP=1 \
  -c "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = 'nano' AND pid <> pg_backend_pid();" \
  -c "DROP DATABASE nano;" \
  -c "ALTER DATABASE nano_restore RENAME TO nano;"

# Apply newer migrations (if the dump is from an older version) and mark the restore.
docker compose run --rm api migrate
docker compose run --rm api mark-restored
docker compose start api
echo "restore finished. Now run the recovery on every store computer."
