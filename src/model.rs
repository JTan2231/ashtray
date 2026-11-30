use std::collections::BTreeSet;

use anyhow::{Result, anyhow, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Removal,
    Modification,
    Addition,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub id: u64,
    pub pair: [String; 2],
    pub kind: Kind,
    pub text: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub systems: BTreeSet<String>,
    pub changes: Vec<Change>,
    next_change_id: u64,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            systems: BTreeSet::new(),
            changes: Vec::new(),
            next_change_id: 1,
        }
    }
}

pub fn validate_name(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    ensure!(
        (1..=64).contains(&bytes.len())
            && bytes[0].is_ascii_alphanumeric()
            && bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')),
        "invalid name {name:?}: use 1 to 64 lowercase ASCII letters, digits, hyphens, or underscores, starting with a letter or digit"
    );
    Ok(())
}

fn validate_text(text: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "change text is empty");
    ensure!(
        !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
        "change text must fit on one line and contain no control characters"
    );
    Ok(())
}

impl Draft {
    pub fn validate(&self) -> Result<()> {
        for system in &self.systems {
            validate_name(system)?;
        }
        ensure!(self.next_change_id > 0, "invalid next change ID");
        let mut ids = BTreeSet::new();
        for change in &self.changes {
            ensure!(
                change.id > 0 && change.id < self.next_change_id && ids.insert(change.id),
                "invalid or duplicate change ID c{}",
                change.id
            );
            let [a, b] = &change.pair;
            self.require_system(a)?;
            self.require_system(b)?;
            ensure!(a <= b, "unordered pair in change c{}", change.id);
            validate_text(&change.text)?;
        }
        Ok(())
    }

    fn require_system(&self, name: &str) -> Result<()> {
        ensure!(self.systems.contains(name), "unknown system {name:?}");
        Ok(())
    }

    pub fn system_pair(&self, a: &str, b: &str) -> Result<[String; 2]> {
        self.require_system(a)?;
        self.require_system(b)?;
        let mut pair = [a.to_owned(), b.to_owned()];
        pair.sort_unstable();
        Ok(pair)
    }

    pub fn add_system(&mut self, name: &str) -> Result<()> {
        validate_name(name)?;
        ensure!(
            self.systems.insert(name.to_owned()),
            "system {name:?} already exists"
        );
        Ok(())
    }

    pub fn rename_system(&mut self, old: &str, new: &str) -> Result<()> {
        self.require_system(old)?;
        self.add_system(new)?;
        self.systems.remove(old);
        for change in &mut self.changes {
            for system in &mut change.pair {
                if system == old {
                    new.clone_into(system);
                }
            }
            change.pair.sort_unstable();
        }
        Ok(())
    }

    pub fn delete_system(&mut self, name: &str) -> Result<()> {
        self.require_system(name)?;
        if let Some(change) = self
            .changes
            .iter()
            .find(|c| c.pair.iter().any(|s| s == name))
        {
            anyhow::bail!(
                "system {name:?} is used by c{}; move or delete its changes first",
                change.id
            );
        }
        self.systems.remove(name);
        Ok(())
    }

    pub fn add_change(&mut self, a: &str, b: &str, kind: Kind, text: &str) -> Result<String> {
        let pair = self.system_pair(a, b)?;
        validate_text(text)?;
        let id = self.next_change_id;
        self.next_change_id = id
            .checked_add(1)
            .ok_or_else(|| anyhow!("change IDs exhausted"))?;
        self.changes.push(Change {
            id,
            pair,
            kind,
            text: text.to_owned(),
        });
        Ok(format!("c{id}"))
    }

    fn change_index(&self, id: &str) -> Result<usize> {
        let number = id
            .strip_prefix('c')
            .filter(|s| !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| anyhow!("invalid change ID {id:?}, expected an ID such as c1"))?;
        self.changes
            .iter()
            .position(|c| c.id == number)
            .ok_or_else(|| anyhow!("unknown change {id}"))
    }

    pub fn edit_change(
        &mut self,
        id: &str,
        text: Option<&str>,
        kind: Option<Kind>,
        pair: Option<(&str, &str)>,
    ) -> Result<()> {
        ensure!(
            text.is_some() || kind.is_some() || pair.is_some(),
            "specify --text, --kind, or --pair"
        );
        let index = self.change_index(id)?;
        let pair = pair.map(|(a, b)| self.system_pair(a, b)).transpose()?;
        let change = &mut self.changes[index];
        if let Some(text) = text {
            validate_text(text)?;
            text.clone_into(&mut change.text);
        }
        if let Some(kind) = kind {
            change.kind = kind;
        }
        if let Some(pair) = pair {
            change.pair = pair;
        }
        Ok(())
    }

    pub fn delete_change(&mut self, id: &str) -> Result<()> {
        let index = self.change_index(id)?;
        self.changes.remove(index);
        Ok(())
    }
}
