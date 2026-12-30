#!/bin/sh
# Checks that a built binary works by itself: smoke-test.sh dist/typerek
set -eu
binary=$(realpath "$1")
unset PUBLIC_DIR LISTEN_ADDRESS
dir=$(mktemp -d)
cd "$dir"
export DATABASE_PATH="$dir/typerek.sqlite3" PORT="${PORT:-18000}" SECRET_KEY_BASE=smoke-test
url="http://127.0.0.1:$PORT"

VAPID_PRIVATE_KEY=$("$binary" vapid-key | cut -d= -f2-)
export VAPID_PRIVATE_KEY
TYPEREK_ADMIN_USERNAME=admin TYPEREK_ADMIN_PASSWORD=change-me "$binary" create-admin

"$binary" serve > log 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null || true; rm -rf "$dir"' EXIT
fail() {
  echo "smoke test failed: $1" >&2
  cat log >&2
  exit 1
}

for _ in $(seq 30); do
  curl -fs "$url/up" > /dev/null && break
  sleep 1
done
curl -fsS "$url/up" > /dev/null || fail "does not start"
curl -fsS "$url/" > index.html
script=$(grep -o '/assets/[^"]*\.js' index.html | head -n 1)
[ -n "$script" ] || fail "no frontend"
curl -fsS "$url$script" > /dev/null || fail "no script"
curl -fsS -H 'Content-Type: application/json' -d '{"username":"admin","password":"change-me"}' \
  "$url/api/v1/auth/login" | grep -q '"vapid_public_key":"' || fail "cannot sign in"
"$binary" backup "$dir/copy.sqlite3"
[ -s copy.sqlite3 ] || fail "no backup"

kill "$server"
wait "$server" || fail "does not stop cleanly"
echo "smoke test passed"
