use std::collections::BTreeMap;
use std::fmt::Write;

use anyhow::Result;

use crate::model::{Draft, Kind};

pub fn matrix(name: &str, draft: &Draft) -> String {
    if draft.systems.is_empty() {
        return format!("{name}\nNo systems in this draft.\n");
    }

    let mut counts = BTreeMap::<(&str, &str), [usize; 3]>::new();
    for change in &draft.changes {
        let [a, b] = &change.pair;
        counts.entry((a, b)).or_default()[change.kind as usize] += 1;
    }

    let systems = &draft.systems;
    let mut widths: BTreeMap<_, _> = systems
        .iter()
        .map(|s| (s.as_str(), s.len().max(5)))
        .collect();
    let mut cells = BTreeMap::new();
    for ((a, b), [removals, modifications, additions]) in counts {
        let label = format!("{removals}/{modifications}/{additions}");
        widths.entry(b).and_modify(|w| *w = (*w).max(label.len()));
        cells.insert((a, b), label);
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
                cells.get(&(a, b)).map_or("0/0/0", String::as_str)
            };
            write!(output, "  {label:>width$}").unwrap();
        }
        output.push('\n');
    }
    output
        .push_str("\nCounts are removals/modifications/additions. A dot marks a mirrored pair.\n");
    output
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
