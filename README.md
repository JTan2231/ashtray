# Ashtray

Ashtray is a command-line tool for drafting system changes. It shows proposed
removals, modifications, and additions in an ASCII matrix of system pairs.
Drafts are saved in `~/.ashtray/` and are available from any working directory.

## Install

Use Rust 1.89 or later. Build and install the command from the repository root.

```sh
cargo install --locked --path .
```

Install the manual in your user manual directory.

```sh
mkdir -p ~/.local/share/man/man1
install -m 644 man/ashtray.1 ~/.local/share/man/man1/ashtray.1
man -M ~/.local/share/man ashtray
```

## Documentation

For commands, a worked proposal, storage, and recovery, read
[ashtray(1)](man/ashtray.1).

Open the manual directly from the checkout with `man ./man/ashtray.1`.
