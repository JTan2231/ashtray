use std::fmt::Write;

use anyhow::Result;
use comfy_table::{ContentArrangement, Table, presets::NOTHING};
use terminal_size::terminal_size_of;

use crate::model::{Change, Draft, Kind, Matrix, Observation};
use crate::output::{MAX_WIDTH, write_wrapped};

impl Draft {
    pub fn show(
        &self,
        name: &str,
        pair: Option<(&str, &str)>,
        layer: Option<&str>,
    ) -> Result<String> {
        if let Some(layer) = layer {
            self.require_layer(layer)?;
        }
        let in_layer = |c: &Change| layer.is_none_or(|layer| c.layer == layer);
        if let Some((a, b)) = pair {
            let pair = self.system_pair(a, b)?;
            let mut output = heading(name, Some(&pair), layer);
            let mut changes: Vec<_> = self
                .changes
                .iter()
                .filter(|c| c.pair == pair && in_layer(c))
                .collect();
            changes.sort_unstable_by_key(|c| c.id);
            let width = changes.iter().map(|c| c.layer.len()).max().unwrap_or(0);
            for (kind, label) in [
                (Kind::Removal, "Removals"),
                (Kind::Modification, "Modifications"),
                (Kind::Addition, "Additions"),
            ] {
                let entries = changes
                    .iter()
                    .filter(|c| c.kind == kind)
                    .map(|c| (format!("{:<width$}  c{}", c.layer, c.id), c.text.as_str()));
                write_entries(&mut output, label, entries);
            }
            return Ok(output);
        }

        let empty = if self.systems.is_empty() {
            "No systems in this draft."
        } else {
            "No proposed changes."
        };
        Ok(overview(
            heading(name, None, layer),
            self.entry_table(in_layer),
            empty,
        ))
    }

    pub fn entry_table(&self, include: impl Fn(&Change) -> bool) -> Option<Table> {
        let mut changes: Vec<_> = self.changes.iter().filter(|c| include(c)).collect();
        if changes.is_empty() {
            return None;
        }
        changes.sort_unstable_by_key(|c| (&c.pair, c.kind, c.id));

        let mut table = overview_table(&[
            "System A",
            "System B",
            "Kind",
            "Layer",
            "ID",
            "Proposed change",
        ]);
        for change in changes {
            let [a, b] = &change.pair;
            let kind = match change.kind {
                Kind::Removal => "removal",
                Kind::Modification => "modification",
                Kind::Addition => "addition",
            };
            table.add_row([
                a,
                b,
                kind,
                &change.layer,
                &format!("c{}", change.id),
                &change.text,
            ]);
        }
        Some(table)
    }
}

impl Observation {
    pub fn show(&self, name: &str, pair: Option<(&str, &str)>) -> Result<String> {
        if let Some((a, b)) = pair {
            let pair = self.system_pair(a, b)?;
            let mut output = heading(name, Some(&pair), None);
            let entries = self
                .connections
                .iter()
                .filter(|c| c.pair == pair)
                .map(|c| (format!("c{}", c.id), c.description.as_str()));
            write_entries(&mut output, "Connections", entries);
            return Ok(output);
        }

        let empty = if self.systems.is_empty() {
            "No systems in this observation."
        } else {
            "No recorded connections."
        };
        Ok(overview(
            heading(name, None, None),
            self.entry_table(|_| true),
            empty,
        ))
    }

    pub fn entry_table(&self, include: impl Fn(&str) -> bool) -> Option<Table> {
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

fn heading(name: &str, pair: Option<&[String; 2]>, layer: Option<&str>) -> String {
    let mut title = name.to_owned();
    if let Some([a, b]) = pair {
        write!(title, "  {a} x {b}").unwrap();
    }
    if let Some(layer) = layer {
        write!(title, "  layer {layer}").unwrap();
    }
    let mut output = String::new();
    write_wrapped(&mut output, &title, "");
    output
}

fn overview(mut output: String, table: Option<Table>, empty: &str) -> String {
    if let Some(table) = table {
        output.push_str(&table.trim_fmt());
    } else {
        output.push_str(empty);
    }
    output.push('\n');
    output
}

fn write_entries<'a>(
    output: &mut String,
    label: &str,
    entries: impl Iterator<Item = (String, &'a str)>,
) {
    writeln!(output, "\n{label}").unwrap();
    let mut entries = entries.peekable();
    if entries.peek().is_none() {
        output.push_str("  (none)\n");
    }
    for (label, text) in entries {
        let prefix = format!("  {label}  ");
        // Leave enough room for a full UTF-8 character on every text line.
        if prefix.len() + 4 > usize::from(MAX_WIDTH) {
            write_wrapped(output, label.trim_end(), "  ");
            write_wrapped(output, text, "    ");
        } else {
            write_wrapped(output, text, &prefix);
        }
    }
}

fn overview_table(headers: &[&str]) -> Table {
    let width =
        terminal_size_of(std::io::stdout()).map_or(MAX_WIDTH, |(width, _)| width.0.min(MAX_WIDTH));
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
