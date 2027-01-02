//! An area's bosses from its files on top of each other. An entry whose id is already there changes only the fields it
//! names, any other is added. What cannot be read costs that entry, not its file

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::de::{DeTable, DeValue, ValueDeserializer};
use toml::{Spanned, Table, Value};

use super::items::{Item, id_key, is_identity, is_list, list_key, own_fields};
use super::loader::{bosses_in_area, read_area, read_definition};
use super::rules::{Finding, Source, Spot, hint, in_boss, other_name};
use super::version::refuse_newer;
use super::{
    AreaConfig, BossEncounterDefinition, BossTimerDefinition, ChallengeDefinition, CounterDefinition, DslError,
    EncounterItemKind, EntityDefinition, Level, PhaseDefinition, Problem, ShieldDefinition,
};
use crate::patch::{self, RESET_KEY};

#[derive(Debug, Clone, Default)]
pub struct Layers {
    /// Of the first file that has one
    pub area: Option<AreaConfig>,
    pub bosses: Vec<BossEncounterDefinition>,
    /// The files and entries that are not used, and why
    pub problems: Vec<Problem>,
}

/// One boss of a file as it is once the file is applied, with only the items the file names
pub(crate) struct Applied {
    pub boss: BossEncounterDefinition,
    index: usize,
    /// Of each item, its place in the file's list: skipped ones are missing here
    rows: HashMap<&'static str, Vec<usize>>,
}

impl Applied {
    pub(crate) fn index(&self) -> usize {
        self.index
    }

    /// A finding about `boss`, moved to where the item is in the file
    pub(crate) fn in_file(&self, finding: Finding) -> Finding {
        finding.moved(|list, at| self.rows.get(list).and_then(|rows| rows.get(at)).copied())
    }
}

impl Layers {
    /// Lowest first
    pub fn read<'a>(files: impl IntoIterator<Item = &'a PathBuf>) -> Self {
        let mut layers = Self::default();
        for path in files {
            layers.add_file(path);
        }
        layers
    }

    /// The bosses of a file somebody shares as they would be on top of these, with only the items it names. Its
    /// `area` is its own
    pub fn on_top(&self, text: &str) -> Result<Self, DslError> {
        let mut layers = Self {
            area: None,
            bosses: self.bosses.clone(),
            problems: Vec::new(),
        };
        let applied = layers.add_text(Path::new(""), text)?;
        layers.bosses = applied.into_iter().map(|applied| applied.boss).collect();
        Ok(layers)
    }

    pub(crate) fn add_file(&mut self, path: &Path) {
        let applied = match read_definition(path) {
            Ok(text) => self
                .add_text(path, &text)
                .map(|_| ())
                .map_err(|e| (e.line(&text), e.to_string())),
            Err(e) => Err((None, e.to_string())),
        };
        if let Err((line, message)) = applied {
            let message = format!("nothing in it is used: {message}");
            self.problems.push(Problem {
                line,
                ..Problem::of_file(path, Level::Error, "unreadable", message)
            });
        }
    }

    pub(crate) fn add_text(&mut self, path: &Path, text: &str) -> Result<Vec<Applied>, DslError> {
        refuse_newer(text)?;
        let source = Source::parse(text)?;
        let (area, error) = read_area(&source).unwrap_or_default();
        let mut file = File {
            has_below: !self.bosses.is_empty(),
            bosses: &mut self.bosses,
            findings: Vec::new(),
        };
        if let Some(e) = error {
            let start = source.root().get("area").map_or(0, |area| area.span().start);
            let (at, message) = located(&e, start);
            file.findings.push(Spot::area().error("invalid", message).at_offset(at));
        }
        let mut applied = Vec::new();
        for (index, raw) in file.list(source.root(), "boss", &Spot::file("boss")) {
            applied.extend(file.boss(index, raw));
        }
        let findings = file.findings;
        self.problems
            .extend(findings.into_iter().map(|f| f.into_problem(path, Some(&source))));
        self.area = self.area.take().or(area);
        self.bosses = bosses_in_area(std::mem::take(&mut self.bosses), self.area.as_ref());
        Ok(applied)
    }
}

type RawTable<'t, 'a> = &'t DeTable<'a>;

