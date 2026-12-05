use std::collections::BTreeSet;

use anyhow::{Result, anyhow, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Removal,
    Modification,
    Addition,
}

#[derive(Serialize)]
pub struct Change {
    pub id: u64,
    pub pair: [String; 2],
    pub kind: Kind,
    pub layer: String,
    #[serde(rename = "text")]
    pub objective: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub references: String,
}

#[derive(Deserialize, Serialize)]
#[serde(try_from = "SavedDraft")]
pub struct Draft {
    pub systems: BTreeSet<String>,
    pub layers: BTreeSet<String>,
    pub changes: Vec<Change>,
    next_change_id: u64,
}

// Older save files omit both the draft's layers and every change's layer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedDraft {
    systems: BTreeSet<String>,
    #[serde(default, deserialize_with = "supplied")]
    layers: Option<Vec<String>>,
    changes: Vec<SavedChange>,
    next_change_id: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedChange {
    id: u64,
    pair: [String; 2],
    kind: Kind,
    #[serde(default, deserialize_with = "supplied")]
    layer: Option<String>,
    text: String,
    #[serde(default)]
    references: String,
}

// A supplied layer field must have its declared type, including in old files.
fn supplied<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

impl TryFrom<SavedDraft> for Draft {
    type Error = anyhow::Error;

    fn try_from(saved: SavedDraft) -> Result<Self> {
        let mut draft = Self {
            systems: saved.systems,
            layers: BTreeSet::new(),
            changes: Vec::with_capacity(saved.changes.len()),
            next_change_id: saved.next_change_id,
        };
        let layered = saved.layers.is_some();
        if let Some(names) = saved.layers {
            ensure!(!names.is_empty(), "a draft needs at least one layer");
            for name in names {
                draft.add_layer(&name)?;
            }
        } else {
            draft.add_layer("main")?;
        }
        for change in saved.changes {
            let layer = match (layered, change.layer) {
                (true, Some(name)) => {
                    draft.require_layer(&name)?;
                    name
                }
                (false, None) => "main".to_owned(),
                (true, None) => anyhow::bail!("missing layer for change c{}", change.id),
                (false, Some(_)) => anyhow::bail!(
                    "change c{} has a layer but the draft has no layers field",
                    change.id
                ),
            };
            validate_references(&change.references)?;
            draft.changes.push(Change {
                id: change.id,
                pair: change.pair,
                kind: change.kind,
                layer,
                objective: change.text,
                references: change.references,
            });
        }
        Ok(draft)
    }
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            systems: BTreeSet::new(),
            layers: BTreeSet::from(["main".to_owned()]),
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

fn is_line_control(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

fn validate_text(entry: &str, text: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "{entry} text is empty");
    ensure!(
        !text.chars().any(is_line_control),
        "{entry} text must fit on one line and contain no control characters"
    );
    Ok(())
}

fn validate_references(references: &str) -> Result<()> {
    ensure!(
        !references.chars().any(|c| c != '\n' && is_line_control(c)),
        "change references must use line feeds for line breaks and contain no other control characters"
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
            .map(|c| (c.id, &c.pair, c.objective.as_str()))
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
    pub fn require_layer(&self, name: &str) -> Result<()> {
        ensure!(self.layers.contains(name), "unknown layer {name:?}");
        Ok(())
    }

    pub fn add_layer(&mut self, name: &str) -> Result<()> {
        validate_name(name)?;
        ensure!(
            self.layers.insert(name.to_owned()),
            "layer {name:?} already exists"
        );
        Ok(())
    }

    pub fn rename_layer(&mut self, old: &str, new: &str) -> Result<()> {
        self.require_layer(old)?;
        self.add_layer(new)?;
        self.layers.remove(old);
        for change in &mut self.changes {
            if change.layer == old {
                new.clone_into(&mut change.layer);
            }
        }
        Ok(())
    }

    pub fn delete_layer(&mut self, name: &str) -> Result<()> {
        self.require_layer(name)?;
        ensure!(
            self.layers.len() > 1,
            "keep at least one layer in the draft"
        );
        if let Some(change) = self.changes.iter().find(|change| change.layer == name) {
            anyhow::bail!(
                "layer {name:?} is used by c{}; move or delete its changes first",
                change.id
            );
        }
        self.layers.remove(name);
        Ok(())
    }

    pub fn add_change(
        &mut self,
        a: &str,
        b: &str,
        kind: Kind,
        objective: &str,
        references: &str,
        layer: Option<&str>,
    ) -> Result<String> {
        let pair = self.system_pair(a, b)?;
        validate_text(Self::ENTRY, objective)?;
        validate_references(references)?;
        let layer = if let Some(name) = layer {
            self.require_layer(name)?;
            name.to_owned()
        } else {
            ensure!(
                self.layers.len() == 1,
                "specify --layer when the draft has several layers"
            );
            self.layers.first().unwrap().clone()
        };
        let id = allocate_id(&mut self.next_change_id, Self::ENTRY)?;
        self.changes.push(Change {
            id,
            pair,
            kind,
            layer,
            objective: objective.to_owned(),
            references: references.to_owned(),
        });
        Ok(format!("c{id}"))
    }

    pub fn edit_change(
        &mut self,
        id: &str,
        objective: Option<&str>,
        references: Option<&str>,
        kind: Option<Kind>,
        pair: Option<(&str, &str)>,
        layer: Option<&str>,
    ) -> Result<()> {
        ensure!(
            objective.is_some()
                || references.is_some()
                || kind.is_some()
                || pair.is_some()
                || layer.is_some(),
            "specify --objective, --references, --kind, --pair, or --layer"
        );
        let index = self.entry_index(id)?;
        let pair = pair.map(|(a, b)| self.system_pair(a, b)).transpose()?;
        if let Some(name) = layer {
            self.require_layer(name)?;
        }
        if let Some(objective) = objective {
            validate_text(Self::ENTRY, objective)?;
        }
        if let Some(references) = references {
            validate_references(references)?;
        }
        let change = &mut self.changes[index];
        if let Some(objective) = objective {
            objective.clone_into(&mut change.objective);
        }
        if let Some(references) = references {
            references.clone_into(&mut change.references);
        }
        if let Some(kind) = kind {
            change.kind = kind;
        }
        if let Some(pair) = pair {
            change.pair = pair;
        }
        if let Some(name) = layer {
            name.clone_into(&mut change.layer);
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
