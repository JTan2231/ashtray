use std::collections::BTreeMap;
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

        Ok(observation_matrix(name, self))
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

fn observation_matrix(name: &str, observation: &Observation) -> String {
    let systems = &observation.systems;
    if systems.is_empty() {
        return format!("{name}\nNo systems in this observation.\n");
    }

    let mut counts = BTreeMap::<(&str, &str), usize>::new();
    for connection in &observation.connections {
        let [a, b] = &connection.pair;
        *counts.entry((a, b)).or_default() += 1;
    }

    let mut widths: BTreeMap<_, _> = systems.iter().map(|s| (s.as_str(), s.len())).collect();
    for ((_, b), count) in &counts {
        widths
            .entry(b)
            .and_modify(|w| *w = (*w).max(count.to_string().len()));
    }

    let row_width = systems
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(0)
        .max(name.len());
    let mut output = format!("{name:<row_width$}");
    for (system, width) in &widths {
        write!(output, "  {system:>width$}").unwrap();
    }
    output.push('\n');
    for a in systems {
        write!(output, "{a:<row_width$}").unwrap();
        for (&b, width) in &widths {
            if a.as_str() > b {
                write!(output, "  {:>width$}", ".").unwrap();
            } else {
                let count = counts.get(&(a, b)).copied().unwrap_or_default();
                write!(output, "  {count:>width$}").unwrap();
            }
        }
        output.push('\n');
    }
    output.push_str("\nCounts are recorded connections. A dot marks a mirrored pair.\n");
    output
}
