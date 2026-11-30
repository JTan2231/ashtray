# Repository CI

Run CI on macOS with Telete, Git, jq, and rsync. In this checkout, rustup
selects the Rust toolchain in [rust-toolchain.toml](../rust-toolchain.toml).

Telete checks the committed revision you submit. The default is `HEAD`.
Each submission runs rustfmt, Clippy, and the CLI scenarios. Follow the
[scenario guidelines](../AGENTS.md#validation) when you add a test.

Jobs for the same clone share the `ashtray-ci/` build directory in the Git
common directory. CI compares source files by content and keeps timestamps
for unchanged files so Cargo can reuse build artifacts across worktrees.

The scenarios build the release CLI. If integration with local `master`
combines changes from both branches, CI checks the combined source before
installation. After integration, Telete installs the prepared binary and
manual under `~/.local`. To select another prefix, set `ASHTRAY_PREFIX` in
the environment that starts the Telete worker.
