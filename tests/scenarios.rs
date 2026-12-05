use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};
use unicode_width::UnicodeWidthStr;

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
            .env("NO_COLOR", "1")
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path());
        cmd
    }

    #[track_caller]
    fn run(&self, args: &[&str]) -> String {
        self.run_from(self.home.path(), args)
    }

    #[track_caller]
    fn draft_overview(&self, args: &[&str]) -> String {
        let output = self
            .command()
            .args(["draft", "show"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert_width(&text, 6 * 40 + 5 * 2);
        text
    }

    #[track_caller]
    fn observation(&self, args: &[&str]) -> String {
        stdout(
            self.command()
                .arg("observation")
                .args(args)
                .output()
                .unwrap(),
        )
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
        read_output(output.stderr)
    }
}

#[track_caller]
fn stdout(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    read_output(output.stdout)
}

#[track_caller]
fn read_output(bytes: Vec<u8>) -> String {
    let text = String::from_utf8(bytes).unwrap();
    assert_width(&text, 80);
    text
}

#[track_caller]
fn assert_width(text: &str, width: usize) {
    for line in text.lines() {
        assert!(
            line.width() <= width,
            "line exceeds {width} columns: {line:?}"
        );
    }
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn manage_a_draft_across_working_directories() {
    let user = Session::new();
    let project = tempdir().unwrap();
    user.run_from(project.path(), &["draft", "create", "billing"]);
    assert_eq!(
        user.draft_overview(&["billing"]),
        "billing\nNo systems in this draft.\n"
    );
    user.run_from(project.path(), &["system", "add", "billing", "ledger"]);
    assert_eq!(
        user.draft_overview(&["billing"]),
        "billing\nNo proposed changes.\n"
    );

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
fn replace_a_proposal_and_continue_from_its_supplied_change_id() {
    let user = Session::new();
    let original = r#"{
  "systems": ["api"],
  "changes": [{"id": 25, "pair": ["api", "api"], "kind": "removal", "text": "Retire CSV"}],
  "next_change_id": 26
}"#;
    assert_eq!(
        user.run(&["draft", "set", "billing", "--json", original]),
        ""
    );
    assert_eq!(user.run(&["draft", "list"]), "billing\n");

    let replacement = r#"{
  "next_change_id": 12,
  "systems": ["ledger"],
  "changes": [{"id": 7, "pair": ["ledger", "ledger"], "kind": "addition", "text": "Record payments"}]
}"#;
    assert_eq!(
        user.run(&["draft", "set", "billing", "--json", replacement]),
        ""
    );
    let save = user.home.path().join(".ashtray/billing.json");
    assert_eq!(fs::read_to_string(save).unwrap(), replacement);
    assert_eq!(user.run(&["system", "list", "billing"]), "ledger\n");
    assert_eq!(user.run(&["layer", "list", "billing"]), "main\n");
    let pair = user.run(&["draft", "show", "billing", "--pair", "ledger", "ledger"]);
    assert!(
        words(&pair).contains("main c7 Record payments References (none)"),
        "{pair}"
    );
    let next = user.run(&[
        "change",
        "add",
        "billing",
        "ledger",
        "ledger",
        "addition",
        "Record refunds",
    ]);
    assert_eq!(next, "c12\n");
    let overview = user.draft_overview(&["billing"]);
    assert!(
        words(&overview).ends_with(concat!(
            "ledger ledger addition main Record payments ",
            "ledger ledger addition main Record refunds",
        )),
        "{overview}"
    );
}

#[test]
fn restore_a_damaged_draft_from_standard_input() {
    let user = Session::new();
    user.run(&["draft", "create", "billing"]);
    let save = user.home.path().join(".ashtray/billing.json");
    fs::write(&save, b"{").unwrap();

    let replacement = "{\"systems\":[\"ledger\"],\"changes\":[],\"next_change_id\":1}\n";
    let backup = user.home.path().join("backup.json");
    fs::write(&backup, replacement).unwrap();
    let output = user
        .command()
        .args(["draft", "set", "billing", "--json", "-"])
        .stdin(fs::File::open(backup).unwrap())
        .output()
        .unwrap();
    assert_eq!(stdout(output), "");
    assert_eq!(fs::read_to_string(save).unwrap(), replacement);
    assert_eq!(user.run(&["system", "list", "billing"]), "ledger\n");
}

#[test]
fn keep_the_saved_proposal_when_a_replacement_is_invalid() {
    let user = Session::new();
    user.run(&["draft", "create", "billing"]);
    user.run(&["system", "add", "billing", "ledger"]);
    let save = user.home.path().join(".ashtray/billing.json");
    let original = fs::read(&save).unwrap();

    for invalid in [
        "{",
        r#"{"systems":[],"changes":[]}"#,
        r#"{"systems":[],"changes":[],"next_change_id":0}"#,
    ] {
        let diagnostic = user.reject(&["draft", "set", "billing", "--json", invalid]);
        assert!(!diagnostic.is_empty());
        assert_eq!(fs::read(&save).unwrap(), original);
    }
}

#[test]
fn review_a_stock_hold_by_system_pair_and_product_layer() {
    let user = Session::new();
    user.run(&["draft", "create", "stock-hold"]);
    for system in ["checkout", "inventory"] {
        user.run(&["system", "add", "stock-hold", system]);
    }
    user.run(&["layer", "rename", "stock-hold", "main", "technical"]);
    user.run(&["layer", "add", "stock-hold", "product"]);

    for (id, second, layer, statement) in [
        (
            "c1",
            "inventory",
            "technical",
            "Reserve the last unit for ten minutes.",
        ),
        (
            "c2",
            "inventory",
            "product",
            "The shopper has ten minutes to pay for the last unit.",
        ),
        ("c3", "checkout", "product", "Show the hold timer."),
    ] {
        let result = user.run(&[
            "change",
            "add",
            "stock-hold",
            "checkout",
            second,
            "addition",
            "--layer",
            layer,
            statement,
        ]);
        assert_eq!(result.trim(), id);
    }
    let pair = user.run(&[
        "draft",
        "show",
        "stock-hold",
        "--pair",
        "inventory",
        "checkout",
    ]);
    assert!(
        words(&pair).contains(concat!(
            "Additions technical c1 Reserve the last unit for ten minutes. ",
            "References (none) ",
            "product c2 The shopper has ten minutes to pay for the last unit."
        )),
        "{pair}"
    );
    assert!(!pair.contains("c3"), "{pair}");

    let product = user.draft_overview(&["stock-hold", "--layer", "product"]);
    assert!(
        words(&product).contains("The shopper has ten minutes to pay for the last unit.")
            && product.contains("Show the hold timer."),
        "{product}"
    );
    assert!(!product.contains("Reserve the last unit"), "{product}");
    let filtered = user.run(&[
        "draft",
        "show",
        "stock-hold",
        "--layer",
        "product",
        "--pair",
        "checkout",
        "inventory",
    ]);
    assert!(
        words(&filtered).contains("product c2 The shopper"),
        "{filtered}"
    );
    assert!(
        !filtered.contains("c1") && !filtered.contains("c3"),
        "{filtered}"
    );

    let hits = user.run(&["search", "--edge", "last unit"]);
    for row in [
        "checkout inventory addition technical c1",
        "checkout inventory addition product c2",
    ] {
        assert!(words(&hits).contains(row), "{hits}");
    }
    assert!(!hits.contains("c3"), "{hits}");
}

#[test]
fn move_a_change_between_layers_before_retiring_a_layer() {
    let user = Session::new();
    user.run(&["draft", "create", "release"]);
    user.run(&["system", "add", "release", "api"]);
    user.run(&["layer", "rename", "release", "main", "technical"]);
    user.reject(&["layer", "delete", "release", "technical"]);
    let add = [
        "change",
        "add",
        "release",
        "api",
        "api",
        "addition",
        "Publish receipts",
    ];
    assert_eq!(user.run(&add), "c1\n");
    user.run(&["layer", "add", "release", "product"]);
    assert!(user.reject(&add).contains("--layer"));
    user.reject(&[&add[..], &["--layer", "missing"]].concat());
    user.reject(&["draft", "show", "release", "--layer", "missing"]);
    user.reject(&["change", "edit", "release", "c1", "--layer", "missing"]);
    user.reject(&["layer", "add", "release", "product"]);
    user.reject(&["layer", "rename", "release", "technical", "product"]);
    user.run(&["layer", "rename", "release", "technical", "engineering"]);
    assert_eq!(
        user.run(&["layer", "list", "release"]),
        "engineering\nproduct\n"
    );
    let hits = user.draft_overview(&["release", "--layer", "engineering"]);
    assert!(
        words(&hits).contains("engineering Publish receipts"),
        "{hits}"
    );
    user.reject(&["layer", "delete", "release", "engineering"]);

    user.run(&["change", "edit", "release", "c1", "--layer", "product"]);
    let previous = user.draft_overview(&["release", "--layer", "engineering"]);
    assert!(previous.contains("No proposed changes."), "{previous}");
    user.run(&["layer", "delete", "release", "engineering"]);
    assert_eq!(user.run(&["layer", "list", "release"]), "product\n");
    assert_eq!(user.run(&add), "c2\n");
    let entries = user.draft_overview(&["release"]);
    assert_eq!(
        words(&entries).matches("product Publish receipts").count(),
        2,
        "{entries}"
    );
}

#[test]
fn restore_a_layered_draft_and_reject_inconsistent_layer_fields() {
    let user = Session::new();
    let restored = r#"{
      "systems": ["api"],
      "layers": ["product", "technical"],
      "changes": [
        {"id": 9, "pair": ["api", "api"], "kind": "addition", "layer": "product", "text": "Show receipts"}
      ],
      "next_change_id": 12
    }"#;
    user.run(&["draft", "set", "billing", "--json", restored]);
    let save = user.home.path().join(".ashtray/billing.json");
    for invalid in [
        restored.replace(r#""layers": ["product", "technical"],"#, ""),
        restored.replace(r#""layer": "product","#, ""),
        restored.replace(r#"["product", "technical"]"#, "[]"),
        restored.replace(r#"["product", "technical"]"#, r#"["product", "product"]"#),
        restored.replace(r#"["product", "technical"]"#, r#"["product", "API"]"#),
        restored.replace(r#""layer": "product""#, r#""layer": "missing""#),
    ] {
        user.reject(&["draft", "set", "billing", "--json", &invalid]);
        assert_eq!(fs::read_to_string(&save).unwrap(), restored);
    }
    let details = user.run(&[
        "draft", "show", "billing", "--layer", "product", "--pair", "api", "api",
    ]);
    assert!(
        words(&details).contains("product c9 Show receipts"),
        "{details}"
    );
}

#[test]
fn read_a_long_layer_name_alongside_a_large_change_id() {
    let user = Session::new();
    let layer = "capacity".repeat(8);
    let statement = "確認".repeat(50);
    let id = u64::MAX - 1;
    let draft = serde_json::json!({
        "systems": ["api"], "layers": [layer], "next_change_id": u64::MAX,
        "changes": [{"id": id, "pair": ["api", "api"], "kind": "addition", "layer": layer, "text": statement}],
    });
    user.run(&["draft", "set", "billing", "--json", &draft.to_string()]);
    let detail = user.run(&["draft", "show", "billing", "--pair", "api", "api"]);
    let compact: String = detail.split_whitespace().collect();
    assert!(
        compact.contains(&format!("{layer}c{id}{statement}")),
        "{detail}"
    );
}

#[test]
fn review_cross_system_and_local_changes_after_renaming_a_system() {
    let user = Session::new();
    user.run(&["draft", "create", "billing"]);
    for system in ["api", "ledger"] {
        user.run(&["system", "add", "billing", system]);
    }
    user.run(&[
        "change",
        "add",
        "billing",
        "ledger",
        "api",
        "modification",
        "Send the currency",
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
    let removal = user.run(&[
        "change",
        "add",
        "billing",
        "api",
        "ledger",
        "removal",
        "Retire CSV",
    ]);
    user.run(&["system", "rename", "billing", "api", "payments"]);

    assert_eq!(
        user.draft_overview(&["billing"]),
        concat!(
            "billing\n",
            "System A  System B  Kind          Layer  Objective          References\n",
            "ledger    payments  removal       main   Retire CSV\n",
            "ledger    payments  modification  main   Send the currency\n",
            "payments  payments  addition      main   Add receipts\n",
        )
    );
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

    let statement = "Include the currency in each ledger record so the billing team can reconcile payments in the original currency.";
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
        statement,
    ]);
    user.run(&["system", "delete", "billing", "exporter"]);
    assert_eq!(user.run(&["system", "list", "billing"]), "ledger\n");
    let details = user.run(&["draft", "show", "billing", "--pair", "ledger", "ledger"]);
    assert!(
        words(&details).contains(&format!("Modifications main {id} {statement}")),
        "{details}"
    );
    let overview = user.draft_overview(&["billing"]);
    assert_eq!(
        words(&overview),
        format!(
            "billing System A System B Kind Layer Objective References ledger ledger modification main {statement}"
        )
    );
}

#[test]
fn read_wide_changes_in_a_draft_overview() {
    let user = Session::new();
    let first = "1".repeat(41);
    let second = "2".repeat(41);
    let layer = "3".repeat(41);
    let objective = "界".repeat(21);
    let references = "4".repeat(41);
    let draft = serde_json::json!({
        "systems": [first, second],
        "layers": [layer],
        "next_change_id": 2,
        "changes": [{
            "id": 1, "pair": [first, second], "kind": "addition", "layer": layer,
            "text": objective, "references": references
        }]
    });
    user.run(&["draft", "set", "capacity", "--json", &draft.to_string()]);

    let overview = user.draft_overview(&["capacity"]);
    let first_row = overview.lines().nth(2).unwrap();
    assert_eq!(
        first_row
            .split_whitespace()
            .map(UnicodeWidthStr::width)
            .collect::<Vec<_>>(),
        [40, 40, 8, 40, 40, 40],
        "{overview}"
    );
    let assert_complete = |display: &str| {
        for (marker, count) in [('1', 41), ('2', 41), ('3', 41), ('界', 21), ('4', 41)] {
            assert_eq!(display.matches(marker).count(), count, "{display}");
        }
    };
    assert_complete(&overview);

    #[cfg(target_os = "macos")]
    {
        let mut terminal = Command::new("/usr/bin/script")
            .args([
                "-q",
                "/dev/null",
                "/bin/sh",
                "-c",
                "stty cols 60 rows 24 && exec \"$@\"",
                "ashtray-test",
                env!("CARGO_BIN_EXE_ashtray"),
                "draft",
                "show",
                "capacity",
            ])
            .current_dir(user.home.path())
            .env("HOME", user.home.path())
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Keep the input pipe open so the terminal receives no EOF control character.
        let _input = terminal.stdin.take();
        let output = terminal.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let narrow = String::from_utf8(output.stdout).unwrap();
        assert_width(&narrow, 60);
        assert_complete(&narrow);
    }
}

#[test]
fn review_and_revise_the_references_for_a_change() {
    let user = Session::new();
    user.run(&["draft", "create", "receipts"]);
    user.run(&["system", "add", "receipts", "api"]);
    let references = "src/receipts.rs\nPOST /receipts";
    let id = user.run(&[
        "change",
        "add",
        "receipts",
        "api",
        "api",
        "addition",
        "--references",
        references,
        "Issue a receipt after settlement.",
    ]);
    assert_eq!(id, "c1\n");

    let overview = user.draft_overview(&["receipts"]);
    assert_eq!(
        words(&overview),
        concat!(
            "receipts System A System B Kind Layer Objective References ",
            "api api addition main Issue a receipt after settlement. src/receipts.rs POST /receipts",
        )
    );
    let lines: Vec<_> = overview.lines().collect();
    let references_column = lines[1].find("References").unwrap();
    assert_eq!(&lines[2][references_column..], "src/receipts.rs");
    assert_eq!(&lines[3][references_column..], "POST /receipts");

    let detail = ["draft", "show", "receipts", "--pair", "api", "api"];
    let pair = user.run(&detail);
    assert!(
        words(&pair).contains("c1 Issue a receipt after settlement. References"),
        "{pair}"
    );
    let mut lines = pair.lines().map(str::trim);
    assert!(lines.any(|line| line == "References"), "{pair}");
    assert_eq!(lines.next(), Some("src/receipts.rs"), "{pair}");
    assert_eq!(lines.next(), Some("POST /receipts"), "{pair}");

    let hits = user.run(&["search", "--edge", "after settlement"]);
    assert!(hits.contains("Issue a receipt"), "{hits}");
    assert!(!hits.contains("src/receipts.rs"), "{hits}");
    let hits = user.run(&["search", "--edge", "post /receipts"]);
    assert!(
        words(&hits).contains(
            "c1 Issue a receipt after settlement. References src/receipts.rs POST /receipts"
        ),
        "{hits}"
    );

    let objective = "Issue an itemized receipt after settlement.";
    user.run(&["change", "edit", "receipts", "c1", "--objective", objective]);
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(user.home.path().join(".ashtray/receipts.json")).unwrap())
            .unwrap();
    assert_eq!(saved["changes"][0]["text"], objective);
    assert_eq!(saved["changes"][0]["references"], references);

    user.run(&[
        "change",
        "edit",
        "receipts",
        "c1",
        "--references",
        "src/export.rs",
    ]);
    let pair = user.run(&detail);
    assert!(
        words(&pair).contains(&format!("c1 {objective} References src/export.rs")),
        "{pair}"
    );
    assert!(!pair.contains("src/receipts.rs"), "{pair}");

    user.run(&["change", "edit", "receipts", "c1", "--references", ""]);
    let pair = user.run(&detail);
    assert!(
        words(&pair).contains(&format!("c1 {objective} References (none)")),
        "{pair}"
    );
    assert_eq!(
        user.run(&["search", "--edge", "src/export.rs"]),
        "No matches.\n"
    );
}

#[test]
fn restore_references_and_keep_the_draft_if_references_are_invalid() {
    let user = Session::new();
    let mut draft = serde_json::json!({
        "systems": ["api"],
        "layers": ["main"],
        "changes": [{
            "id": 1, "pair": ["api", "api"], "kind": "addition", "layer": "main",
            "text": "Publish receipts", "references": "src/receipts.rs\nPOST /receipts"
        }],
        "next_change_id": 2,
    });
    let original = draft.to_string();
    user.run(&["draft", "set", "billing", "--json", &original]);
    let pair = user.run(&["draft", "show", "billing", "--pair", "api", "api"]);
    assert!(
        words(&pair).contains("Publish receipts References src/receipts.rs POST /receipts"),
        "{pair}"
    );

    let save = user.home.path().join(".ashtray/billing.json");
    for separator in ['\t', '\r', '\u{1b}', '\u{2028}', '\u{2029}'] {
        let invalid = format!("src/receipts.rs{separator}POST /receipts");
        user.reject(&["change", "edit", "billing", "c1", "--references", &invalid]);
        assert_eq!(fs::read_to_string(&save).unwrap(), original);

        draft["changes"][0]["references"] = invalid.into();
        user.reject(&["draft", "set", "billing", "--json", &draft.to_string()]);
        assert_eq!(fs::read_to_string(&save).unwrap(), original);
    }
    user.reject(&[
        "change",
        "add",
        "billing",
        "api",
        "api",
        "addition",
        "--references",
        "src/receipts.rs\tPOST /receipts",
        "Publish copies of receipts",
    ]);
    assert_eq!(fs::read_to_string(&save).unwrap(), original);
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
    let overview = user.draft_overview(&["checkout"]);
    for (id, statement) in ids.iter().zip(statements) {
        assert!(
            details.contains(&format!("  {}  {statement}\n", id.trim())),
            "{details}"
        );
        assert!(
            words(&overview).contains(&format!("payments payments modification main {statement}")),
            "{overview}"
        );
    }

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

#[test]
fn manage_an_observation_independently_of_a_draft_with_the_same_name() {
    let user = Session::new();
    user.run(&["draft", "create", "commerce"]);
    user.run(&["system", "add", "commerce", "ledger"]);
    assert_eq!(user.observation(&["list"]), "");
    user.observation(&["create", "commerce"]);
    assert_eq!(
        user.observation(&["show", "commerce"]),
        "commerce\nNo systems in this observation.\n"
    );
    user.observation(&["system", "add", "commerce", "checkout"]);
    assert_eq!(
        user.observation(&["show", "commerce"]),
        "commerce\nNo recorded connections.\n"
    );
    assert_eq!(
        user.observation(&["system", "list", "commerce"]),
        "checkout\n"
    );

    user.observation(&["rename", "commerce", "storefront"]);
    assert_eq!(user.observation(&["list"]), "storefront\n");
    assert_eq!(user.run(&["draft", "list"]), "commerce\n");
    user.observation(&["delete", "storefront"]);
    assert_eq!(user.observation(&["list"]), "");
    assert_eq!(user.run(&["system", "list", "commerce"]), "ledger\n");
}

#[test]
fn record_multiple_connections_and_move_one_to_a_local_pair() {
    let user = Session::new();
    user.observation(&["create", "commerce"]);
    for system in ["checkout", "payments"] {
        user.observation(&["system", "add", "commerce", system]);
    }
    let first = user.observation(&[
        "connection",
        "add",
        "commerce",
        "checkout",
        "payments",
        "Send request",
    ]);
    let second = user.observation(&[
        "connection",
        "add",
        "commerce",
        "payments",
        "checkout",
        "Send receipt",
    ]);
    assert_eq!((first.trim(), second.trim()), ("c1", "c2"));

    assert_eq!(
        user.observation(&["show", "commerce"]),
        concat!(
            "commerce\n",
            "System A  System B  ID  Description\n",
            "checkout  payments  c1  Send request\n",
            "checkout  payments  c2  Send receipt\n",
        )
    );
    let pair = user.observation(&["show", "commerce", "--pair", "checkout", "payments"]);
    assert_eq!(
        pair,
        user.observation(&["show", "commerce", "--pair", "payments", "checkout"])
    );
    assert!(
        pair.contains("c1  Send request") && pair.contains("c2  Send receipt"),
        "{pair}"
    );

    user.observation(&["system", "rename", "commerce", "checkout", "shop"]);
    let diagnostic = user.reject(&["observation", "system", "delete", "commerce", "shop"]);
    assert!(diagnostic.contains("c1"), "{diagnostic}");
    user.observation(&[
        "connection",
        "edit",
        "commerce",
        "c1",
        "--pair",
        "payments",
        "payments",
        "--description",
        "Validate request",
    ]);
    let local = user.observation(&["show", "commerce", "--pair", "payments", "payments"]);
    assert!(local.contains("c1  Validate request"), "{local}");
    let cross = user.observation(&["show", "commerce", "--pair", "shop", "payments"]);
    assert!(
        cross.contains("c2  Send receipt") && !cross.contains("c1"),
        "{cross}"
    );

    user.observation(&["connection", "delete", "commerce", "c2"]);
    user.observation(&["system", "delete", "commerce", "shop"]);
    assert_eq!(
        user.observation(&["system", "list", "commerce"]),
        "payments\n"
    );
    let next = user.observation(&[
        "connection",
        "add",
        "commerce",
        "payments",
        "payments",
        "Log receipt",
    ]);
    assert_eq!(next, "c3\n");
}

#[test]
fn read_a_long_observation_in_the_overview_and_pair_detail() {
    let user = Session::new();
    let name = "example-".repeat(8);
    let system = "boundary".repeat(8);
    let description = "確認".repeat(65);
    user.observation(&["create", &name]);
    user.observation(&["system", "add", &name, &system]);
    user.observation(&["connection", "add", &name, &system, &system, &description]);

    let overview = user.observation(&["show", &name]);
    let detail = user.observation(&["show", &name, "--pair", &system, &system]);
    let heading = format!("{name}{system}x{system}");
    assert!(
        detail
            .split_whitespace()
            .collect::<String>()
            .starts_with(&heading),
        "{detail}"
    );
    for display in [overview, detail] {
        let displayed_text: String = display.chars().filter(|c| !c.is_ascii()).collect();
        assert_eq!(displayed_text, description, "{display}");
    }
}

#[test]
fn read_usage_and_diagnostics_for_long_command_lines() {
    let user = Session::new();
    let help = user.observation(&["connection", "edit", "--help"]);
    assert!(
        help.contains("--description") && help.contains("<ID>"),
        "{help}"
    );

    let name = "界".repeat(100);
    let invalid_name = user.reject(&["draft", "create", &name]);
    assert!(invalid_name.contains("invalid name"), "{invalid_name}");
    let output = user.command().arg(format!("{name}\tend")).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    let invalid_command = read_output(output.stderr);
    assert!(invalid_command.contains("subcommand"), "{invalid_command}");
    assert!(invalid_command.contains("\\tend"), "{invalid_command}");
    for diagnostic in [invalid_name, invalid_command] {
        assert!(
            diagnostic
                .split_whitespace()
                .collect::<String>()
                .contains(&name),
            "{diagnostic}"
        );
    }
}

#[test]
fn restore_an_observation_and_keep_it_when_a_replacement_is_invalid() {
    let user = Session::new();
    user.observation(&["create", "commerce"]);
    let save = user.home.path().join(".ashtray/observations/commerce.json");
    fs::write(&save, b"{").unwrap();

    let restored = r#"{
  "systems": ["checkout", "payments"],
  "connections": [
    {"id": 3, "pair": ["payments", "payments"], "description": "Record payment"},
    {"id": 10, "pair": ["checkout", "payments"], "description": "Send refund"},
    {"id": 5, "pair": ["checkout", "payments"], "description": "Send receipt"}
  ],
  "next_connection_id": 12
}"#;
    let backup = user.home.path().join("backup.json");
    fs::write(&backup, restored).unwrap();
    let output = user
        .command()
        .args(["observation", "set", "commerce", "--json", "-"])
        .stdin(fs::File::open(backup).unwrap())
        .output()
        .unwrap();
    assert_eq!(stdout(output), "");
    assert_eq!(fs::read_to_string(&save).unwrap(), restored);
    assert_eq!(
        user.observation(&["show", "commerce"]),
        concat!(
            "commerce\n",
            "System A  System B  ID   Description\n",
            "checkout  payments  c5   Send receipt\n",
            "checkout  payments  c10  Send refund\n",
            "payments  payments  c3   Record payment\n",
        )
    );

    for invalid in [
        restored.replace(r#""id": 5"#, r#""id": 12"#),
        restored.replace(
            r#""pair": ["checkout", "payments"]"#,
            r#""pair": ["payments", "checkout"]"#,
        ),
        restored.replace(
            r#""pair": ["checkout", "payments"]"#,
            r#""pair": ["checkout", "ledger"]"#,
        ),
        restored.replace("Send receipt", "  "),
        restored.replace(r#""description":"#, r#""kind": "addition", "description":"#),
    ] {
        assert!(
            !user
                .reject(&["observation", "set", "commerce", "--json", &invalid])
                .is_empty()
        );
        assert_eq!(fs::read_to_string(&save).unwrap(), restored);
    }
    let details = user.observation(&["show", "commerce", "--pair", "payments", "checkout"]);
    assert!(details.contains("c5  Send receipt"), "{details}");
    let next = user.observation(&[
        "connection",
        "add",
        "commerce",
        "checkout",
        "payments",
        "Send request",
    ]);
    assert_eq!(next, "c12\n");
}

#[test]
fn browse_saved_records_and_find_them_by_part_of_a_name() {
    let user = Session::new();
    assert_eq!(user.run(&["search"]), "No matches.\n");
    user.observation(&["create", "orders"]);
    user.run(&["draft", "create", "shipping"]);
    user.run(&["draft", "create", "orders"]);
    user.observation(&["create", "billing"]);

    assert_eq!(
        user.run(&["search"]),
        "observation billing\ndraft orders\nobservation orders\ndraft shipping\n"
    );
    assert_eq!(
        user.run(&["search", "--title", "RDE"]),
        "draft orders\nobservation orders\n"
    );
    user.observation(&["rename", "orders", "dispatch"]);
    assert_eq!(user.run(&["search", "--title", "rde"]), "draft orders\n");
    assert_eq!(user.run(&["search", "--title", ".*"]), "No matches.\n");
}

#[test]
fn search_objectives_and_observation_descriptions_in_their_show_order() {
    let user = Session::new();
    let draft = r#"{
      "systems": ["api", "ledger"],
      "changes": [
        {"id": 1, "pair": ["api", "ledger"], "kind": "addition", "text": "Install v1.2"},
        {"id": 2, "pair": ["api", "ledger"], "kind": "removal", "text": "Retire V1.2"},
        {"id": 3, "pair": ["api", "ledger"], "kind": "addition", "text": "Install v1x2"}
      ],
      "next_change_id": 4
    }"#;
    let observation = r#"{
      "systems": ["api", "ledger"],
      "connections": [
        {"id": 10, "pair": ["api", "ledger"], "description": "Receives V1.2"},
        {"id": 2, "pair": ["api", "ledger"], "description": "Sends v1.2"}
      ],
      "next_connection_id": 11
    }"#;
    user.run(&["draft", "set", "billing", "--json", draft]);
    user.observation(&["set", "billing", "--json", observation]);

    let results = user.run(&["search", "--edge", "v1.2"]);
    assert_eq!(
        results.split_whitespace().collect::<Vec<_>>().join(" "),
        concat!(
            "draft billing System A System B Kind Layer ID Objective ",
            "api ledger removal main c2 Retire V1.2 api ledger addition main c1 Install v1.2 ",
            "observation billing System A System B ID Description ",
            "api ledger c2 Sends v1.2 api ledger c10 Receives V1.2"
        )
    );
    assert_eq!(user.run(&["search", "--edge", "ledger"]), "No matches.\n");

    user.observation(&["rename", "billing", "invoicing"]);
    let scoped = user.run(&[
        "search",
        "--regex",
        "--title",
        "^inv.*ING$",
        "--edge",
        r"\bSENDS\s+V1\.2$",
    ]);
    assert!(scoped.starts_with("observation invoicing\n"), "{scoped}");
    assert!(scoped.contains("c2  Sends v1.2"), "{scoped}");
    assert!(!scoped.contains("Receives"), "{scoped}");

    let revised = "The settlement report now includes an audit entry for each receipt sent to the customer after approval.";
    user.run(&["change", "edit", "billing", "c1", "--text", revised]);
    let wrapped = user.run(&["search", "--edge", revised]);
    assert!(
        wrapped
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .ends_with(revised),
        "{wrapped}"
    );
}

#[test]
fn read_available_hits_when_one_record_is_damaged() {
    let user = Session::new();
    user.run(&["draft", "create", "archive"]);
    fs::write(user.home.path().join(".ashtray/archive.json"), b"{").unwrap();
    user.observation(&["create", "billing"]);
    user.observation(&["system", "add", "billing", "ledger"]);
    user.observation(&[
        "connection",
        "add",
        "billing",
        "ledger",
        "ledger",
        "Saves receipt",
    ]);

    let output = user
        .command()
        .args(["search", "--edge", "receipt"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let hits = String::from_utf8(output.stdout).unwrap();
    assert!(
        hits.contains("observation billing") && hits.contains("Saves receipt"),
        "{hits}"
    );
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert!(
        diagnostic.contains("archive") && diagnostic.contains("incomplete"),
        "{diagnostic}"
    );
    assert_eq!(
        user.run(&["search", "--title", "archive"]),
        "draft archive\n"
    );
    assert_eq!(
        user.run(&["search", "--title", "billing", "--edge", "receipt"]),
        hits
    );
    for field in ["--title", "--edge"] {
        let diagnostic = user.reject(&["search", "--regex", field, "["]);
        assert!(diagnostic.contains('['), "{diagnostic}");
    }
}

#[test]
fn browse_restored_records_without_creating_store_locks() {
    let user = Session::new();
    let drafts = user.home.path().join(".ashtray");
    let observations = drafts.join("observations");
    fs::create_dir_all(&observations).unwrap();
    fs::write(
        drafts.join("billing.json"),
        r#"{"systems":[],"changes":[],"next_change_id":1}"#,
    )
    .unwrap();
    fs::write(
        observations.join("commerce.json"),
        r#"{"systems":[],"connections":[],"next_connection_id":1}"#,
    )
    .unwrap();

    assert_eq!(
        user.run(&["search"]),
        "draft billing\nobservation commerce\n"
    );
    for directory in [drafts, observations] {
        assert!(!directory.join(".lock").try_exists().unwrap());
    }
}
