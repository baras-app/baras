//! Main-window display preferences besides the theme (`theme.rs`): UI scale,
//! fonts, row density, clock format and reduced motion. Fonts are inline
//! variables on `<html>`, density and motion are data attributes the
//! stylesheets key off, and scale is the webview's own zoom.

use dioxus::prelude::*;
use wasm_bindgen::JsCast;

use baras_types::{Density, DisplaySettings};

use crate::api;
use crate::components::{ToastManager, ToastSeverity, use_toast};

#[derive(Clone, Copy)]
pub struct Display {
    pub settings: Signal<DisplaySettings>,
    toast: ToastManager,
}

/// Create the display state and provide it as context
pub fn use_display() -> Display {
    let display = Display {
        settings: use_signal(DisplaySettings::default),
        toast: use_toast(),
    };
    use_context_provider(|| display);
    display
}

impl Display {
    /// Adopt the saved config without writing it back
    pub fn load(mut self, settings: DisplaySettings) {
        self.settings.set(settings);
        self.apply();
    }

    /// Change one setting: applies now, and the same change is patched into
    /// the saved config (so it never overwrites the theme fields `ThemeCtl` owns)
    pub fn update(mut self, change: impl Fn(&mut DisplaySettings) + 'static) {
        change(&mut self.settings.write());
        self.apply();
        let mut toast = self.toast;
        spawn(async move {
            if let Err(err) = api::patch_config(move |cfg| change(&mut cfg.display)).await {
                toast.show(format!("Failed to save display settings: {err}"), ToastSeverity::Normal);
            }
        });
    }

    fn apply(self) {
        let s = self.settings.peek().clone();
        let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        else {
            return;
        };
        if let Ok(html) = root.clone().dyn_into::<web_sys::HtmlElement>() {
            let style = html.style();
            for (var, font) in [("--ui-font", &s.ui_font), ("--numbers-font", &s.numbers_font)] {
                let _ = match font.is_empty() {
                    true => style.remove_property(var).map(drop),
                    false => style.set_property(var, &format!("\"{font}\"")),
                };
            }
        }
        let _ = match s.density {
            Density::Standard => root.remove_attribute("data-density"),
            Density::Compact => root.set_attribute("data-density", "compact"),
            Density::Comfortable => root.set_attribute("data-density", "comfortable"),
        };
        let _ = match s.reduce_motion {
            true => root.set_attribute("data-motion", "reduce"),
            false => root.remove_attribute("data-motion"),
        };
        let scale = f64::from(s.ui_scale) / 100.0;
        spawn(async move {
            let _ = api::set_ui_zoom(scale).await;
        });
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Clock format
// ─────────────────────────────────────────────────────────────────────────────

/// The 12-hour clock setting; reading it while rendering subscribes the
/// component. False outside any component (unit tests, raw DOM listeners),
/// where there is no context to read
pub fn clock_12h() -> bool {
    let in_component = dioxus::core::Runtime::try_current().is_some_and(|rt| rt.try_current_scope_id().is_some());
    in_component && try_consume_context::<Display>().is_some_and(|d| d.settings.read().clock_12h)
}

/// The item rating after player names; subscribes like `clock_12h`. On by
/// default outside any component
pub fn show_item_rating() -> bool {
    let in_component = dioxus::core::Runtime::try_current().is_some_and(|rt| rt.try_current_scope_id().is_some());
    !in_component || try_consume_context::<Display>().is_none_or(|d| d.settings.read().show_item_rating)
}

/// A time of day: "21:05", or "9:05 PM" on the 12-hour clock. `tail` follows
/// the minutes as is (":09", ":09.123") and lands before the AM/PM
pub fn clock(h12: bool, hour: u32, minute: u32, tail: &str) -> String {
    if !h12 {
        return format!("{hour:02}:{minute:02}{tail}");
    }
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let h = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{h}:{minute:02}{tail} {suffix}")
}

/// Short month names, January first
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Jan 18, 3:45 PM" (or "Jan 18, 15:45") from a `YYYY-MM-DDTHH:MM:SS` stamp;
/// the stamp unchanged when it isn't one
pub fn date_clock(h12: bool, iso: &str) -> String {
    let month = iso
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = iso.get(8..10).and_then(|d| d.parse::<u32>().ok());
    match (month, day) {
        (Some(m), Some(d)) => format!("{m} {d}, {}", clock_iso(h12, iso, false)),
        _ => iso.to_string(),
    }
}

/// "Jan 18, 2026" from a `YYYY-MM-DD…` stamp; the stamp unchanged when it
/// isn't one
pub fn date_short(iso: &str) -> String {
    let month = iso
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = iso.get(8..10).and_then(|d| d.parse::<u32>().ok());
    match (iso.get(..4), month, day) {
        (Some(y), Some(m), Some(d)) => format!("{m} {d}, {y}"),
        _ => iso.to_string(),
    }
}

/// The clock part of a `YYYY-MM-DDTHH:MM:SS` stamp, with or without seconds;
/// the stamp unchanged when it isn't one
pub fn clock_iso(h12: bool, iso: &str, seconds: bool) -> String {
    let field = |r: std::ops::Range<usize>| iso.get(r).and_then(|v| v.parse::<u32>().ok());
    match (field(11..13), field(14..16)) {
        (Some(h), Some(m)) => clock(h12, h, m, if seconds { iso.get(16..19).unwrap_or("") } else { "" }),
        _ => iso.to_string(),
    }
}
