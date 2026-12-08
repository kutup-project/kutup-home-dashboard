#!/bin/sh
# Builds kutup-home in Docker and puts what an installation needs into OUT_DIR:
#
#   kutup-home              the program, statically linked (musl), for this machine's architecture
#   web/                    the frontend
#   config.example.toml     the example configuration
#   kutup-home.service      the systemd unit
#   LICENSE, THIRD-PARTY-LICENSES, README.md
#
# Usage: scripts/build-dist.sh SOURCE_DIR OUT_DIR
# Needs only Docker: Node and Rust run in the official node:22-alpine and rust:1-alpine
# images. The release workflow and install.sh both build this way.
set -eu

src=$(cd "$1" && pwd)
out=$2

docker run --rm -v "$src":/src -w /src/web node:22-alpine sh -c '
  set -e
  npm install -g pnpm@12 >/dev/null 2>&1
  pnpm install --frozen-lockfile --store-dir /tmp/pnpm-store
  pnpm build
'
docker run --rm -v "$src":/src -w /src -e CARGO_TARGET_DIR=/src/target-musl rust:1-alpine sh -c '
  set -e
  apk add --no-cache musl-dev >/dev/null
  cargo build --release --locked
'

mkdir -p "$out"
cp "$src/target-musl/release/kutup-home" "$out/"
rm -rf "$out/web"
cp -r "$src/web/dist" "$out/web"
# THIRD-PARTY-LICENSES is a link to web/public/THIRD-PARTY-LICENSES.txt; cp copies the file.
cp "$src/config.example.toml" "$src/deploy/kutup-home.service" \
  "$src/LICENSE" "$src/THIRD-PARTY-LICENSES" "$src/README.md" "$out/"
"$out/kutup-home" --version