struct File<'l> {
    bosses: &'l mut Vec<BossEncounterDefinition>,
    has_below: bool,
    findings: Vec<Finding>,
}

fn text<'t>(table: RawTable<'t, '_>, key: &str) -> Option<&'t str> {
    table.get(key)?.get_ref().as_str().filter(|text| !text.is_empty())
}

fn plain(value: &Spanned<DeValue>) -> Result<Value, toml::de::Error> {
    Value::deserialize(ValueDeserializer::from(value.clone()))
}

/// The name a field is saved under
fn canonical(kind: Option<EncounterItemKind>, key: &str) -> &str {
    match (kind, key) {
        (Some(EncounterItemKind::Phase), "trigger") => "start_trigger",
        (Some(EncounterItemKind::Timer), "display_target") => "display_targets",
        (None, "map") => "maps",
        (None, "has_victory_trigger") => "hold_combat_until_victory",
        (_, key) => key,
    }
}

/// The name a boss's field is saved under
pub(super) fn field_name(key: &str) -> &str {
    canonical(None, key)
}

/// An entry's value with the names in `reset` as they are saved
fn entry_value(kind: Option<EncounterItemKind>, key: &str, value: &Spanned<DeValue>) -> Result<Value, toml::de::Error> {
    let mut value = plain(value)?;
    if key == RESET_KEY
        && let Value::Array(names) = &mut value
    {
        for name in names {
            if let Some(key) = name.as_str().map(|key| canonical(kind, key).to_string()) {
                *name = Value::String(key);
            }
        }
    }
    Ok(value)
}

/// The error with where it is: from the start of `raw` when serde does not say
fn located(e: &toml::de::Error, raw_start: usize) -> (usize, String) {
    (e.span().map_or(raw_start, |span| span.start), e.message().to_string())
}

