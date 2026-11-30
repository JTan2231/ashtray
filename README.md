# Ashtray

Making changes to broader systems with regular agent prose is fraught with peril.
I found it far too easy for unvetted changes to slip through or for the model's
reasoning to fall short in an otherwise well-formed chat message.

Ashtray is an attempt to structure change proposals to make it clear to both
parties what is changing, where, and what might be missing.
Use an observation to record how systems connect today.

## Install

Ashtray supports Rust 1.89 or later. With rustup, this checkout selects the
toolchain in `rust-toolchain.toml`. Build and install from the repository root.

```sh
cargo install --locked --path .
```

Install the manual in your user manual directory.

```sh
mkdir -p ~/.local/share/man/man1
install -m 644 man/ashtray.1 ~/.local/share/man/man1/ashtray.1
man -M ~/.local/share/man ashtray
```

## Tests

Run `cargo test --locked` to exercise the built `ashtray` command. Every test
must follow a user scenario in its own temporary home, issuing CLI commands
and checking their output and exit status. Add scenarios to
[`tests/scenarios.rs`](tests/scenarios.rs).

## CI

CI uses Telete, Git, jq, rsync, and the pinned Rust toolchain on macOS.
Submit a committed revision (the default is `HEAD`) and follow it through
installation.

```sh
./ci.sh submit --follow
./ci.sh status
```

Telete runs rustfmt, Clippy, and the tests, then integrates into local
`master` and installs the release binary and manual under `~/.local`.
Set `ASHTRAY_PREFIX` before starting the worker to choose another prefix.
If integration combines changes from both branches, CI checks the combined
source before installation.

All jobs for this clone share a build directory under `ashtray-ci/` in the
Git common directory. CI compares source files by content so unchanged files
keep their timestamps across Telete checkouts. The integration tests build
the release CLI, and deployment installs the prepared binary. Tests still run
on every submission.

## Documentation

For commands, a worked proposal, storage, and recovery, read
[ashtray(1)](man/ashtray.1).

Open the manual directly from the checkout with `man ./man/ashtray.1`.
