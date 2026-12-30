#!/bin/sh
# Builds dist/typerek: a static binary for Linux with the frontend inside, which is all that a
# server needs. Runs on x86-64 Linux with Node.js, Rust and musl-gcc.
set -eu
cd "$(dirname "$0")/.."
unset CARGO_TARGET_DIR
target=x86_64-unknown-linux-musl

(cd frontend && npm ci && npm run build)
(cd server && cargo build --release --locked --target "$target")
mkdir -p dist
cp "server/target/$target/release/typerek" dist/typerek
if readelf -l dist/typerek | grep -q INTERP; then
  echo "dist/typerek is not static" >&2
  exit 1
fi
