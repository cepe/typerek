#!/bin/sh
# Saves a consistent copy of the running app's database to backups/.
set -eu
umask 077
cd "$(dirname "$0")/.."

copy=/data/backup.sqlite3
file="backups/typerek_$(date +%F_%H%M).sqlite3"

mkdir -p backups
docker compose exec -T typerek rm -f "$copy"
docker compose exec -T typerek typerek backup "$copy"
docker compose cp "typerek:$copy" "$file"
docker compose exec -T typerek rm "$copy"
echo "$file"
