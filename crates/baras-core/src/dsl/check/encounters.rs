use std::collections::HashMap;
use std::path::Path;

use toml::de::DeTable;
use toml::{Table, Value};

use super::boss::{check_boss, dynamic_timers, repeated};
use super::fields::ENCOUNTER_FILE;
use super::files::Files;
use super::finding::{Finding, Spot};
use super::numbers::in_boss;
use super::overlay::{self, base_name, find_base};
use super::reference::Known;
use super::shape::check_shape;
use super::source::Source;
use super::suggest::hint;
use super::{Level, Problem};
use crate::dsl::loader::{ANY_AREA_ID, read_boss_config};
use crate::dsl::version::parse_unchecked;
use crate::dsl::{AreaConfig, AreaType, BossConfig, DslError, ENCOUNTER_DSL_VERSION, ShieldDefinition, newer_version};

impl Files {
    pub(super) fn encounter_file(&mut self, path: &Path, content: &str, source: &Source) {
        if let Some(version) = newer_version(content, ENCOUNTER_DSL_VERSION) {
            return self.newer(path, version, ENCOUNTER_DSL_VERSION);
        }
        self.add(check_shape(source.root(), &ENCOUNTER_FILE), path, source);
        let mut config = match parse_unchecked(content) {
            Ok(config) => config,
            Err(DslError::Parse(e)) => return self.parse_error(path, content, &e, "invalid"),
            Err(e) => return self.file_problem(path, None, "invalid", &e.to_string()),
        };

        let mut findings = drop_broken_shields(&mut config, content);
        findings.extend(repeated_ids(&config));
        for (i, boss) in config.bosses.iter().enumerate() {
            findings.extend(dynamic_timers(boss, i));
            findings.extend(
                in_boss(boss, i)
                    .iter()
                    .map(|bad| bad.finding("the whole file is refused")),
            );
        }
        match base_name(path) {
            Some(name) => self.overlay(path, &name, &config, source, &mut findings),
            None => {
                for (i, boss) in config.bosses.iter().enumerate() {
                    findings.extend(check_boss(boss, i, Known(Some(boss))));
                }
                self.area(path, &config, source);
            }
        }
        self.add(findings, path, source);
    }

    fn overlay(&mut self, path: &Path, name: &str, config: &BossConfig, source: &Source, out: &mut Vec<Finding>) {
        let base = find_base(path, &self.bundled)
            .or_else(|| find_base(path, &self.checked))
            .cloned();
        let Some(base_path) = base else {
            match self.bundled.is_empty() {
                true => self.note(
                    path,
                    &format!("references were not checked: that needs the bundled `{name}`"),
                ),
                false => {
                    let names = self.bundled.iter().filter_map(|p| p.file_name()?.to_str());
                    let message = format!(
                        "there is no bundled `{name}`, so nothing loads this file{}",
                        hint(name, names)
                    );
                    self.file_problem(path, None, "no-bundled-file", &message);
                }
            }
            for (i, boss) in config.bosses.iter().enumerate() {
                out.extend(check_boss(boss, i, Known(None)));
            }
            return;
        };
        let base = match read_boss_config(&base_path) {
            Ok(base) => base,
            Err(e) => return self.file_problem(path, None, "unreadable", &e),
        };

        let raw = |i: usize| raw_boss(source.root(), i);
        for (i, boss) in config.bosses.iter().enumerate() {
            let merged = overlay::merge(boss, i, raw(i), &base, out);
            self.note(path, &merged.note);
            out.extend(check_boss(boss, i, Known(Some(&merged.boss))));
        }
        if let Some(area) = &config.area
            && base.area.as_ref().is_some_and(|b| table(b) != table(area))
        {
            self.report.problems.push(Problem {
                line: area_line(source),
                item: "area".to_string(),
                ..Problem::of_file(
                    path,
                    Level::Warning,
                    "ignored-field",
                    "ignored in a `_custom` file, the bundled `[area]` stays".to_string(),
                )
            });
        }
    }

