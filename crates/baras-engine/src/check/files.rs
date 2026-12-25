use crate::shown;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use toml::de::DeTable;

use super::CheckReport;
use super::effects::check_effect;
use super::fields::EFFECT_FILE;
use super::shape::check_shape;
use crate::dsl::loader::{add_to_index, is_retired_copy, toml_files};
use crate::dsl::rules::{Finding, Source, Spot, hint, in_effect, line_of, repeated};
use crate::dsl::{AreaIndex, DslError, Level, Problem, newer_version};
#[cfg(feature = "internals")]
use crate::effects::catalogue::Catalogue;
use crate::effects::{DefinitionSet, EFFECTS_DSL_VERSION, EffectDefinition, parse_unchecked, user_overrides};

/// The files under check and what the ones before them defined
pub(super) struct Files {
    pub report: CheckReport,
    pub checked: Vec<PathBuf>,
    /// The bundled areas with the files under check on top
    pub index: AreaIndex,
    pub has_bundled: bool,
    bundled_effects: Option<DefinitionSet>,
    effects: HashMap<String, PathBuf>,
}

impl Files {
    pub(super) fn new(path: &Path, bundled: Option<&Path>) -> io::Result<Self> {
        let mut checked = Vec::new();
        match std::fs::metadata(path)?.is_dir() {
            true => {
                toml_files(path, &mut checked)?;
                checked.retain(|file| !is_retired_copy(file) && !is_catalogue(path, file));
            }
            false => checked.push(path.to_path_buf()),
        }
        let mut index = AreaIndex::new();
        let mut bundled_files = Vec::new();
        let mut bundled_effects = None;
        if let Some(dir) = bundled {
            toml_files(dir, &mut bundled_files)?;
            add_to_index(&mut index, bundled_files.clone(), false);
            let effects = Some(dir.join("effects")).filter(|d| d.is_dir());
            let mut set = DefinitionSet::new();
            set.add_from_dir(effects.as_deref().unwrap_or(dir));
            #[cfg(feature = "internals")]
            set.add_definitions(Catalogue::load_dir(&dir.join("catalogue")).effects, false);
            bundled_effects = Some(set);
        }
        // The bundled files themselves can be under check
        let known: HashSet<PathBuf> = bundled_files.iter().filter_map(|f| f.canonicalize().ok()).collect();
        let own = checked
            .iter()
            .filter(|f| f.canonicalize().is_ok_and(|f| !known.contains(&f)));
        add_to_index(&mut index, own.cloned(), true);
        Ok(Self {
            report: CheckReport::default(),
            checked,
            index,
            has_bundled: bundled.is_some(),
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
        // The loader's word for what the walk through the fields explains better
        let explained: HashSet<(PathBuf, Option<usize>)> = (self.report.problems.iter())
            .filter(|p| p.level == Level::Error && p.code != "invalid")
            .map(|p| (p.file.clone(), p.line))
            .collect();
        self.report
            .problems
            .retain(|p| p.code != "invalid" || p.line.is_none() || !explained.contains(&(p.file.clone(), p.line)));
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
        self.report.notes.push(format!("{}: {note}", shown(path)));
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
                let message = format!("already in {}, which is the one used", shown(other));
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

fn is_effect_file(path: &Path, root: &DeTable) -> bool {
    if root.contains_key("boss") || root.contains_key("area") {
        return false;
    }
    root.iter().any(|(key, _)| key.get_ref().starts_with("effect"))
        || path.file_name().is_some_and(|n| n == "effects.toml")
        || path
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "effects")
}

/// The effect catalogue and what the app keeps about it, which are no definition files
fn is_catalogue(root: &Path, file: &Path) -> bool {
    file.strip_prefix(root)
        .is_ok_and(|file| file.to_string_lossy().starts_with("catalogue"))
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
