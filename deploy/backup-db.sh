#!/usr/bin/env bash
# Daily PostgreSQL backup for the NANO server. Run from cron, e.g.:
#   15 2 * * * /opt/nano/deploy/backup-db.sh /var/backups/nano
set -euo pipefail
DEST="${1:-/var/backups/nano}"
KEEP_DAYS="${KEEP_DAYS:-30}"
mkdir -p "$DEST"
cd "$(dirname "$0")"
STAMP="$(date +%Y-%m-%d_%H%M)"
docker compose exec -T db pg_dump -U nano -d nano --format=custom > "$DEST/nano-$STAMP.dump"
# Verify the dump can be read before deleting old ones.
docker compose exec -T db pg_restore --list < "$DEST/nano-$STAMP.dump" > /dev/null
find "$DEST" -name 'nano-*.dump' -mtime +"$KEEP_DAYS" -delete
echo "backup written: $DEST/nano-$STAMP.dump"
