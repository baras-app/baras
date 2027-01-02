//! Everything the program says beside its data: one line each, for people or as JSON

use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

use baras_engine::dsl::{Level as ProblemLevel, Problem};
use baras_engine::shown;
use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

static AS_JSON: AtomicBool = AtomicBool::new(false);
static QUIET: AtomicBool = AtomicBool::new(false);

pub fn write_json() {
    AS_JSON.store(true, Ordering::Relaxed);
}

/// Only errors
pub fn be_quiet() {
    QUIET.store(true, Ordering::Relaxed);
}

pub fn error(text: impl fmt::Display) {
    line("error", &text.to_string(), Map::new());
}

pub fn warning(text: impl fmt::Display) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line("warning", &text.to_string(), Map::new());
}

pub fn note(text: impl fmt::Display) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line("note", &text.to_string(), Map::new());
}

/// A mistake in a definition file, as compilers write theirs: `file:line: level[code] item: message`
pub fn problem(problem: &Problem) {
    if problem.level == ProblemLevel::Warning && QUIET.load(Ordering::Relaxed) {
        return;
    }
    if !AS_JSON.load(Ordering::Relaxed) {
        return print(format_args!("{problem}"));
    }
    let mut more = Map::new();
    more.insert("file".into(), shown(&problem.file).to_string().into());
    more.insert("line".into(), problem.line.into());
    more.insert("code".into(), problem.code.into());
    more.insert("item".into(), problem.item.as_str().into());
    more.insert("message".into(), problem.message.as_str().into());
    line(&problem.level.to_string(), &problem.to_string(), more);
}

fn line(level: &str, text: &str, more: Map<String, Value>) {
    if !AS_JSON.load(Ordering::Relaxed) {
        return print(format_args!("{level}: {text}"));
    }
    let mut object = more;
    object.insert("level".into(), level.into());
    object.insert("text".into(), text.into());
    print(format_args!("{}", Value::Object(object)));
}

/// A closed standard error is nobody's loss
fn print(line: fmt::Arguments<'_>) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

/// Where the engine logs the problems its loader finds
const ENGINE_PROBLEMS: &str = "baras_engine::dsl::rules::problem";

/// The engine's log lines, in the same shape
pub struct EngineLines;

impl<S: Subscriber> Layer<S> for EngineLines {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut said = Said::default();
        event.record(&mut said);
        // `Definitions::load` has said these, with what became of the entry
        if event.metadata().target() == ENGINE_PROBLEMS && said.message.contains(" error[") {
            return;
        }
        let level = match *event.metadata().level() {
            Level::ERROR => "error",
            Level::WARN => "warning",
            Level::INFO => "info",
            Level::DEBUG => "debug",
            Level::TRACE => "trace",
        };
        if AS_JSON.load(Ordering::Relaxed) {
            let fields = said.fields.into_iter().map(|(name, value)| (name.to_string(), value));
            return line(level, &said.message, fields.collect());
        }
        let mut text = said.message;
        for (name, value) in &said.fields {
            text.push_str(&format!(" {name}={value}"));
        }
        line(level, &text, Map::new());
    }
}

#[derive(Default)]
struct Said {
    message: String,
    /// In the order the line gives them
    fields: Vec<(&'static str, Value)>,
}

impl Said {
    fn put(&mut self, field: &Field, value: Value) {
        match (field.name(), value) {
            ("message", Value::String(message)) => self.message = message,
            (name, value) => self.fields.push((name, value)),
        }
    }
}

impl Visit for Said {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.put(field, format!("{value:?}").into());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.put(field, value.into());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.put(field, value.into());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.put(field, value.into());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.put(field, value.into());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.put(field, value.into());
    }
}