    fn area(&mut self, path: &Path, config: &BossConfig, source: &Source) {
        if config.bosses.is_empty() {
            return;
        }
        let mut report = |level, code, message| {
            self.report.problems.push(Problem {
                line: area_line(source),
                item: "area".to_string(),
                ..Problem::of_file(path, level, code, message)
            });
        };
        let area = config
            .area
            .as_ref()
            .filter(|a| a.area_id != ANY_AREA_ID || a.area_type == AreaType::TrainingDummy);
        let Some(AreaConfig { area_id, .. }) = area else {
            let message = "without an `[area]` that has an `area_id` this file is never used".to_string();
            return report(Level::Warning, "no-area", message);
        };
        if let Some(other) = self.areas.get(area_id) {
            let message = format!("{} has the same area_id, and only one of them is used", other.display());
            report(Level::Error, "duplicate-area", message);
        }
        if let Some(bundled) = self.bundled_areas.get(area_id)
            && !self.bundled.iter().any(|b| is_same_file(b, path))
        {
            let stem = bundled.file_path.file_stem().unwrap_or_default().to_string_lossy();
            let message = format!(
                "this replaces the whole bundled area ({}); to add to it, name the file `{stem}_custom.toml`",
                bundled.name
            );
            report(Level::Warning, "replaces-area", message);
        }
        self.areas.entry(*area_id).or_insert_with(|| path.to_path_buf());
    }
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .ok()
        .zip(b.canonicalize().ok())
        .is_some_and(|(a, b)| a == b)
}

fn table(area: &AreaConfig) -> Option<Table> {
    Table::try_from(area).ok()
}

fn area_line(source: &Source) -> Option<usize> {
    let (key, _) = source.root().get_key_value("area")?;
    Some(source.line(key.span().start))
}

fn raw_boss<'t, 'a>(root: &'t DeTable<'a>, index: usize) -> Option<&'t DeTable<'a>> {
    root.get("boss")?.get_ref().as_array()?.get(index)?.get_ref().as_table()
}

fn repeated_ids(config: &BossConfig) -> Vec<Finding> {
    let mut out = Vec::new();
    let ids: Vec<&str> = config.bosses.iter().map(|b| b.id.as_str()).collect();
    for i in repeated(&ids) {
        let spot = Spot::new(ids[i], "boss", i).key("id");
        out.push(spot.error("duplicate-id", "another boss of this file has the same id"));
    }
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (b, boss) in config.bosses.iter().enumerate() {
        for (t, timer) in boss.timers.iter().enumerate() {
            let owner = *first.entry(timer.id.as_str()).or_insert(b);
            if owner != b {
                let message = format!(
                    "`{}` has a timer with this id too, and only the first one runs",
                    ids[owner]
                );
                let spot = Spot::new(&boss.id, "boss", b).item("timer", t, "timer", &timer.id);
                out.push(spot.error("duplicate-id", message));
            }
        }
    }
    out
}

/// A shield with a mistake is skipped by the loader without a word. The entity's other shields are not checked, as
/// their places no longer match the file.
fn drop_broken_shields(config: &mut BossConfig, content: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let root: Table = toml::from_str(content).unwrap_or_default();
    let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    for (b, raw) in list(root.get("boss")).iter().enumerate() {
        let entities = list(raw.get("entities").or_else(|| raw.get("entity")));
        for (e, entity) in entities.iter().enumerate() {
            for (s, shield) in list(entity.get("shields")).into_iter().enumerate() {
                let Err(error) = shield.try_into::<ShieldDefinition>() else {
                    continue;
                };
                let boss = &mut config.bosses[b];
                let spot = Spot::new(&boss.id, "boss", b).item("entities", e, "entity", &boss.entities[e].name);
                let message = format!("this shield is skipped: {}", error.message());
                out.push(spot.key("shields").at(s).error("invalid", message));
                boss.entities[e].shields.clear();
            }
        }
    }
    out
}
