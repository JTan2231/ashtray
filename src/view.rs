use std::fmt::Write;

use anyhow::Result;
use comfy_table::{ContentArrangement, Table, presets::NOTHING};
use terminal_size::terminal_size_of;

use crate::model::{Draft, Kind, Matrix, Observation};

pub trait ShowMatrix: Matrix {
    fn show(&self, name: &str, pair: Option<(&str, &str)>) -> Result<String>;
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

        Ok(draft_overview(name, self))
    }
}

fn draft_overview(name: &str, draft: &Draft) -> String {
    if draft.systems.is_empty() {
        return format!("{name}\nNo systems in this draft.\n");
    }
    if draft.changes.is_empty() {
        return format!("{name}\nNo proposed changes.\n");
    }

    let mut changes: Vec<_> = draft.changes.iter().collect();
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
    format!("{name}\n{}\n", table.trim_fmt())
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

        Ok(observation_overview(name, self))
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

fn observation_overview(name: &str, observation: &Observation) -> String {
    if observation.systems.is_empty() {
        return format!("{name}\nNo systems in this observation.\n");
    }
    if observation.connections.is_empty() {
        return format!("{name}\nNo recorded connections.\n");
    }

    let mut connections: Vec<_> = observation.connections.iter().collect();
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
    format!("{name}\n{}\n", table.trim_fmt())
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
