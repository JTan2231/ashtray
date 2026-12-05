use std::io::Write;

use anyhow::{Context, Result, bail};
use clap::Args;
use regex::{Regex, RegexBuilder};

use crate::model::{Draft, Matrix, Observation};
use crate::store::Store;

#[derive(Args)]
pub struct Search {
    /// Match part of the saved name, ignoring case.
    #[arg(long, value_name = "TEXT")]
    title: Option<String>,
    /// Match text in a change statement or connection description, ignoring case.
    #[arg(long, value_name = "TEXT")]
    edge: Option<String>,
    /// Treat each supplied pattern as a regular expression.
    #[arg(long)]
    regex: bool,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum RecordType {
    Draft,
    Observation,
}

impl RecordType {
    fn name(self) -> &'static str {
        match self {
            Self::Draft => Draft::NAME,
            Self::Observation => Observation::NAME,
        }
    }
}

fn pattern(text: Option<String>, regex: bool, field: &str) -> Result<Option<Regex>> {
    text.map(|text| {
        let source = if regex { text } else { regex::escape(&text) };
        RegexBuilder::new(&source)
            .case_insensitive(true)
            .build()
            .with_context(|| format!("invalid {field} pattern"))
    })
    .transpose()
}

impl Search {
    pub fn run(self, out: &mut impl Write) -> Result<()> {
        let title = pattern(self.title, self.regex, "--title")?;
        let edge = pattern(self.edge, self.regex, "--edge")?;
        let drafts = Store::<Draft>::open()?;
        let observations = Store::<Observation>::open()?;
        let mut records = Vec::new();
        let mut failures = Vec::new();
        for (kind, names) in [
            (RecordType::Draft, drafts.list()),
            (RecordType::Observation, observations.list()),
        ] {
            match names {
                Ok(names) => records.extend(
                    names
                        .into_iter()
                        .filter(|name| title.as_ref().is_none_or(|p| p.is_match(name)))
                        .map(|name| (name, kind)),
                ),
                Err(error) => failures.push(format!("list {} store: {error:#}", kind.name())),
            }
        }
        records.sort_unstable();

        let mut found = false;
        for (name, kind) in records {
            let label = kind.name();
            if let Some(edge) = &edge {
                let include = |text: &str| edge.is_match(text);
                let table = match kind {
                    RecordType::Draft => drafts
                        .load(&name)
                        .map(|d| d.entry_table(|c| include(&c.text))),
                    RecordType::Observation => {
                        observations.load(&name).map(|o| o.entry_table(include))
                    }
                };
                match table {
                    Ok(Some(table)) => {
                        if found {
                            writeln!(out)?;
                        }
                        writeln!(out, "{label} {name}\n{}", table.trim_fmt())?;
                    }
                    Ok(None) => continue,
                    Err(error) => {
                        failures.push(format!("{label} '{name}': {error:#}"));
                        continue;
                    }
                }
            } else {
                writeln!(out, "{label} {name}")?;
            }
            found = true;
        }
        if !failures.is_empty() {
            bail!("search results are incomplete:\n{}", failures.join("\n"));
        }
        if !found {
            writeln!(out, "No matches.")?;
        }
        Ok(())
    }
}
