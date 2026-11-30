# Ashtray project instructions

Use simple designs.

## Documentation

Keep the [README](README.md) focused on purpose, installation, test and CI
commands, and documentation links. Put CLI behavior, worked examples,
supported limits, storage, and recovery in [ashtray(1)](man/ashtray.1).
Give each rule one owning document and link to it from elsewhere.

Use the ASD-STE100 Issue 9 house style. State requirements in positive terms.
Use short, active sentences and one subject per paragraph. Start procedure
steps with an action verb. Preserve technical terms, commands, and field
names.

## CI and worktrees

Read `man telete` before using Telete. For code changes, create a worktree
with `./ci.sh worktree ../NAME`. The directory name becomes the branch name.
Commit the change in that worktree before submitting it.

Submit Rust source and test changes with `./ci.sh submit` from the clean
worktree. Use the same workflow for changes that affect the build or
installation, including the installed manual. README and agent-instruction
edits alone do not require CI.

Record the job ID from the receipt. Use a three-minute heartbeat to check
`./ci.sh status JOB` once per interval. Keep chat updates to actionable
failures and the final result. Your heartbeat should be from the built-in
harness feature, and your turn should end once the heartbeat is set.
For normal submissions, completion means Telete integrated the change into
local `master` and installed the CLI and manual. Stop the heartbeat at
completion and check the result for any worktree that needs manual cleanup.

## Validation

Write tests as user scenarios in [tests/scenarios.rs](tests/scenarios.rs).
Give each scenario its own temporary home, run the built `ashtray` command,
and check its output and exit status. Run scenarios with `cargo test --locked`.

Use the pinned Rust toolchain. Repository CI runs rustfmt, Clippy, and the
scenarios. A successful job completes validation.
