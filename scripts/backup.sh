#!/bin/sh
# Saves a consistent copy of the running app's database to backups/.
set -eu
umask 077
cd "$(dirname "$0")/.."

copy=/data/backup-$$.sqlite3
file="backups/typerek_$(date +%F_%H%M).sqlite3"

mkdir -p backups
trap 'docker compose exec -T typerek rm -f "$copy"' EXIT
docker compose exec -T typerek typerek backup "$copy"
docker compose cp "typerek:$copy" "$file"
chmod 600 "$file"
echo "$file"
