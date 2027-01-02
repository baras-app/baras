use std::fmt::Display;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::fields::{ENTITY_FILTERS, OLD_TRIGGERS, REMOVED};
use crate::dsl::Level;
use crate::dsl::rules::{At, Finding, hint};
use crate::game_data::{Discipline, Role};

pub(super) enum Shape {
    /// Not looked into; a value of the wrong type is serde's to report
    Leaf,
    Word {
        values: &'static [&'static str],
        /// (old, new)
        old: &'static [(&'static str, &'static str)],
    },
    Difficulty,
    GroupSize,
    Role,
    Discipline,
    DisciplineFilter,
    EntityFilter,
    List(&'static Shape),
    OneOrMany(&'static Shape),
    /// A plain value or a table
    OrTable(&'static [Field]),
    Table(&'static [Field]),
    /// Tables with an id, reported by it: (kind, fields)
    Items(&'static str, &'static [Field]),
    /// (value of `type`, fields)
    Tagged(&'static [(&'static str, &'static [Field])]),
}

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub name: &'static str,
    shape: &'static Shape,
    also: Option<&'static str>,
    formerly: Option<&'static str>,
    deprecated: Option<&'static str>,
    unread: bool,
}

pub(super) const fn field(name: &'static str, shape: &'static Shape) -> Field {
    Field {
        name,
        shape,
        also: None,
        formerly: None,
        deprecated: None,
        unread: false,
    }
}

impl Field {
    pub(super) const fn also(mut self, name: &'static str) -> Self {
        self.also = Some(name);
        self
    }

    pub(super) const fn formerly(mut self, name: &'static str) -> Self {
        self.formerly = Some(name);
        self
    }

    pub(super) const fn deprecated(mut self, instead: &'static str) -> Self {
        self.deprecated = Some(instead);
        self
    }

    pub(super) const fn unread(mut self) -> Self {
        self.unread = true;
        self
    }

    pub(super) fn is_named(&self, key: &str) -> bool {
        self.name == key || self.also == Some(key) || self.formerly == Some(key)
    }
}

/// The item a value belongs to and its path inside it
struct Here {
    item: String,
    field: String,
}

impl Here {
    fn key(&self, key: &str) -> Self {
        Self {
            item: self.item.clone(),
            field: match self.field.is_empty() {
                true => key.to_string(),
                false => format!("{}.{key}", self.field),
            },
        }
    }

    fn at(&self, index: usize) -> Self {
        Self {
            item: self.item.clone(),
            field: format!("{}[{index}]", self.field),
        }
    }
}

pub(super) fn check_shape(root: &DeTable, shape: &Shape) -> Vec<Finding> {
    let mut walk = Walk { out: Vec::new() };
    if let Shape::Table(fields) = shape {
        let here = Here {
            item: "file".to_string(),
            field: String::new(),
        };
        walk.table(fields, root, &here, None);
    }
    walk.out
}

struct Walk {
    out: Vec<Finding>,
}

impl Walk {
    fn report(&mut self, level: Level, code: &'static str, here: &Here, offset: usize, message: impl Display) {
        self.out.push(Finding {
            level,
            code,
            item: here.item.clone(),
            message: format!("{}: {message}", here.field),
            at: At::Offset(offset),
        });
    }

    fn value(&mut self, shape: &Shape, value: &Spanned<DeValue>, here: &Here) {
        let offset = value.span().start;
        let v = value.get_ref();
        match shape {
            Shape::Leaf => {}
            Shape::Word { values, old } => {
                let Some(word) = v.as_str() else { return };
                if let Some((_, new)) = old.iter().find(|(name, _)| *name == word) {
                    let message = format!("`{word}` is an old name, use `{new}`");
                    self.report(Level::Warning, "deprecated", here, offset, message);
                } else {
                    self.word(word, values, here, offset);
                }
            }
            Shape::Difficulty => {
                if let Some(word) = v.as_str()
                    && !is_difficulty(word)
                {
                    let tiers = ["story", "veteran", "master"];
                    let message = format!(
                        "`{word}` is no difficulty, so it never matches{}. Use story, veteran or master, with _4, _8 or _16 for one group size",
                        hint(word, tiers)
                    );
                    self.report(Level::Error, "unknown-value", here, offset, message);
                }
            }
            Shape::GroupSize => {
                if let Some(size) = v.as_integer()
                    && !matches!(size.as_str(), "4" | "8" | "16")
                {
                    let message = format!("a group of {} does not exist, use 4, 8 or 16", size.as_str());
                    self.report(Level::Error, "unknown-value", here, offset, message);
                }
            }
            Shape::Role => {
                if let Some(word) = v.as_str() {
                    self.word(word, &ROLES.map(Role::as_str), here, offset);
                }
            }
            Shape::Discipline | Shape::DisciplineFilter => {
                let Some(word) = v.as_str() else { return };
                let mut names: Vec<String> = Discipline::all().iter().map(|d| format!("{d:?}")).collect();
                if matches!(shape, Shape::DisciplineFilter) {
                    names.extend(ROLES.map(|r| r.as_str().to_string()));
                }
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                self.word(word, &names, here, offset);
            }
            Shape::EntityFilter => self.entity_filter(v, here, offset),
            Shape::List(inner) => {
                let Some(array) = v.as_array() else { return };
                for (i, element) in array.iter().enumerate() {
                    self.value(inner, element, &here.at(i));
                }
            }
            Shape::OneOrMany(inner) => match v.as_array() {
                Some(array) => {
                    for (i, element) in array.iter().enumerate() {
                        self.value(inner, element, &here.at(i));
                    }
                }
                None => self.value(inner, value, here),
            },
            Shape::OrTable(fields) | Shape::Table(fields) => {
                if let Some(table) = v.as_table() {
                    self.table(fields, table, here, None);
                }
            }
            Shape::Items(kind, fields) => {
                let Some(array) = v.as_array() else { return };
                for (i, element) in array.iter().enumerate() {
                    let Some(table) = element.get_ref().as_table() else {
                        continue;
                    };
                    let id = ["id", "name"]
                        .iter()
                        .find_map(|key| table.get(*key)?.get_ref().as_str())
                        .map_or_else(|| format!("#{}", i + 1), String::from);
                    let here = Here {
                        item: match kind.is_empty() {
                            true => id,
                            false => format!("{} {kind} {id}", here.item),
                        },
                        field: String::new(),
                    };
                    self.table(fields, table, &here, None);
                }
            }
            Shape::Tagged(variants) => {
                let Some(table) = v.as_table() else { return };
                let Some(tag) = table.get("type") else { return };
                let Some(name) = tag.get_ref().as_str() else { return };
                let renamed = OLD_TRIGGERS.iter().find(|(old, _)| *old == name).map(|(_, new)| *new);
                if let Some(new) = renamed {
                    let message = format!("`{name}` is an old name, use `{new}`");
                    self.report(
                        Level::Warning,
                        "deprecated",
                        &here.key("type"),
                        tag.span().start,
                        message,
                    );
                }
                let name = renamed.unwrap_or(name);
                match variants.iter().find(|(variant, _)| *variant == name) {
                    Some((_, fields)) => self.table(fields, table, here, Some("type")),
                    None => {
                        let names: Vec<&str> = variants.iter().map(|(variant, _)| *variant).collect();
                        self.word(name, &names, &here.key("type"), tag.span().start);
                    }
                }
            }
        }
    }

    fn word(&mut self, word: &str, values: &[&str], here: &Here, offset: usize) {
        if !values.contains(&word) {
            let message = match hint(word, values.iter().copied()) {
                none if none.is_empty() && values.len() <= 16 => {
                    format!("unknown value `{word}`, use one of: {}", values.join(", "))
                }
                hint => format!("unknown value `{word}`{hint}"),
            };
            self.report(Level::Error, "unknown-value", here, offset, message);
        }
    }

    fn entity_filter(&mut self, v: &DeValue, here: &Here, offset: usize) {
        if let Some(table) = v.as_table() {
            for (key, _) in table.iter().filter(|(key, _)| &**key.get_ref() != "selector") {
                let name: &str = key.get_ref();
                let message = "unknown field; a table here is `{ selector = [...] }`";
                self.report(
                    Level::Error,
                    "unknown-field",
                    &here.key(name),
                    key.span().start,
                    message,
                );
            }
            return;
        }
        let new = match v.as_str() {
            Some("group_members") => "any_player",
            Some("group_members_except_local") => "other_players",
            Some(word) => return self.word(word, ENTITY_FILTERS, here, offset),
            None => return,
        };
        let message = format!("`{}` is an old name, use `{new}`", v.as_str().unwrap_or_default());
        self.report(Level::Warning, "deprecated", here, offset, message);
    }

    fn table(&mut self, fields: &[Field], table: &DeTable, here: &Here, tag: Option<&str>) {
        for (key, value) in table.iter() {
            let name: &str = key.get_ref();
            if Some(name) == tag {
                continue;
            }
            let offset = key.span().start;
            let at = here.key(name);
            let Some(field) = fields.iter().find(|f| f.is_named(name)) else {
                if REMOVED.contains(&name) {
                    let message = "nothing reads this since the ability queue was removed";
                    self.report(Level::Warning, "unread-field", &at, offset, message);
                } else {
                    let message = format!("unknown field, ignored{}", hint(name, fields.iter().map(|f| f.name)));
                    self.report(Level::Error, "unknown-field", &at, offset, message);
                }
                continue;
            };
            if field.formerly == Some(name) {
                let message = format!("old name of `{}`", field.name);
                self.report(Level::Warning, "deprecated", &at, offset, message);
            }
            if let Some(instead) = field.deprecated
                && !is_default(value.get_ref())
            {
                self.report(
                    Level::Warning,
                    "deprecated",
                    &at,
                    offset,
                    format!("deprecated, {instead}"),
                );
            }
            if field.unread {
                self.report(Level::Warning, "unread-field", &at, offset, "nothing reads this field");
            }
            match name {
                "reset" => self.reset(fields, value, &at),
                _ => self.value(field.shape, value, &at),
            }
        }
    }

    /// Names fields of the entry it is in
    fn reset(&mut self, fields: &[Field], value: &Spanned<DeValue>, here: &Here) {
        let Some(names) = value.get_ref().as_array() else {
            let message = "it does nothing like this, write `reset = [\"field\"]`";
            return self.report(Level::Error, "unknown-value", here, value.span().start, message);
        };
        for name in names {
            let Some(word) = name.get_ref().as_str() else { continue };
            let (key, sub) = match word.split_once('.') {
                Some((key, sub)) => (key, Some(sub)),
                None => (word, None),
            };
            let field = fields.iter().find(|f| f.is_named(key));
            let is_known = match (field.map(|f| f.shape), sub) {
                (None, _) => false,
                (Some(Shape::Items(..)), _) => false,
                (Some(_), None) => true,
                (Some(Shape::Table(inner)), Some(sub)) => inner.iter().any(|f| f.is_named(sub)),
                (Some(_), Some(_)) => false,
            };
            if !is_known {
                let message = format!(
                    "there is no field `{word}` to clear{}",
                    hint(word, fields.iter().map(|f| f.name))
                );
                self.report(Level::Error, "unknown-field", here, name.span().start, message);
            }
        }
    }
}

const ROLES: [Role; 3] = [Role::Tank, Role::Healer, Role::Dps];

fn is_default(value: &DeValue) -> bool {
    value.as_bool() == Some(false) || value.as_array().is_some_and(|a| a.is_empty())
}

/// As `Difficulty::matches_config_key` reads it
fn is_difficulty(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let tier = ["_4", "_8", "_16"]
        .iter()
        .find_map(|size| key.strip_suffix(size))
        .unwrap_or(&key);
    matches!(tier, "story" | "veteran" | "master")
}
