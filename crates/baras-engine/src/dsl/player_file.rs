//! A definition file as the editor writes it: what it does not change stays as it was read, also entries it cannot use

use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::items::{IDENTITY, id_key, is_list, list_key};
use super::rules::other_name;
use super::version::refuse_newer;
use super::{AreaConfig, DslError, ENCOUNTER_DSL_VERSION, EncounterItemKind};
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
        let root = match std::fs::read_to_string(path) {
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
        Ok(Self {
            path: path.to_path_buf(),
            root,
        })
    }

    pub(super) fn has_boss(&self, boss_id: &str) -> bool {
        tables(&self.root, "boss").any(|b| b.get("id").and_then(Value::as_str) == Some(boss_id))
    }

    /// More than its items
    pub(super) fn changes_boss(&self, boss_id: &str) -> bool {
        tables(&self.root, "boss")
            .filter(|b| b.get("id").and_then(Value::as_str) == Some(boss_id))
            .any(|b| b.keys().any(|key| !is_list(key) && !IDENTITY.contains(&key.as_str())))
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

    fn boss_mut(&mut self, boss_id: &str) -> &mut Table {
        let bosses = list_mut(&mut self.root, "boss");
        let at = match bosses.iter().position(|b| is_named(b, "id", boss_id)) {
            Some(at) => at,
            None => {
                let boss = Table::from_iter([("id".to_string(), Value::from(boss_id))]);
                bosses.push(Value::Table(boss));
                bosses.len() - 1
            }
        };
        bosses[at].as_table_mut().expect("found by a key of it")
    }

    /// Takes the place of the entry `id`. None removes it
    pub(super) fn set_item(&mut self, boss_id: &str, kind: EncounterItemKind, id: &str, entry: Option<Table>) {
        if entry.is_none() && !self.has_item(boss_id, kind, id) {
            return;
        }
        let boss = self.boss_mut(boss_id);
        let items = list_mut(boss, list_key(kind));
        let at = items.iter().position(|item| is_named(item, id_key(kind), id));
        match (entry, at) {
            (Some(entry), Some(at)) => items[at] = Value::Table(entry),
            (Some(entry), None) => items.push(Value::Table(entry)),
            (None, _) => items.retain(|item| !is_named(item, id_key(kind), id)),
        }
        if items.is_empty() {
            boss.remove(list_key(kind));
            boss.remove(other_name(list_key(kind)));
        }
    }

    /// Its own fields, not its items. `known` are the ones `fields` speaks for
    pub(super) fn set_boss_fields(&mut self, boss_id: &str, known: &[String], fields: Table) {
        let boss = self.boss_mut(boss_id);
        boss.retain(|key, _| {
            is_list(key) || IDENTITY.contains(&key) || !known.iter().any(|k| k == key || other_name(k) == key)
        });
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
            let is_bare = || {
                b.as_table()
                    .is_some_and(|b| b.keys().all(|key| IDENTITY.contains(&key.as_str())))
            };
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

    pub(super) fn save(mut self) -> Result<(), EditError> {
        let mut out = Table::new();
        let version = self.root.remove("version");
        out.insert("version".into(), version.unwrap_or(Value::from(ENCOUNTER_DSL_VERSION)));
        out.extend(self.root.remove("area").map(|area| ("area".to_string(), area)));
        out.extend(self.root);
        let text = toml::to_string(&out)?;
        let written = match self.path.parent() {
            Some(folder) => std::fs::create_dir_all(folder),
            None => Ok(()),
        };
        written
            .and_then(|()| crate::atomic_write::write_atomic(&self.path, text.as_bytes()))
            .map_err(|source| EditError::Io {
                path: self.path,
                source,
            })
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
