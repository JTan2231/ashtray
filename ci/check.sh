#!/bin/sh
set -eu

: "${TELETE_CONTEXT:?Run ./ci.sh submit --follow}"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
# Telete serializes this repository's jobs, including linked worktrees.
# Keep a stable build path and refresh mtimes only when file contents change.
common=$(git rev-parse --path-format=absolute --git-common-dir)
cache=$common/ashtray-ci
mkdir -p "$cache/source"
rsync -rclp --delete --exclude='/.git' --exclude='/target' --exclude='/.telete' ./ "$cache/source/"
cd "$cache/source"
export CARGO_TARGET_DIR="$cache/target"
host=$(rustc --print host-tuple)

if [ "${1:-}" != prepare ]; then
    cargo fmt --all --check
    cargo clippy --locked --release --target "$host" --all-targets -- -D warnings -D clippy::pedantic
    cargo test --locked --release --target "$host" --test scenarios
    exit 0
fi

# The batch check already tested this candidate. Cargo reuses the release build.
output=$(jq -er '.outputs.directory' "$TELETE_CONTEXT")
cargo build --locked --release --target "$host" --bin ashtray
binary="$CARGO_TARGET_DIR/$host/release/ashtray"
version=$(cargo metadata --locked --no-deps --format-version 1 |
    jq -er '.packages[] | select(.name == "ashtray") | .version')
actual=$("$binary" --version)
if [ "$actual" != "ashtray $version" ]; then
    echo "Expected ashtray $version, got $actual" >&2
    exit 1
fi
install -m 755 "$binary" "$output/ashtray"
install -m 644 man/ashtray.1 "$output/ashtray.1"
