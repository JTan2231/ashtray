#!/bin/sh
set -eu

: "${TELETE_CONTEXT:?Run ./ci.sh submit}"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
output=$(jq -er '.outputs.directory' "$TELETE_CONTEXT")
members=$(jq -er '.inputs.batch.members[].commit' "$TELETE_CONTEXT")

release_git() {
    git -c user.name=Telete -c user.email=telete@localhost \
        -c commit.gpgSign=false -c core.hooksPath=/dev/null "$@"
}

# A failed install can leave master ahead of the last deployed release.
release_git merge --no-edit refs/heads/master
for member in $members; do
    release_git merge --no-edit "$member"
done

# Edit only the package version. Let Cargo update its own lockfile.
perl -i -pe '
    $package = /^\[package\]\s*$/ if /^\[/;
    if ($package) {
        $changed += s/^(\s*version\s*=\s*")(\d+\.\d+\.)(\d+)(")/$1.$2.($3+1).$4/e;
    }
    END { die "Expected one major.minor.patch version in [package]\n" unless $changed == 1 }
' Cargo.toml
cargo update --workspace
version=$(cargo metadata --no-deps --locked --format-version 1 |
    jq -er '.packages[] | select(.name == "ashtray") | .version')
release_git commit -m "Release Ashtray $version" -- Cargo.toml Cargo.lock
git rev-parse HEAD > "$output/commit"
