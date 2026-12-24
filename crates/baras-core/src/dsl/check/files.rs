use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use toml::de::DeTable;

use super::boss::repeated;
use super::effects::check_effect;
use super::fields::EFFECT_FILE;
use super::finding::{Finding, Spot};
use super::numbers::in_effect;
use super::overlay::base_name;
use super::shape::check_shape;
use super::source::{Source, line_of};
use super::suggest::hint;
use super::{CheckReport, Level, Problem};
use crate::dsl::{AreaIndex, DslError, index_areas, newer_version};
use crate::effects::{DefinitionSet, EFFECTS_DSL_VERSION, EffectDefinition, parse_unchecked, user_overrides};

/// The files under check and what the ones before them defined
pub(super) struct Files {
    pub report: CheckReport,
    pub checked: Vec<PathBuf>,
    pub bundled: Vec<PathBuf>,
    pub bundled_areas: AreaIndex,
    pub areas: HashMap<i64, PathBuf>,
    bundled_effects: Option<DefinitionSet>,
    effects: HashMap<String, PathBuf>,
}

impl Files {
    pub(super) fn new(path: &Path, bundled: Option<&Path>) -> io::Result<Self> {
        let mut checked = Vec::new();
        match std::fs::metadata(path)?.is_dir() {
            true => toml_files(path, &mut checked)?,
            false => checked.push(path.to_path_buf()),
        }
        let mut bundled_files = Vec::new();
        let mut bundled_areas = AreaIndex::new();
        let mut bundled_effects = None;
        if let Some(dir) = bundled {
            toml_files(dir, &mut bundled_files)?;
            bundled_areas = index_areas(dir).map(|(index, _)| index).unwrap_or_default();
            let effects = Some(dir.join("effects")).filter(|d| d.is_dir());
            let mut set = DefinitionSet::new();
            set.add_from_dir(effects.as_deref().unwrap_or(dir));
            bundled_effects = Some(set);
        }
        Ok(Self {
            report: CheckReport::default(),
            checked,
            bundled: bundled_files,
            bundled_areas,
            areas: HashMap::new(),
            bundled_effects,
            effects: HashMap::new(),
        })
    }

