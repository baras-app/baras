//! A definition file as the editor writes it: what it does not change stays as it was read, also entries it cannot use

use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::items::{ALL_KINDS, id_key, is_identity, is_list, list_key};
use super::layers::field_name;
use super::rules::other_name;
use super::version::refuse_newer;
use super::{AreaConfig, DslError, ENCOUNTER_DSL_VERSION, EncounterItemKind};
use crate::patch::RESET_KEY;
use crate::shown;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EditError {
    #[error("not saved: could not read or write {}: {source}", shown(.path))]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("not saved, so what is in {} is kept: {source}", shown(.path))]
    Unreadable {
        path: PathBuf,
        #[source]
        source: DslError,
    },
    #[error("not saved, so what is in {} is kept: `{key}` needs double brackets there, `[[{key}]]`", shown(.path))]
    Brackets { path: PathBuf, key: String },
    #[error(
        "not saved: your own `{id}` in {} has a mistake, so it is not used. Correct or delete it in line {line}: {reason}",
        shown(.path)
    )]
    BrokenEntry {
        path: PathBuf,
        line: usize,
        id: String,
        reason: String,
    },
    #[error("not saved: this boss already has a `{0}`")]
    ItemExists(String),
    #[error("not saved: {0}")]
    BadNumber(#[source] DslError),
    #[error("not saved: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("not saved: this boss has two entities called {0}, so there is no telling which one is meant")]
    SameName(String),
    #[error("there is no boss `{0}` in this area")]
    NoBoss(String),
    #[error("there already is a boss `{0}` in this area")]
    BossExists(String),
    #[error("a boss that comes with the definitions can be turned off, not deleted")]
    BuiltInBoss,
}

pub(super) struct PlayerFile {
    path: PathBuf,
    root: Table,
}

fn tables<'t>(table: &'t Table, key: &str) -> impl Iterator<Item = &'t Table> {
    let list = table.get(key).or_else(|| table.get(other_name(key)));
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
}

/// Adds the list when it is not there
fn list_mut<'t>(table: &'t mut Table, key: &str) -> &'t mut Vec<Value> {
    let key = match table.contains_key(key) || !table.contains_key(other_name(key)) {
        true => key,
        false => other_name(key),
    };
    let list = table.entry(key).or_insert_with(|| Value::Array(Vec::new()));
    if !list.is_array() {
        *list = Value::Array(Vec::new());
    }
    list.as_array_mut().expect("just made one")
}

/// The key of a list that is something else, which an edit would throw away
fn not_a_list(root: &Table) -> Option<String> {
    let is_wrong = |table: &Table, key: &str| {
        let is_table_list = |v: &Value| v.as_array().is_some_and(|list| list.iter().all(Value::is_table));
        table.get(key).is_some_and(|v| !is_table_list(v))
    };
    if is_wrong(root, "boss") {
        return Some("boss".to_string());
    }
    let keys = || {
        ALL_KINDS
            .iter()
            .map(|kind| list_key(*kind))
            .flat_map(|key| [key, other_name(key)])
    };
    tables(root, "boss")
        .find_map(|boss| keys().find(|key| is_wrong(boss, key)))
        .map(|key| format!("boss.{key}"))
}

fn is_named(value: &Value, key: &str, id: &str) -> bool {
    value.get(key).and_then(Value::as_str) == Some(id)
}

impl PlayerFile {
    /// One that is not there yet is empty. One that cannot be read is an error: writing it would lose what is in it
    pub(super) fn open(path: &Path) -> Result<Self, EditError> {
        let unreadable = |source| EditError::Unreadable {
            path: path.to_path_buf(),
            source,
        };
        let root: Table = match std::fs::read_to_string(path) {
            Ok(text) => {
                refuse_newer(&text).map_err(unreadable)?;
                toml::from_str(&text).map_err(|e| unreadable(DslError::from(e)))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Table::new(),
            Err(source) => {
                return Err(EditError::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        match not_a_list(&root) {
            Some(key) => Err(EditError::Brackets {
                path: path.to_path_buf(),
                key,
            }),
            None => Ok(Self {
                path: path.to_path_buf(),
                root,
            }),
        }
    }

    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            root: Table::new(),
        }
    }

    pub(super) fn has_boss(&self, boss_id: &str) -> bool {
        tables(&self.root, "boss").any(|b| b.get("id").and_then(Value::as_str) == Some(boss_id))
    }

    /// More than its items
    pub(super) fn changes_boss(&self, boss_id: &str) -> bool {
        tables(&self.root, "boss")
            .filter(|b| b.get("id").and_then(Value::as_str) == Some(boss_id))
            .any(|b| b.keys().any(|key| !is_list(key) && !is_identity(key)))
    }

    pub(super) fn has_item(&self, boss_id: &str, kind: EncounterItemKind, id: &str) -> bool {
        tables(&self.root, "boss")
            .filter(|b| b.get("id").and_then(Value::as_str) == Some(boss_id))
            .flat_map(|b| tables(b, list_key(kind)))
            .any(|item| item.get(id_key(kind)).and_then(Value::as_str) == Some(id))
    }

    pub(super) fn is_empty(&self) -> bool {
        tables(&self.root, "boss").next().is_none()
    }

    /// A file can have one boss several times, each on top of the ones before
    fn blocks<'t>(&'t mut self, boss_id: &str) -> impl Iterator<Item = &'t mut Table> {
        list_mut(&mut self.root, "boss")
            .iter_mut()
            .filter(move |b| is_named(b, "id", boss_id))
            .filter_map(Value::as_table_mut)
    }

