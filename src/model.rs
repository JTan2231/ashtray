use std::collections::BTreeSet;

use anyhow::{Result, anyhow, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub id: u64,
    pub pair: [String; 2],
    pub description: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub systems: BTreeSet<String>,
    pub connections: Vec<Connection>,
    next_connection_id: u64,
}

impl Default for Observation {
    fn default() -> Self {
        Self {
            systems: BTreeSet::new(),
            connections: Vec::new(),
            next_connection_id: 1,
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

fn validate_text(entry: &str, text: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "{entry} text is empty");
    ensure!(
        !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
        "{entry} text must fit on one line and contain no control characters"
    );
    Ok(())
}

pub trait Matrix: Default + Serialize + DeserializeOwned {
    const NAME: &'static str;
    const STORE_DIRECTORY: &'static str;
    const ENTRY: &'static str;

    fn systems(&self) -> &BTreeSet<String>;
    fn systems_mut(&mut self) -> &mut BTreeSet<String>;
    fn entries(&self) -> impl Iterator<Item = (u64, &[String; 2], &str)>;
    fn pairs_mut(&mut self) -> impl Iterator<Item = &mut [String; 2]>;
    fn next_id(&self) -> u64;

    fn validate(&self) -> Result<()> {
        for system in self.systems() {
            validate_name(system)?;
        }
        let entry = Self::ENTRY;
        let next = self.next_id();
        ensure!(next > 0, "invalid next {entry} ID");
        let mut ids = BTreeSet::new();
        for (id, [a, b], text) in self.entries() {
            ensure!(
                id > 0 && id < next && ids.insert(id),
                "invalid or duplicate {entry} ID c{id}"
            );
            self.require_system(a)?;
            self.require_system(b)?;
            ensure!(a <= b, "unordered pair in {entry} c{id}");
            validate_text(entry, text)?;
        }
        Ok(())
    }

    fn require_system(&self, name: &str) -> Result<()> {
        ensure!(self.systems().contains(name), "unknown system {name:?}");
        Ok(())
    }

    fn system_pair(&self, a: &str, b: &str) -> Result<[String; 2]> {
        self.require_system(a)?;
        self.require_system(b)?;
        let mut pair = [a.to_owned(), b.to_owned()];
        pair.sort_unstable();
        Ok(pair)
    }

    fn add_system(&mut self, name: &str) -> Result<()> {
        validate_name(name)?;
        ensure!(
            self.systems_mut().insert(name.to_owned()),
            "system {name:?} already exists"
        );
        Ok(())
    }

    fn rename_system(&mut self, old: &str, new: &str) -> Result<()> {
        self.require_system(old)?;
        self.add_system(new)?;
        self.systems_mut().remove(old);
        for pair in self.pairs_mut() {
            for system in &mut *pair {
                if system == old {
                    new.clone_into(system);
                }
            }
            pair.sort_unstable();
        }
        Ok(())
    }

    fn delete_system(&mut self, name: &str) -> Result<()> {
        self.require_system(name)?;
        if let Some((id, _, _)) = self
            .entries()
            .find(|(_, pair, _)| pair.iter().any(|s| s == name))
        {
            anyhow::bail!(
                "system {name:?} is used by c{id}; move or delete its {}s first",
                Self::ENTRY
            );
        }
        self.systems_mut().remove(name);
        Ok(())
    }

    fn entry_index(&self, id: &str) -> Result<usize> {
        let entry = Self::ENTRY;
        let number = id
            .strip_prefix('c')
            .filter(|s| !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| anyhow!("invalid {entry} ID {id:?}, expected an ID such as c1"))?;
        self.entries()
            .position(|(record_id, _, _)| record_id == number)
            .ok_or_else(|| anyhow!("unknown {entry} {id}"))
    }
}

impl Matrix for Draft {
    const NAME: &'static str = "draft";
    const STORE_DIRECTORY: &'static str = "";
    const ENTRY: &'static str = "change";

    fn systems(&self) -> &BTreeSet<String> {
        &self.systems
    }

    fn systems_mut(&mut self) -> &mut BTreeSet<String> {
        &mut self.systems
    }

    fn entries(&self) -> impl Iterator<Item = (u64, &[String; 2], &str)> {
        self.changes
            .iter()
            .map(|c| (c.id, &c.pair, c.text.as_str()))
    }

    fn pairs_mut(&mut self) -> impl Iterator<Item = &mut [String; 2]> {
        self.changes.iter_mut().map(|c| &mut c.pair)
    }

    fn next_id(&self) -> u64 {
        self.next_change_id
    }
}

impl Matrix for Observation {
    const NAME: &'static str = "observation";
    const STORE_DIRECTORY: &'static str = "observations";
    const ENTRY: &'static str = "connection";

    fn systems(&self) -> &BTreeSet<String> {
        &self.systems
    }

    fn systems_mut(&mut self) -> &mut BTreeSet<String> {
        &mut self.systems
    }

    fn entries(&self) -> impl Iterator<Item = (u64, &[String; 2], &str)> {
        self.connections
            .iter()
            .map(|c| (c.id, &c.pair, c.description.as_str()))
    }

    fn pairs_mut(&mut self) -> impl Iterator<Item = &mut [String; 2]> {
        self.connections.iter_mut().map(|c| &mut c.pair)
    }

    fn next_id(&self) -> u64 {
        self.next_connection_id
    }
}

fn allocate_id(next: &mut u64, entry: &str) -> Result<u64> {
    let id = *next;
    *next = id
        .checked_add(1)
        .ok_or_else(|| anyhow!("{entry} IDs exhausted"))?;
    Ok(id)
}

impl Draft {
    pub fn add_change(&mut self, a: &str, b: &str, kind: Kind, text: &str) -> Result<String> {
        let pair = self.system_pair(a, b)?;
        validate_text(Self::ENTRY, text)?;
        let id = allocate_id(&mut self.next_change_id, Self::ENTRY)?;
        self.changes.push(Change {
            id,
            pair,
            kind,
            text: text.to_owned(),
        });
        Ok(format!("c{id}"))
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
        let index = self.entry_index(id)?;
        let pair = pair.map(|(a, b)| self.system_pair(a, b)).transpose()?;
        let change = &mut self.changes[index];
        if let Some(text) = text {
            validate_text(Self::ENTRY, text)?;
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
        let index = self.entry_index(id)?;
        self.changes.remove(index);
        Ok(())
    }
}

impl Observation {
    pub fn add_connection(&mut self, a: &str, b: &str, description: &str) -> Result<String> {
        let pair = self.system_pair(a, b)?;
        validate_text(Self::ENTRY, description)?;
        let id = allocate_id(&mut self.next_connection_id, Self::ENTRY)?;
        self.connections.push(Connection {
            id,
            pair,
            description: description.to_owned(),
        });
        Ok(format!("c{id}"))
    }

    pub fn edit_connection(
        &mut self,
        id: &str,
        description: Option<&str>,
        pair: Option<(&str, &str)>,
    ) -> Result<()> {
        ensure!(
            description.is_some() || pair.is_some(),
            "specify --description or --pair"
        );
        let index = self.entry_index(id)?;
        let pair = pair.map(|(a, b)| self.system_pair(a, b)).transpose()?;
        let connection = &mut self.connections[index];
        if let Some(description) = description {
            validate_text(Self::ENTRY, description)?;
            description.clone_into(&mut connection.description);
        }
        if let Some(pair) = pair {
            connection.pair = pair;
        }
        Ok(())
    }

    pub fn delete_connection(&mut self, id: &str) -> Result<()> {
        let index = self.entry_index(id)?;
        self.connections.remove(index);
        Ok(())
    }
}