impl File<'_> {
    fn list<'t, 'a>(
        &mut self,
        table: RawTable<'t, 'a>,
        key: &'static str,
        spot: &Spot,
    ) -> Vec<(usize, RawEntry<'t, 'a>)> {
        let other = table.get_key_value(other_name(key)).filter(|_| key != other_name(key));
        let value = match (table.get(key), other) {
            (Some(value), Some((other, _))) => {
                let message = format!("skipped, `{key}` is there too and only one of the two is read");
                self.findings
                    .push(spot.error("invalid", message).at_offset(other.span().start));
                value
            }
            (Some(value), None) | (None, Some((_, value))) => value,
            (None, None) => return Vec::new(),
        };
        let entries = value
            .get_ref()
            .as_array()
            .filter(|list| list.iter().all(|v| v.get_ref().is_table()));
        if entries.is_none() {
            let message = "skipped, it needs double brackets: `[[...]]`";
            self.findings
                .push(spot.error("invalid", message).at_offset(value.span().start));
        }
        entries
            .into_iter()
            .flatten()
            .filter_map(|value| {
                Some(RawEntry {
                    value,
                    table: value.get_ref().as_table()?,
                })
            })
            .enumerate()
            .collect()
    }

    fn boss(&mut self, index: usize, raw: RawEntry) -> Option<Applied> {
        let id = text(raw.table, "id").unwrap_or_default();
        let spot = Spot::new(if id.is_empty() { "boss" } else { id }, "boss", index);
        if id.is_empty() {
            self.findings
                .push(spot.error("invalid", "skipped, a boss needs an `id`"));
            return None;
        }
        let at = match self.bosses.iter().position(|b| b.id == id) {
            Some(at) => {
                self.change_boss(at, raw.table, &spot);
                at
            }
            None => {
                let boss = self.new_boss(index, raw, &spot)?;
                self.bosses.push(boss);
                self.bosses.len() - 1
            }
        };
        let mut applied = Applied {
            boss: own_fields(&self.bosses[at]),
            index,
            rows: HashMap::new(),
        };
        self.items::<EntityDefinition>(at, raw.table, &spot, &mut applied);
        self.items::<PhaseDefinition>(at, raw.table, &spot, &mut applied);
        self.items::<CounterDefinition>(at, raw.table, &spot, &mut applied);
        self.items::<BossTimerDefinition>(at, raw.table, &spot, &mut applied);
        self.items::<ChallengeDefinition>(at, raw.table, &spot, &mut applied);
        Some(applied)
    }

    fn new_boss(&mut self, index: usize, raw: RawEntry, spot: &Spot) -> Option<BossEncounterDefinition> {
        if self.has_below && text(raw.table, "name").is_none() {
            let id = text(raw.table, "id").unwrap_or_default();
            let known = self.bosses.iter().map(|b| b.id.as_str());
            let message = format!(
                "skipped, no such boss in this area{}. A new one needs a `name`",
                hint(id, known)
            );
            self.findings.push(spot.key("id").error("unknown-boss", message));
            return None;
        }
        let mut own = DeTable::new();
        for (key, value) in raw.table.iter().filter(|(key, _)| !is_list(key.get_ref())) {
            own.insert(key.clone(), value.clone());
        }
        let own = Spanned::new(raw.value.span(), DeValue::Table(own));
        match BossEncounterDefinition::deserialize(ValueDeserializer::from(own)) {
            Ok(boss) => match in_boss(&boss, index).first() {
                Some(bad) => {
                    self.findings.push(bad.finding("skipped with all it holds"));
                    None
                }
                None => Some(boss),
            },
            Err(e) => {
                let (at, message) = located(&e, raw.value.span().start);
                let message = format!("skipped with all it holds: {message}");
                self.findings.push(spot.error("invalid", message).at_offset(at));
                None
            }
        }
    }

    /// Field by field: one that cannot be read must not cost the boss's items
    fn change_boss(&mut self, at: usize, raw: RawTable, spot: &Spot) {
        let changes = |key: &str| !is_list(key) && !is_identity(key);
        if !raw.iter().any(|(key, _)| changes(key.get_ref())) {
            return;
        }
        let boss = &mut self.bosses[at];
        let Ok(mut table) = Table::try_from(own_fields(boss)) else {
            return;
        };
        let mut own = own_fields(boss);
        for (key, value) in raw.iter().filter(|(key, _)| changes(key.get_ref())) {
            let changed = entry_value(None, key.get_ref(), value).and_then(|value| {
                let entry = Table::from_iter([(field_name(key.get_ref()).to_string(), value)]);
                let table = patch::merge(&entry, table.clone());
                Ok((BossEncounterDefinition::deserialize(table.clone())?, table))
            });
            match changed {
                Ok((boss, changed)) => match in_boss(&boss, 0).first() {
                    Some(bad) => self.findings.push(bad.finding("skipped").at_offset(key.span().start)),
                    None => (own, table) = (boss, changed),
                },
                Err(e) => {
                    let message = format!("skipped, {}: {}", key.get_ref(), e.message());
                    self.findings
                        .push(spot.error("invalid", message).at_offset(key.span().start));
                }
            }
        }
        let below = std::mem::take(boss);
        *boss = BossEncounterDefinition {
            id: below.id,
            name: below.name,
            area_name: below.area_name,
            area_id: below.area_id,
            area_type: below.area_type,
            entities: below.entities,
            phases: below.phases,
            counters: below.counters,
            timers: below.timers,
            challenges: below.challenges,
            ..own
        };
    }

    fn items<T: Item>(&mut self, at: usize, raw: RawTable, boss_spot: &Spot, applied: &mut Applied) {
        let list = list_key(T::KIND);
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for (row, raw) in self.list(raw, list, &boss_spot.key(list)) {
            let id = text(raw.table, id_key(T::KIND)).unwrap_or_default();
            let spot = boss_spot.item(list, row, T::KIND.as_str(), id);
            let boss = &mut self.bosses[at];
            let is_entity = T::KIND == EncounterItemKind::Entity;
            // Triggers find an entity in any case
            let is_same = |item: &&T| item.id() == id || (is_entity && item.id().eq_ignore_ascii_case(id));
            let nth = seen.entry(id).or_default();
            let is_repeated = *nth > 0 && !is_entity && !id.is_empty();
            // Some bosses have two entities of one name: the second entry is about the second one
            let skip = if is_entity { *nth } else { 0 };
            let mut same = (0..T::list(boss).len()).filter(|at| is_same(&&T::list(boss)[*at]));
            let base = same.nth(skip);
            *nth += 1;
            if is_repeated {
                let message = "the same id is used further up in this boss, so this one changes that one";
                self.findings.push(spot.error("duplicate-id", message));
            }
            let read = match (id, base) {
                ("", _) => Err((raw.value.span().start, format!("it needs `{}`", id_key(T::KIND)))),
                (_, Some(base)) => changed_item(&T::list(boss)[base], raw),
                (_, None) => new_item::<T>(raw).map_err(|(offset, message)| {
                    let known = T::list(boss).iter().map(|item| item.id());
                    (offset, format!("{message}{}", hint(id, known)))
                }),
            };
            let so = match base {
                Some(_) => "this change is skipped",
                None => "skipped",
            };
            let bad = read.as_ref().ok().and_then(|item| item.bad_number(&boss.id));
            if let Some(bad) = bad {
                self.findings.push(bad.finding(so).placed(applied.index, row));
                continue;
            }
            match read {
                Ok(item) => {
                    let rows = applied.rows.entry(list).or_default();
                    let named = T::list_mut(&mut applied.boss);
                    match named.iter().position(|x| is_repeated && x.id() == item.id()) {
                        Some(at) => (named[at], rows[at]) = (item.clone(), row),
                        None => {
                            named.push(item.clone());
                            rows.push(row);
                        }
                    }
                    match base {
                        Some(base) => T::list_mut(boss)[base] = item,
                        None => T::list_mut(boss).push(item),
                    }
                }
                Err((offset, message)) => {
                    let finding = spot.error("invalid", format!("{so}, {message}"));
                    self.findings.push(finding.at_offset(offset));
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct RawEntry<'t, 'a> {
    value: &'t Spanned<DeValue<'a>>,
    table: RawTable<'t, 'a>,
}

fn new_item<T: Item>(raw: RawEntry) -> Result<T, (usize, String)> {
    let start = raw.value.span().start;
    if raw.table.contains_key(RESET_KEY) {
        return Err((start, format!("there is no such {} to change", T::KIND)));
    }
    T::deserialize(ValueDeserializer::from(raw.value.clone())).map_err(|e| {
        let (offset, message) = located(&e, start);
        match message.starts_with("missing field") {
            true => (start, format!("it is a new {} and is not complete: {message}", T::KIND)),
            false => (offset, message),
        }
    })
}

fn changed_item<T: Item>(base: &T, raw: RawEntry) -> Result<T, (usize, String)> {
    let start = raw.value.span().start;
    let table = Table::try_from(base).map_err(|e| (start, e.to_string()))?;
    let with = |entry: &Table| T::deserialize(patch::merge(entry, table.clone()));
    let mut entry = Table::new();
    for (key, value) in raw.table.iter() {
        let value = entry_value(Some(T::KIND), key.get_ref(), value).map_err(|e| located(&e, key.span().start))?;
        entry.insert(canonical(Some(T::KIND), key.get_ref()).to_string(), value);
    }
    // Serde leaves out a shield it cannot read, which would take ours away
    let shields = raw.table.get_key_value("shields").and_then(|(key, value)| {
        let shields = value.get_ref().as_array()?;
        let is_broken =
            |v: &Spanned<DeValue>| ShieldDefinition::deserialize(ValueDeserializer::from(v.clone())).is_err();
        (T::KIND == EncounterItemKind::Entity && shields.iter().any(is_broken)).then(|| key.span().start)
    });
    if let Some(offset) = shields {
        return Err((offset, "shields: one of them has a mistake".to_string()));
    }
    with(&entry).map_err(|e| {
        // Serde says neither which field nor where: the one that fails alone is it
        let bad = raw.table.iter().find_map(|(key, _)| {
            let name = canonical(Some(T::KIND), key.get_ref());
            let alone = Table::from_iter([(name.to_string(), entry.get(name)?.clone())]);
            let e = with(&alone).err()?;
            Some((key.span().start, format!("{name}: {}", e.message())))
        });
        bad.unwrap_or_else(|| (start, e.message().to_string()))
    })
}

#[cfg(test)]
#[path = "layers_tests.rs"]
mod tests;
