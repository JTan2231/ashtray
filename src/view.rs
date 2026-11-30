use std::fmt::Write;

use anyhow::Result;
use comfy_table::{ContentArrangement, Table, presets::NOTHING};
use terminal_size::terminal_size_of;

use crate::model::{Draft, Kind};

pub fn overview(name: &str, draft: &Draft) -> String {
    if draft.systems.is_empty() {
        return format!("{name}\nNo systems in this draft.\n");
    }
    if draft.changes.is_empty() {
        return format!("{name}\nNo proposed changes.\n");
    }

    let mut changes: Vec<_> = draft.changes.iter().collect();
    changes.sort_unstable_by_key(|c| (&c.pair, c.kind, c.id));

    let mut table = Table::new();
    let width = terminal_size_of(std::io::stdout()).map_or(100, |(width, _)| width.0);
    table
        .load_style(NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(width)
        .set_header(["System A", "System B", "Kind", "ID", "Proposed change"]);
    for column in table.column_iter_mut() {
        column.set_padding((0, 2));
    }
    for change in changes {
        let [a, b] = &change.pair;
        let kind = match change.kind {
            Kind::Removal => "removal",
            Kind::Modification => "modification",
            Kind::Addition => "addition",
        };
        table.add_row([a, b, kind, &format!("c{}", change.id), &change.text]);
    }
    format!("{name}\n{}\n", table.trim_fmt())
}

pub fn pair(name: &str, draft: &Draft, a: &str, b: &str) -> Result<String> {
    let pair = draft.system_pair(a, b)?;
    let mut output = format!("{name}  {} x {}\n", pair[0], pair[1]);
    for (kind, label) in [
        (Kind::Removal, "Removals"),
        (Kind::Modification, "Modifications"),
        (Kind::Addition, "Additions"),
    ] {
        writeln!(output, "\n{label}").unwrap();
        let mut entries = draft
            .changes
            .iter()
            .filter(|c| c.pair == pair && c.kind == kind)
            .peekable();
        if entries.peek().is_none() {
            output.push_str("  (none)\n");
        }
        for change in entries {
            writeln!(output, "  c{}  {}", change.id, change.text).unwrap();
        }
    }
    Ok(output)
}
