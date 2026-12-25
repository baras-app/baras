use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;
use toml::de::{DeTable, ValueDeserializer};
use toml::{Table, Value};

use super::fields::ENCOUNTER_FILE;
use super::files::Files;
use super::overlay;
use super::shape::check_shape;
use crate::dsl::rules::{Finding, Known, Source, Spot, check_boss, dynamic_timers};
use crate::dsl::{
    Applied, BossEncounterDefinition, DslError, ENCOUNTER_DSL_VERSION, Layers, Level, Problem, ShieldDefinition,
    newer_version,
};

impl Files {
    pub(super) fn encounter_file(&mut self, path: &Path, content: &str, source: &Source) {
        if let Some(version) = newer_version(content, ENCOUNTER_DSL_VERSION) {
            return self.newer(path, version, ENCOUNTER_DSL_VERSION);
        }
        self.add(check_shape(source.root(), &ENCOUNTER_FILE), path, source);
        let mut findings = broken_shields(content);
        let shield_owners: HashSet<String> = findings.iter().map(|f| f.item.clone()).collect();
        let area = self
            .index
            .values()
            .find(|area| area.all_files().any(|f| is_same_file(f, path)))
            .cloned();
        let mut below = Layers::default();
        let mut all = Layers::default();
        if let Some(area) = &area {
            below = Layers::read(area.all_files().take_while(|f| !is_same_file(f, path)));
            all = Layers::read(area.all_files());
        } else {
            self.no_area(path, source);
        }
        let has_below = !below.bosses.is_empty();
        let mut layers = below.clone();
        layers.problems.clear();
        let applied = match layers.add_text(path, content) {
            Ok(applied) => applied,
            Err(DslError::Parse(e)) => return self.parse_error(path, content, &e, "invalid"),
            Err(e) => return self.file_problem(path, None, "invalid", &e.to_string()),
        };
        self.report.problems.append(&mut layers.problems);

        // Without the definitions it changes there is no telling what an edit refers to
        let is_judged = area.is_some() || !is_edit(path);
        for applied in &applied {
            let base = below.bosses.iter().find(|b| b.id == applied.boss.id);
            // What a file above adds counts too
            let whole = all
                .bosses
                .iter()
                .chain(&layers.bosses)
                .find(|b| b.id == applied.boss.id);
            let known = Known(whole.filter(|_| is_judged));
            let mut found = check_boss(&applied.boss, applied.index(), known);
            // The loader leaves the broken ones out, so the places of the rest are not those in the file
            found.retain(|f| !(f.message.starts_with("shields[") && shield_owners.contains(&f.item)));
            // What is wrong without this file is not its fault
            if let Some(base) = base {
                let before: HashSet<(String, String)> = check_boss(base, 0, known)
                    .into_iter()
                    .map(|finding| (finding.item, finding.message))
                    .collect();
                found.retain(|f| !before.contains(&(f.item.clone(), f.message.clone())));
            }
            if let Some(whole) = whole {
                found.extend(dynamic_timers(whole, &applied.boss, applied.index()));
            }
            let area = if all.bosses.is_empty() { &layers } else { &all };
            found.extend(taken_ids(applied, base, &area.bosses));
            findings.extend(found.into_iter().map(|finding| applied.in_file(finding)));
            if let Some(base) = base {
                self.note(
                    path,
                    &format!("merged into {}: {}", base.id, overlay::changes(applied, base)),
                );
                overlay::ignored_fields(
                    base,
                    raw_boss(source.root(), applied.index()),
                    applied.index(),
                    &mut findings,
                );
            } else if has_below {
                self.note(path, &format!("added {} as a new boss", applied.boss.id));
            }
        }
        self.ignored_area(path, source, &below);
        self.add(findings, path, source);
    }