    pub(super) fn check(&mut self) -> io::Result<()> {
        for path in self.checked.clone() {
            let content = match std::fs::read_to_string(&path) {
                Ok(content) => content,
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    self.file_problem(&path, None, "unreadable", "not a text file in UTF-8");
                    continue;
                }
                Err(e) => return Err(e),
            };
            match Source::parse(&content) {
                Ok(source) if is_effect_file(&path, source.root()) => self.effect_file(&path, &content, &source),
                Ok(source) => self.encounter_file(&path, &content, &source),
                Err(e) => self.parse_error(&path, &content, &e, "syntax"),
            }
        }
        self.report
            .problems
            .sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
        Ok(())
    }

    // ───────────────────────────────────────────────────────────────────────
    // Reporting
    // ───────────────────────────────────────────────────────────────────────

    pub(super) fn add(&mut self, findings: Vec<Finding>, path: &Path, source: &Source) {
        let problems = findings.into_iter().map(|f| f.into_problem(path, Some(source)));
        self.report.problems.extend(problems);
    }

    pub(super) fn file_problem(&mut self, path: &Path, line: Option<usize>, code: &'static str, message: &str) {
        self.report.problems.push(Problem {
            line,
            ..Problem::of_file(path, Level::Error, code, message.to_string())
        });
    }

    pub(super) fn note(&mut self, path: &Path, note: &str) {
        self.report.notes.push(format!("{}: {note}", path.display()));
    }

    pub(super) fn newer(&mut self, path: &Path, version: u32, supported: u32) {
        let message = DslError::Newer { version, supported }.to_string();
        self.file_problem(path, None, "newer-version", &message);
    }

    /// Serde's own error, unless the walk already explained that line
    pub(super) fn parse_error(&mut self, path: &Path, content: &str, e: &toml::de::Error, code: &'static str) {
        let line = e.span().map(|span| line_of(content, span.start));
        let explained = self
            .report
            .problems
            .iter()
            .any(|p| p.file == path && p.line == line && p.level == Level::Error);
        if !explained {
            self.file_problem(path, line, code, e.message());
        }
        self.note(path, "triggers and references are checked once the file loads");
    }

    // ───────────────────────────────────────────────────────────────────────
    // Effect files
    // ───────────────────────────────────────────────────────────────────────

    fn effect_file(&mut self, path: &Path, content: &str, source: &Source) {
        if is_user_file(path, source.root()) {
            return self.user_effects(path, content, source);
        }
        if let Some(version) = newer_version(content, EFFECTS_DSL_VERSION) {
            return self.newer(path, version, EFFECTS_DSL_VERSION);
        }
        self.add(check_shape(source.root(), &EFFECT_FILE), path, source);
        let effects = match parse_unchecked(content) {
            Ok(config) => config.effects,
            Err(DslError::Parse(e)) => return self.parse_error(path, content, &e, "invalid"),
            Err(e) => return self.file_problem(path, None, "invalid", &e.to_string()),
        };

        let mut findings = duplicate_effects(&effects);
        for (i, effect) in effects.iter().enumerate() {
            findings.extend(check_effect(effect, i));
            let bad = in_effect(effect, i);
            findings.extend(bad.iter().map(|bad| bad.finding("the whole file is refused")));
            if let Some(other) = self.effects.get(&effect.id).filter(|p| *p != path) {
                let message = format!("already in {}, which is the one used", other.display());
                let spot = Spot::new(&effect.id, "effect", i).key("id");
                findings.push(spot.error("duplicate-id", message));
            }
        }
        self.add(findings, path, source);
        for effect in effects {
            self.effects.entry(effect.id).or_insert_with(|| path.to_path_buf());
        }
    }

    fn user_effects(&mut self, path: &Path, content: &str, source: &Source) {
        if let Some((version, supported)) = user_overrides::newer(content) {
            return self.newer(path, version, supported);
        }
        self.add(check_shape(source.root(), &EFFECT_FILE), path, source);
        let none = DefinitionSet::new();
        let bundled = self.bundled_effects.as_ref();
        let entries = match user_overrides::preview(content, bundled.unwrap_or(&none)) {
            Ok(entries) => entries,
            Err(e) => return self.parse_error(path, content, &e, "invalid"),
        };

        let known: Vec<String> = bundled
            .iter()
            .flat_map(|set| set.iter())
            .map(|e| e.id.clone())
            .collect();
        let has_bundled = bundled.is_some();
        let mut findings = Vec::new();
        let mut effects = Vec::new();
        for (i, entry) in entries.into_iter().enumerate() {
            let spot = Spot::new(&entry.id, "effect", i);
            if !entry.changes.is_empty() {
                self.note(path, &format!("changes {}: {}", entry.id, entry.changes.join(", ")));
            }
            match entry.effect {
                Ok(effect) => {
                    findings.extend(check_effect(&effect, i));
                    let bad = in_effect(&effect, i);
                    findings.extend(bad.iter().map(|bad| bad.finding("the effect is skipped")));
                    effects.push(effect);
                }
                Err(_) if !has_bundled => {
                    let note = format!("{} was not checked: that needs the bundled effects", entry.id);
                    self.note(path, &note);
                }
                Err(e) => {
                    let ids = known.iter().map(String::as_str);
                    let message = format!("skipped, {}{}", e.message(), hint(&entry.id, ids));
                    findings.push(spot.error("invalid", message));
                }
            }
        }
        findings.extend(duplicate_effects(&effects));
        self.add(findings, path, source);
    }
}

fn duplicate_effects(effects: &[EffectDefinition]) -> Vec<Finding> {
    let ids: Vec<&str> = effects.iter().map(|e| e.id.as_str()).collect();
    repeated(&ids)
        .into_iter()
        .map(|i| {
            Spot::new(ids[i], "effect", i)
                .key("id")
                .error("duplicate-id", "another effect of this file has the same id")
        })
        .collect()
}

pub(crate) fn toml_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut paths = std::fs::read_dir(dir)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    for path in paths {
        if path.is_dir() {
            toml_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            out.push(path);
        }
    }
    Ok(())
}

fn is_effect_file(path: &Path, root: &DeTable) -> bool {
    if root.contains_key("boss") || root.contains_key("area") || base_name(path).is_some() {
        return false;
    }
    root.iter().any(|(key, _)| key.get_ref().starts_with("effect"))
        || path.file_name().is_some_and(|n| n == "effects.toml")
        || path
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "effects")
}

/// The user's override file, whose entries hold only what differs from a bundled effect
fn is_user_file(path: &Path, root: &DeTable) -> bool {
    let has_reset = || {
        root.get("effect")
            .and_then(|v| v.get_ref().as_array())
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|e| e.get_ref().as_table().is_some_and(|t| t.contains_key("reset")))
            })
    };
    path.file_name().is_some_and(|n| n == "effects.toml") || root.contains_key("dsl_version") || has_reset()
}
