use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};

struct Session {
    home: TempDir,
}

impl Session {
    fn new() -> Self {
        Self {
            home: tempdir().unwrap(),
        }
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ashtray"));
        cmd.current_dir(self.home.path())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path());
        cmd
    }

    #[track_caller]
    fn run(&self, args: &[&str]) -> String {
        self.run_from(self.home.path(), args)
    }

    #[track_caller]
    fn run_from(&self, dir: &Path, args: &[&str]) -> String {
        stdout(self.command().current_dir(dir).args(args).output().unwrap())
    }

    #[track_caller]
    fn reject(&self, args: &[&str]) -> String {
        let output = self.command().args(args).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(1),
            "ashtray {args:?}: {output:?}"
        );
        String::from_utf8(output.stderr).unwrap()
    }
}

#[track_caller]
fn stdout(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn manage_a_draft_across_working_directories() {
    let user = Session::new();
    let project = tempdir().unwrap();
    user.run_from(project.path(), &["draft", "create", "billing"]);
    user.run_from(project.path(), &["system", "add", "billing", "ledger"]);

    assert_eq!(user.run(&["draft", "list"]), "billing\n");
    user.run(&["draft", "rename", "billing", "invoicing"]);
    assert_eq!(
        user.run_from(project.path(), &["draft", "list"]),
        "invoicing\n"
    );
    assert_eq!(
        user.run_from(project.path(), &["system", "list", "invoicing"]),
        "ledger\n"
    );
    user.run_from(project.path(), &["draft", "delete", "invoicing"]);
    assert_eq!(user.run(&["draft", "list"]), "");
}

#[test]
fn review_cross_system_and_local_changes_after_renaming_a_system() {
    let user = Session::new();
    user.run(&["draft", "create", "billing"]);
    for system in ["api", "ledger"] {
        user.run(&["system", "add", "billing", system]);
    }
    let removal = user.run(&[
        "change",
        "add",
        "billing",
        "ledger",
        "api",
        "removal",
        "Retire CSV",
    ]);
    let addition = user.run(&[
        "change",
        "add",
        "billing",
        "api",
        "api",
        "addition",
        "Add receipts",
    ]);
    user.run(&["system", "rename", "billing", "api", "payments"]);

    let matrix = user.run(&["draft", "show", "billing"]);
    let mut rows = matrix.lines().map(str::split_whitespace);
    for expected in [
        ["billing", "ledger", "payments"],
        ["ledger", "0/0/0", "1/0/0"],
        ["payments", ".", "0/0/1"],
    ] {
        assert!(rows.next().unwrap().eq(expected), "{matrix}");
    }
    let pair = user.run(&["draft", "show", "billing", "--pair", "payments", "ledger"]);
    assert_eq!(
        pair,
        user.run(&["draft", "show", "billing", "--pair", "ledger", "payments"])
    );
    assert!(
        pair.contains(&format!("  {}  Retire CSV\n", removal.trim())),
        "{pair}"
    );
    assert!(!pair.contains("Add receipts"), "{pair}");
    let local = user.run(&["draft", "show", "billing", "--pair", "payments", "payments"]);
    assert!(
        local.contains(&format!("  {}  Add receipts\n", addition.trim())),
        "{local}"
    );
}

#[test]
fn revise_a_change_to_remove_a_system_from_the_proposal() {
    let user = Session::new();
    user.run(&["draft", "create", "billing"]);
    user.run(&["system", "add", "billing", "ledger"]);
    user.run(&["system", "add", "billing", "exporter"]);
    let id = user.run(&[
        "change",
        "add",
        "billing",
        "ledger",
        "exporter",
        "removal",
        "Retire the nightly export",
    ]);
    let id = id.trim();

    let diagnostic = user.reject(&["system", "delete", "billing", "exporter"]);
    assert!(
        diagnostic.contains(&format!("used by {id}")),
        "{diagnostic}"
    );

    user.run(&[
        "change",
        "edit",
        "billing",
        id,
        "--pair",
        "ledger",
        "ledger",
        "--kind",
        "modification",
        "--text",
        "Include currency in ledger records",
    ]);
    user.run(&["system", "delete", "billing", "exporter"]);
    assert_eq!(user.run(&["system", "list", "billing"]), "ledger\n");
    let details = user.run(&["draft", "show", "billing", "--pair", "ledger", "ledger"]);
    assert!(
        details.contains(&format!(
            "Modifications\n  {id}  Include currency in ledger records\n"
        )),
        "{details}"
    );
}

#[test]
fn two_terminals_can_add_changes_to_the_same_draft() {
    let user = Session::new();
    user.run(&["draft", "create", "checkout"]);
    user.run(&["system", "add", "checkout", "payments"]);

    let statements = ["Retry expired authorizations", "Record the settlement date"];
    let writers = statements.map(|statement| {
        user.command()
            .args([
                "change",
                "add",
                "checkout",
                "payments",
                "payments",
                "modification",
                statement,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    });
    let ids = writers.map(|writer| stdout(writer.wait_with_output().unwrap()));
    assert_ne!(ids[0], ids[1]);

    let details = user.run(&[
        "draft", "show", "checkout", "--pair", "payments", "payments",
    ]);
    for (id, statement) in ids.iter().zip(statements) {
        assert!(
            details.contains(&format!("  {}  {statement}\n", id.trim())),
            "{details}"
        );
    }
    assert!(user.run(&["draft", "show", "checkout"]).contains("0/2/0"));

    user.run(&["change", "delete", "checkout", "c2"]);
    let next = user.run(&[
        "change",
        "add",
        "checkout",
        "payments",
        "payments",
        "addition",
        "Send settlement receipts",
    ]);
    assert_eq!(next.trim(), "c3");
    let updated = user.run(&[
        "draft", "show", "checkout", "--pair", "payments", "payments",
    ]);
    assert!(!updated.contains("  c2  "), "{updated}");
    assert!(
        updated.contains("  c3  Send settlement receipts\n"),
        "{updated}"
    );
}
