# Ashtray

Making changes to broader systems with regular agent prose is fraught with peril.
I found it far too easy for unvetted changes to slip through or for the model's
reasoning to fall short in an otherwise well-formed chat message.

Ashtray is an attempt to structure change proposals to make it clear to both
parties what is changing, where, and what might be missing.
Use an observation to record how systems connect today.

## Install

Use Rust 1.89 or later. Install the CLI and manual from the repository root.

```sh
cargo install --locked --path .
mkdir -p ~/.local/share/man/man1
install -m 644 man/ashtray.1 ~/.local/share/man/man1/ashtray.1
```

Read the installed manual with `man -M ~/.local/share/man ashtray`.

## Tests and CI

Run the CLI scenarios with `cargo test --locked`.

Submit the current commit for CI and installation. Check the queue with
`./ci.sh status`.

```sh
./ci.sh submit --follow
```

## Further documentation

- [ashtray(1)](man/ashtray.1) covers commands, a worked proposal, storage, and
  recovery. Open it from the checkout with `man ./man/ashtray.1`.
- [Repository CI](ci/README.md) covers build requirements, checks, and deployment.
