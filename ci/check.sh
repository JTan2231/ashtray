#!/bin/sh
set -eu

: "${TELETE_CONTEXT:?Run ./ci.sh submit --follow}"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
run_checks=true
output=
if [ "${1:-}" = prepare ]; then
    output=$(jq -er '.outputs.directory' "$TELETE_CONTEXT")
    checked=$(jq -er '.source.checked_commit' "$TELETE_CONTEXT")
    # Integration can bring in changes from the destination branch.
    if git diff --quiet "$checked" HEAD --; then
        run_checks=false
    fi
fi

# Telete serializes this repository's jobs, including linked worktrees.
# Keep a stable build path and refresh mtimes only when file contents change.
common=$(git rev-parse --path-format=absolute --git-common-dir)
cache=$common/ashtray-ci
mkdir -p "$cache/source"
rsync -rclp --delete --exclude='/.git' --exclude='/target' --exclude='/.telete' ./ "$cache/source/"
cd "$cache/source"
export CARGO_TARGET_DIR="$cache/target"
host=$(rustc --print host-tuple)

if "$run_checks"; then
    cargo fmt --all --check
    cargo clippy --locked --release --target "$host" --all-targets -- -D warnings -D clippy::pedantic
    cargo test --locked --release --target "$host" --test scenarios
fi

if [ -n "$output" ]; then
    # The integration tests already built this binary. Cargo checks freshness
    # against the selected release source before we save the job's artifact.
    cargo build --locked --release --target "$host" --bin ashtray
    install -m 755 "$CARGO_TARGET_DIR/$host/release/ashtray" "$output/ashtray"
fi
