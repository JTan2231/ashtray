use std::fmt::Write;

use anyhow::Result;
use comfy_table::{ContentArrangement, Table, presets::NOTHING};
use terminal_size::terminal_size_of;

use crate::model::{Draft, Kind, Matrix, Observation};

pub trait ShowMatrix: Matrix {
    fn show(&self, name: &str, pair: Option<(&str, &str)>) -> Result<String>;
    fn entry_table(&self, include: impl Fn(&str) -> bool) -> Option<Table>;

    fn overview(&self, name: &str, empty: &str) -> String {
        if self.systems().is_empty() {
            return format!("{name}\nNo systems in this {}.\n", Self::NAME);
        }
        let body = self
            .entry_table(|_| true)
            .map_or_else(|| empty.to_owned(), |table| table.trim_fmt());
        format!("{name}\n{body}\n")
    }
}

impl ShowMatrix for Draft {
    fn show(&self, name: &str, pair: Option<(&str, &str)>) -> Result<String> {
        if let Some((a, b)) = pair {
            let pair = self.system_pair(a, b)?;
            let mut output = format!("{name}  {} x {}\n", pair[0], pair[1]);
            for (kind, label) in [
                (Kind::Removal, "Removals"),
                (Kind::Modification, "Modifications"),
                (Kind::Addition, "Additions"),
            ] {
                let entries = self
                    .changes
                    .iter()
                    .filter(|c| c.pair == pair && c.kind == kind)
                    .map(|c| (c.id, c.text.as_str()));
                write_entries(&mut output, label, entries);
            }
            return Ok(output);
        }

        Ok(self.overview(name, "No proposed changes."))
    }

    fn entry_table(&self, include: impl Fn(&str) -> bool) -> Option<Table> {
        let mut changes: Vec<_> = self.changes.iter().filter(|c| include(&c.text)).collect();
        if changes.is_empty() {
            return None;
        }
        changes.sort_unstable_by_key(|c| (&c.pair, c.kind, c.id));

        let mut table = overview_table(&["System A", "System B", "Kind", "ID", "Proposed change"]);
        for change in changes {
            let [a, b] = &change.pair;
            let kind = match change.kind {
                Kind::Removal => "removal",
                Kind::Modification => "modification",
                Kind::Addition => "addition",
            };
            table.add_row([a, b, kind, &format!("c{}", change.id), &change.text]);
        }
        Some(table)
    }
}

impl ShowMatrix for Observation {
    fn show(&self, name: &str, pair: Option<(&str, &str)>) -> Result<String> {
        if let Some((a, b)) = pair {
            let pair = self.system_pair(a, b)?;
            let mut output = format!("{name}  {} x {}\n", pair[0], pair[1]);
            let entries = self
                .connections
                .iter()
                .filter(|c| c.pair == pair)
                .map(|c| (c.id, c.description.as_str()));
            write_entries(&mut output, "Connections", entries);
            return Ok(output);
        }

        Ok(self.overview(name, "No recorded connections."))
    }

    fn entry_table(&self, include: impl Fn(&str) -> bool) -> Option<Table> {
        let mut connections: Vec<_> = self
            .connections
            .iter()
            .filter(|c| include(&c.description))
            .collect();
        if connections.is_empty() {
            return None;
        }
        connections.sort_unstable_by_key(|c| (&c.pair, c.id));

        let mut table = overview_table(&["System A", "System B", "ID", "Description"]);
        for connection in connections {
            let [a, b] = &connection.pair;
            table.add_row([
                a,
                b,
                &format!("c{}", connection.id),
                &connection.description,
            ]);
        }
        Some(table)
    }
}

fn write_entries<'a>(
    output: &mut String,
    label: &str,
    entries: impl Iterator<Item = (u64, &'a str)>,
) {
    writeln!(output, "\n{label}").unwrap();
    let mut entries = entries.peekable();
    if entries.peek().is_none() {
        output.push_str("  (none)\n");
    }
    for (id, text) in entries {
        writeln!(output, "  c{id}  {text}").unwrap();
    }
}

fn overview_table(headers: &[&str]) -> Table {
    let width = terminal_size_of(std::io::stdout()).map_or(100, |(width, _)| width.0);
    let mut table = Table::new();
    table
        .load_style(NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(width)
        .set_header(headers);
    for column in table.column_iter_mut() {
        column.set_padding((0, 2));
    }
    table
}