    /// The one that counts
    fn boss_mut(&mut self, boss_id: &str) -> &mut Table {
        if !self.has_boss(boss_id) {
            let boss = Table::from_iter([("id".to_string(), Value::from(boss_id))]);
            list_mut(&mut self.root, "boss").push(Value::Table(boss));
        }
        self.blocks(boss_id).last().expect("just added")
    }

    pub(super) fn push_item(&mut self, boss_id: &str, kind: EncounterItemKind, entry: Table) {
        list_mut(self.boss_mut(boss_id), list_key(kind)).push(Value::Table(entry));
    }

    /// Takes the place of the entry `id`. None removes it
    pub(super) fn set_item(&mut self, boss_id: &str, kind: EncounterItemKind, id: &str, entry: Option<Table>) {
        if !self.has_item(boss_id, kind, id) {
            if let Some(entry) = entry {
                self.push_item(boss_id, kind, entry);
            }
            return;
        }
        let (list, key) = (list_key(kind), id_key(kind));
        let mut entry = entry.map(Value::Table);
        let blocks: Vec<&mut Table> = self.blocks(boss_id).collect();
        for boss in blocks.into_iter().rev() {
            if tables(boss, list).next().is_none() {
                continue;
            }
            let items = list_mut(boss, list);
            if let Some(at) = items.iter().rposition(|item| is_named(item, key, id))
                && let Some(entry) = entry.take()
            {
                items[at] = entry;
                // The ones it lay on would still count
                let mut row = 0;
                items.retain(|item| {
                    row += 1;
                    row - 1 == at || !is_named(item, key, id)
                });
            } else {
                items.retain(|item| !is_named(item, key, id));
            }
            if items.is_empty() {
                boss.remove(list);
                boss.remove(other_name(list));
            }
        }
    }

    /// Its own fields, not its items: `touched` are the ones that change, to what `fields` has of them
    pub(super) fn set_boss_fields(&mut self, boss_id: &str, touched: &[String], mut fields: Table) {
        let reset = |fields: &mut Table| match fields.remove(RESET_KEY) {
            Some(Value::Array(reset)) => reset,
            _ => Vec::new(),
        };
        let mut cleared = reset(&mut fields);
        self.boss_mut(boss_id);
        for boss in self.blocks(boss_id) {
            let mut kept = reset(boss);
            kept.retain(|key| !touched.iter().any(|t| key.as_str().map(field_name) == Some(t)));
            boss.retain(|key, _| is_list(key) || is_identity(key) || !touched.iter().any(|t| field_name(key) == t));
            if !kept.is_empty() {
                boss.insert(RESET_KEY.into(), Value::Array(kept));
            }
        }
        let boss = self.boss_mut(boss_id);
        cleared.splice(0..0, reset(boss));
        if !cleared.is_empty() {
            fields.insert(RESET_KEY.into(), Value::Array(cleared));
        }
        let items: Vec<(String, Value)> = std::mem::take(boss).into_iter().collect();
        let (items, own): (Vec<_>, Vec<_>) = items.into_iter().partition(|(key, _)| is_list(key));
        boss.extend(own.into_iter().chain(fields).chain(items));
    }

    pub(super) fn remove_boss(&mut self, boss_id: &str) {
        list_mut(&mut self.root, "boss").retain(|b| !is_named(b, "id", boss_id));
    }

    /// Leaves out a boss with nothing but its name
    pub(super) fn drop_bare(&mut self, boss_id: &str) {
        list_mut(&mut self.root, "boss").retain(|b| {
            let is_bare = || b.as_table().is_some_and(|b| b.keys().all(|key| is_identity(key)));
            !is_named(b, "id", boss_id) || !is_bare()
        });
    }

    /// Only when it names none
    pub(super) fn set_area(&mut self, area: &AreaConfig) -> Result<(), EditError> {
        if !self.root.contains_key("area") {
            let area = AreaConfig {
                name: area.name.clone(),
                area_id: area.area_id,
                area_type: area.area_type,
                ..Default::default()
            };
            self.root.insert("area".into(), Value::Table(Table::try_from(&area)?));
        }
        Ok(())
    }

    pub(super) fn text(mut self) -> Result<String, EditError> {
        let mut out = Table::new();
        let version = self.root.remove("version");
        out.insert("version".into(), version.unwrap_or(Value::from(ENCOUNTER_DSL_VERSION)));
        out.extend(self.root.remove("area").map(|area| ("area".to_string(), area)));
        out.extend(self.root);
        Ok(toml::to_string(&out)?)
    }

    pub(super) fn save(self) -> Result<(), EditError> {
        let path = self.path.clone();
        let text = self.text()?;
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder
            .and_then(|()| crate::atomic_write::write_atomic(&path, text.as_bytes()))
            .map_err(|source| EditError::Io { path, source })
    }

    pub(super) fn delete(self) -> Result<(), EditError> {
        match std::fs::remove_file(&self.path) {
            Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(EditError::Io {
                path: self.path,
                source,
            }),
            _ => Ok(()),
        }
    }
}