    fn no_area(&mut self, path: &Path, source: &Source) {
        if !source.root().contains_key("boss") {
            return;
        }
        match is_edit(path) && !self.has_bundled {
            true => self.note(
                path,
                "references were not checked: that needs the bundled definitions it changes",
            ),
            false => {
                let message = "without an `[area]` that has an `area_id` this file is never used".to_string();
                self.area_problem(path, source, Level::Error, "no-area", message);
            }
        }
    }

    fn ignored_area(&mut self, path: &Path, source: &Source, below: &Layers) {
        let own = source.root().get("area").and_then(|area| area.get_ref().as_table());
        let Some((own, base)) = own.zip(below.area.as_ref()) else {
            return;
        };
        let base = Table::try_from(base).unwrap_or_default();
        let is_rule = |key: &str| !["name", "area_id", "id", "area_type", "category"].contains(&key);
        let differs = own.iter().any(|(key, value)| {
            let value = toml::Value::deserialize(ValueDeserializer::from(value.clone())).ok();
            is_rule(key.get_ref()) && value.as_ref() != base.get(key.get_ref().as_ref())
        });
        if differs {
            let message = "ignored, the area's rules come from the file below".to_string();
            self.area_problem(path, source, Level::Warning, "ignored-field", message);
        }
    }

    fn area_problem(&mut self, path: &Path, source: &Source, level: Level, code: &'static str, message: String) {
        self.report.problems.push(Problem {
            line: area_line(source),
            item: "area".to_string(),
            ..Problem::of_file(path, level, code, message)
        });
    }
}

/// Named as the app names the player's changes to a bundled file
fn is_edit(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with("_custom"))
}

fn area_line(source: &Source) -> Option<usize> {
    let (key, _) = source.root().get_key_value("area")?;
    Some(source.line(key.span().start))
}

fn raw_boss<'t, 'a>(root: &'t DeTable<'a>, index: usize) -> Option<&'t DeTable<'a>> {
    root.get("boss")?.get_ref().as_array()?.get(index)?.get_ref().as_table()
}

/// The timer manager keeps one timer for an id in the whole area
fn taken_ids(
    applied: &Applied,
    base: Option<&BossEncounterDefinition>,
    area: &[BossEncounterDefinition],
) -> Vec<Finding> {
    let is_new = |id: &str| base.is_none_or(|b| b.timers.iter().all(|t| t.id != id));
    let boss = Spot::new(&applied.boss.id, "boss", applied.index());
    let mut out = Vec::new();
    for (i, timer) in applied.boss.timers.iter().enumerate().filter(|(_, t)| is_new(&t.id)) {
        let mut others = area.iter().filter(|b| b.id != applied.boss.id);
        if let Some(other) = others.find(|b| b.timers.iter().any(|t| t.id == timer.id)) {
            let message = format!(
                "`{}` has a timer with this id too, and only one of the two runs. Give yours another id",
                other.id
            );
            out.push(boss.item("timer", i, "timer", &timer.id).error("duplicate-id", message));
        }
    }
    out
}

/// One file can be named in two ways
fn is_same_file(a: &Path, b: &Path) -> bool {
    a == b || (a.file_name() == b.file_name() && a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b)))
}

/// A shield with a mistake is skipped by the loader without a word
fn broken_shields(content: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let root: Table = toml::from_str(content).unwrap_or_default();
    let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    let name = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    for (b, boss) in list(root.get("boss")).iter().enumerate() {
        let entities = list(boss.get("entities").or_else(|| boss.get("entity")));
        for (e, entity) in entities.iter().enumerate() {
            for (s, shield) in list(entity.get("shields")).into_iter().enumerate() {
                let Err(error) = shield.try_into::<ShieldDefinition>() else {
                    continue;
                };
                let spot = Spot::new(&name(boss, "id"), "boss", b).item("entities", e, "entity", &name(entity, "name"));
                let message = format!("this shield is skipped: {}", error.message());
                out.push(spot.key("shields").at(s).error("invalid", message));
            }
        }
    }
    out
}
