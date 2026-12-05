use std::borrow::Cow;
use std::fmt::Write;

use anyhow::Result;
use comfy_table::{
    ColumnConstraint::Absolute, ContentArrangement, Table, Width::Fixed, presets::NOTHING,
};
use terminal_size::terminal_size_of;

use crate::model::{Change, Draft, Kind, Matrix, Observation};
use crate::output::{MAX_WIDTH, write_wrapped};

const DRAFT_COLUMN_WIDTH: u16 = 40;
const COLUMN_GAP: u16 = 2;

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
                let entries = changes.iter().filter(|c| c.kind == kind).map(|c| {
                    (
                        format!("{:<width$}  c{}", c.layer, c.id),
                        c.objective.as_str(),
                        Some(c.references.as_str()),
                    )
                });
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
            self.overview_table(in_layer),
            empty,
        ))
    }

    fn overview_table(&self, include: impl Fn(&Change) -> bool) -> Option<Table> {
        let mut changes: Vec<_> = self.changes.iter().filter(|c| include(c)).collect();
        if changes.is_empty() {
            return None;
        }
        changes.sort_unstable_by_key(|c| (&c.pair, c.kind, c.id));

        let mut table = plain_table(&[
            "System A",
            "System B",
            "Kind",
            "Layer",
            "Objective",
            "References",
        ]);
        for change in changes {
            table.add_row(change_row(change, [&change.objective, &change.references]));
        }
        fit_draft_columns(&mut table);
        Some(table)
    }

    pub fn search_table(&self, matches: impl Fn(&str) -> bool) -> Option<Table> {
        let mut changes: Vec<_> = self
            .changes
            .iter()
            .filter_map(|change| {
                let references_match = !change.references.is_empty() && matches(&change.references);
                (references_match || matches(&change.objective))
                    .then_some((change, references_match))
            })
            .collect();
        if changes.is_empty() {
            return None;
        }
        changes.sort_unstable_by_key(|(c, _)| (&c.pair, c.kind, c.id));

        let mut table =
            overview_table(&["System A", "System B", "Kind", "Layer", "ID", "Objective"]);
        for (change, show_references) in changes {
            let objective = if show_references {
                Cow::Owned(format!(
                    "{}\nReferences\n{}",
                    change.objective, change.references
                ))
            } else {
                Cow::Borrowed(change.objective.as_str())
            };
            table.add_row(change_row(
                change,
                [&format!("c{}", change.id), objective.as_ref()],
            ));
        }
        Some(table)
    }
}

fn change_row<'a>(change: &'a Change, [first, second]: [&'a str; 2]) -> [&'a str; 6] {
    let [a, b] = &change.pair;
    let kind = match change.kind {
        Kind::Removal => "removal",
        Kind::Modification => "modification",
        Kind::Addition => "addition",
    };
    [a, b, kind, &change.layer, first, second]
}

fn fit_draft_columns(table: &mut Table) {
    let widths = table.column_max_content_widths();
    let terminal =
        terminal_size_of(std::io::stdout()).map_or(usize::MAX, |(width, _)| usize::from(width.0));
    let gaps = widths.len() - 1;
    // Reserve two display columns per cell for wide characters.
    let minimum = 2;
    let gap = if terminal < widths.len() * usize::from(minimum) + gaps * usize::from(COLUMN_GAP) {
        1
    } else {
        COLUMN_GAP
    };
    let available = terminal.saturating_sub(gaps * usize::from(gap));
    let cap = (minimum..=DRAFT_COLUMN_WIDTH)
        .rev()
        .find(|&cap| {
            widths
                .iter()
                .map(|&width| usize::from(width.min(cap)))
                .sum::<usize>()
                <= available
        })
        .unwrap_or(minimum);
    for (column, width) in table.column_iter_mut().zip(widths) {
        column
            .set_padding((0, gap))
            .set_constraint(Absolute(Fixed(width.min(cap) + gap)));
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
                .map(|c| (format!("c{}", c.id), c.description.as_str(), None));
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
    entries: impl Iterator<Item = (String, &'a str, Option<&'a str>)>,
) {
    writeln!(output, "\n{label}").unwrap();
    let mut entries = entries.peekable();
    if entries.peek().is_none() {
        output.push_str("  (none)\n");
    }
    for (label, text, references) in entries {
        let prefix = format!("  {label}  ");
        // Leave enough room for a full UTF-8 character on every text line.
        if prefix.len() + 4 > usize::from(MAX_WIDTH) {
            write_wrapped(output, label.trim_end(), "  ");
            write_wrapped(output, text, "    ");
        } else {
            write_wrapped(output, text, &prefix);
        }
        if let Some(references) = references {
            output.push_str("    References\n");
            let references = if references.is_empty() {
                "(none)"
            } else {
                references
            };
            for line in references.split('\n') {
                write_wrapped(output, line, "      ");
            }
        }
    }
}

fn overview_table(headers: &[&str]) -> Table {
    let width =
        terminal_size_of(std::io::stdout()).map_or(MAX_WIDTH, |(width, _)| width.0.min(MAX_WIDTH));
    let mut table = plain_table(headers);
    table
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(width);
    table
}

fn plain_table(headers: &[&str]) -> Table {
    let mut table = Table::new();
    table.load_style(NOTHING).set_header(headers);
    for column in table.column_iter_mut() {
        column.set_padding((0, COLUMN_GAP));
    }
    table
}
