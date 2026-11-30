# Repository CI

Run CI on macOS with Telete, Git, jq, Perl, and rsync. In this checkout,
rustup selects the Rust toolchain in [rust-toolchain.toml](../rust-toolchain.toml).

Submit a committed revision with `./ci.sh submit`. The default is `HEAD`.
Telete checks the first submission and groups compatible queued submissions
into one release. It merges the submissions with local `master` and the last
installed release in a private checkout.

For each release, Telete increments the patch version in `Cargo.toml`.
Cargo updates the Ashtray entry in `Cargo.lock`. Telete commits both files
and checks the release with rustfmt, Clippy, and the CLI scenarios.
Follow the [scenario guidelines](../AGENTS.md#validation) when you add a test.

Jobs for the same clone share the `ashtray-ci/` build directory in the Git
common directory. CI compares source files by content and keeps timestamps
for unchanged files so Cargo can reuse build artifacts across worktrees.

Telete prepares the checked CLI and manual for installation. It verifies
that `ashtray --version` matches the Cargo package version. After integration
with local `master`, Telete installs the prepared files under `~/.local`.
To select another prefix, set `ASHTRAY_PREFIX` in the environment that
starts the Telete worker.
