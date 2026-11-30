use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use anyhow::Result;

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

        if self.systems.is_empty() {
            return Ok(format!("{name}\nNo systems in this draft.\n"));
        }
        let mut counts = BTreeMap::<(&str, &str), [usize; 3]>::new();
        for change in &self.changes {
            let [a, b] = &change.pair;
            counts.entry((a, b)).or_default()[change.kind as usize] += 1;
        }
        let cells = counts
            .into_iter()
            .map(|(pair, [removals, modifications, additions])| {
                (pair, format!("{removals}/{modifications}/{additions}"))
            })
            .collect();
        Ok(matrix(
            name,
            &self.systems,
            &cells,
            "0/0/0",
            "Counts are removals/modifications/additions.",
        ))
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

        if self.systems.is_empty() {
            return Ok(format!("{name}\nNo systems in this observation.\n"));
        }
        let mut counts = BTreeMap::<(&str, &str), usize>::new();
        for connection in &self.connections {
            let [a, b] = &connection.pair;
            *counts.entry((a, b)).or_default() += 1;
        }
        let cells = counts
            .into_iter()
            .map(|(pair, count)| (pair, count.to_string()))
            .collect();
        Ok(matrix(
            name,
            &self.systems,
            &cells,
            "0",
            "Counts are recorded connections.",
        ))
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

fn matrix(
    name: &str,
    systems: &BTreeSet<String>,
    cells: &BTreeMap<(&str, &str), String>,
    empty_cell: &str,
    legend: &str,
) -> String {
    let mut widths: BTreeMap<_, _> = systems
        .iter()
        .map(|s| (s.as_str(), s.len().max(empty_cell.len())))
        .collect();
    for ((_, b), label) in cells {
        widths.entry(b).and_modify(|w| *w = (*w).max(label.len()));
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
            let label = if a.as_str() > b {
                "."
            } else {
                cells.get(&(a, b)).map_or(empty_cell, String::as_str)
            };
            write!(output, "  {label:>width$}").unwrap();
        }
        output.push('\n');
    }
    writeln!(output, "\n{legend} A dot marks a mirrored pair.").unwrap();
    output
}
