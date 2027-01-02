//! `tracing` in the page: everything to the web console, warnings and errors also to `baras.log`

use std::fmt::{Debug, Write};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// From `app/src-tauri/src/page_log.js`, which also counts repeats. Not there outside the app (`just ui-check`)
    #[wasm_bindgen(js_namespace = window, js_name = barasLog, catch)]
    fn to_log_file(level: &str, text: &str) -> Result<(), JsValue>;
}

pub fn init() {
    let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry().with(PageLog));
}

struct PageLog;

impl<S: Subscriber> Layer<S> for PageLog {
    fn enabled(&self, metadata: &tracing::Metadata<'_>, _: Context<'_, S>) -> bool {
        *metadata.level() <= Level::INFO
    }

    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut text = Text::default();
        event.record(&mut text);
        let target = event.metadata().target();
        // Ours are marked by the log file
        if !target.starts_with(env!("CARGO_CRATE_NAME")) {
            text.message.insert_str(0, ": ");
            text.message.insert_str(0, target);
        }
        let text = text.message + &text.fields;
        match *event.metadata().level() {
            Level::ERROR => {
                web_sys::console::error_1(&text.as_str().into());
                let _ = to_log_file("error", &text);
            }
            Level::WARN => {
                web_sys::console::warn_1(&text.as_str().into());
                let _ = to_log_file("warn", &text);
            }
            _ => web_sys::console::info_1(&text.into()),
        }
    }
}

/// `message field=value field="text"`, like the lines of the backend
#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let _ = match field.name() {
            "message" => write!(self.message, "{value:?}"),
            name => write!(self.fields, " {name}={value:?}"),
        };
    }
}
