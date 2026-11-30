use std::path::Path;
use std::process::{Command, Output};

fn ashtray(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ashtray"));
    cmd.current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home);
    cmd
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn run(dir: &Path, args: &[&str]) -> String {
    stdout(ashtray(dir).args(args).output().unwrap())
}

#[test]
fn drafts_are_shared_across_working_directories() {
    let home = tempfile::tempdir().unwrap();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    stdout(
        ashtray(home.path())
            .current_dir(first.path())
            .args(["draft", "create", "billing"])
            .output()
            .unwrap(),
    );
    let listed = ashtray(home.path())
        .current_dir(second.path())
        .args(["draft", "list"])
        .output()
        .unwrap();
    assert_eq!(stdout(listed), "billing\n");
    assert!(home.path().join(".ashtray/billing.json").is_file());
}

#[test]
fn system_rename_keeps_changes_on_the_same_undirected_pair() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    run(dir, &["draft", "create", "billing"]);
    for system in ["api", "ledger"] {
        run(dir, &["system", "add", "billing", system]);
    }
    let id = run(
        dir,
        &[
            "change",
            "add",
            "billing",
            "ledger",
            "api",
            "removal",
            "Retire CSV",
        ],
    );
    run(
        dir,
        &[
            "change",
            "add",
            "billing",
            "api",
            "api",
            "addition",
            "Add receipts",
        ],
    );
    run(dir, &["system", "rename", "billing", "api", "payments"]);
    let details = run(
        dir,
        &["draft", "show", "billing", "--pair", "payments", "ledger"],
    );
    assert_eq!(
        details,
        run(
            dir,
            &["draft", "show", "billing", "--pair", "ledger", "payments"]
        )
    );
    assert!(details.contains(id.trim()) && details.contains("Retire CSV"));
    assert!(!details.contains("Add receipts"));
    let matrix = run(dir, &["draft", "show", "billing"]);
    assert!(matrix.contains("1/0/0") && matrix.contains("0/0/1"));
    let local = run(
        dir,
        &["draft", "show", "billing", "--pair", "payments", "payments"],
    );
    assert!(local.contains("Add receipts"));
}

#[test]
fn simultaneous_additions_keep_every_entry_and_allocate_unique_ids() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    run(dir, &["draft", "create", "plan"]);
    run(dir, &["system", "add", "plan", "cli"]);
    let children: Vec<_> = (0..8)
        .map(|i| {
            ashtray(dir)
                .args([
                    "change",
                    "add",
                    "plan",
                    "cli",
                    "cli",
                    "modification",
                    &format!("Entry {i}"),
                ])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let ids: std::collections::BTreeSet<_> = children
        .into_iter()
        .map(|child| stdout(child.wait_with_output().unwrap()))
        .collect();
    assert_eq!(ids.len(), 8);
    assert!(run(dir, &["draft", "show", "plan"]).contains("0/8/0"));
    run(dir, &["change", "delete", "plan", "c8"]);
    let next = run(
        dir,
        &[
            "change",
            "add",
            "plan",
            "cli",
            "cli",
            "addition",
            "New entry",
        ],
    );
    assert_eq!(next.trim(), "c9");
}
