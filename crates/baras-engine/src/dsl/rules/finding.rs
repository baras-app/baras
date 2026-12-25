use std::fmt::{Display, Write};
use std::path::Path;

use super::source::Source;
use super::{Level, Problem};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    Key(&'static str),
    At(usize),
}

/// Where a finding is, before it has a line
#[derive(Debug, Clone)]
pub(crate) enum At {
    Steps(Vec<Step>),
    Offset(usize),
}

#[derive(Debug, Clone)]
pub(crate) struct Finding {
    pub level: Level,
    pub code: &'static str,
    pub item: String,
    pub message: String,
    pub at: At,
}

impl Finding {
    pub(crate) fn at_offset(self, offset: usize) -> Self {
        Self {
            at: At::Offset(offset),
            ..self
        }
    }

    /// A finding about an item checked alone, moved to its boss and row in the file
    pub(crate) fn placed(mut self, boss: usize, row: usize) -> Self {
        if let At::Steps(steps) = &mut self.at
            && let [_, Step::At(b), _, Step::At(r), ..] = steps.as_mut_slice()
        {
            (*b, *r) = (boss, row);
        }
        self
    }

    /// `row` gives an item's place in the file from its list and its place there
    pub(crate) fn moved(mut self, row: impl Fn(&str, usize) -> Option<usize>) -> Self {
        if let At::Steps(steps) = &mut self.at
            && let [_, _, Step::Key(list), Step::At(at), ..] = steps.as_mut_slice()
            && let Some(row) = row(list, *at)
        {
            *at = row;
        }
        self
    }

    pub(crate) fn into_problem(self, file: &Path, source: Option<&Source>) -> Problem {
        let line = source.and_then(|s| match &self.at {
            At::Steps(steps) => s.find(steps).map(|offset| s.line(offset)),
            At::Offset(offset) => Some(s.line(*offset)),
        });
        Problem {
            file: file.to_path_buf(),
            line,
            level: self.level,
            code: self.code,
            item: self.item,
            message: self.message,
        }
    }
}

/// A place in a definition while walking it: the item it belongs to and the way there
#[derive(Debug, Clone)]
pub(crate) struct Spot {
    item: String,
    steps: Vec<Step>,
    item_depth: usize,
}

impl Spot {
    /// The file itself, for a list it holds
    pub(crate) fn file(list: &'static str) -> Self {
        Self {
            item: "file".to_string(),
            steps: vec![Step::Key(list)],
            item_depth: 1,
        }
    }

    pub(crate) fn area() -> Self {
        Self {
            item: "area".to_string(),
            steps: vec![Step::Key("area")],
            item_depth: 1,
        }
    }

    pub(crate) fn new(item: &str, list: &'static str, index: usize) -> Self {
        Self {
            item: item.to_string(),
            steps: vec![Step::Key(list), Step::At(index)],
            item_depth: 2,
        }
    }

    pub(crate) fn key(&self, key: &'static str) -> Self {
        self.step(Step::Key(key))
    }

    pub(crate) fn at(&self, index: usize) -> Self {
        self.step(Step::At(index))
    }

    fn step(&self, step: Step) -> Self {
        let mut next = self.clone();
        next.steps.push(step);
        next
    }

    /// The entry `index` of `list`, itself an item with an id
    pub(crate) fn item(&self, list: &'static str, index: usize, kind: &str, id: &str) -> Self {
        let mut next = self.key(list).at(index);
        next.item = format!("{} {kind} {id}", self.item);
        next.item_depth = next.steps.len();
        next
    }

    pub(super) fn item_name(&self) -> &str {
        &self.item
    }

    pub(super) fn field(&self) -> String {
        let mut out = String::new();
        for step in &self.steps[self.item_depth..] {
            match step {
                Step::Key(key) if out.is_empty() => out.push_str(key),
                Step::Key(key) => {
                    let _ = write!(out, ".{key}");
                }
                Step::At(index) => {
                    let _ = write!(out, "[{index}]");
                }
            }
        }
        out
    }

    pub(crate) fn error(&self, code: &'static str, message: impl Display) -> Finding {
        self.finding(Level::Error, code, message)
    }

    pub(crate) fn warning(&self, code: &'static str, message: impl Display) -> Finding {
        self.finding(Level::Warning, code, message)
    }

    pub(crate) fn finding(&self, level: Level, code: &'static str, message: impl Display) -> Finding {
        let field = self.field();
        Finding {
            level,
            code,
            item: self.item.clone(),
            message: match field.is_empty() {
                true => message.to_string(),
                false => format!("{field}: {message}"),
            },
            at: At::Steps(self.steps.clone()),
        }
    }
}
