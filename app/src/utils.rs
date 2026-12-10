//! Utility functions
//!
//! Helper functions used across the frontend.

use crate::types::Color;
use wasm_bindgen::JsValue;

/// Set a property on a JS object. Silently ignores failures.
/// Use this instead of js_sys::Reflect::set().unwrap() to prevent panics.
pub fn js_set(obj: &JsValue, key: &str, value: &JsValue) {
    let _ = js_sys::Reflect::set(obj, &JsValue::from_str(key), value);
}

/// Resolve a CSS custom property (e.g. `--text-muted`) on the root element.
/// ECharts can't read CSS variables, so chart options resolve theme colors through this.
pub fn css_var(name: &str) -> String {
    web_sys::window()
        .and_then(|w| {
            let root = w.document()?.document_element()?;
            w.get_computed_style(&root).ok().flatten()
        })
        .and_then(|style| style.get_property_value(name).ok())
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

/// Root font size in px (16 unless desktop text scaling or a user stylesheet
/// changes it), for px sizes set from Rust that should grow with the text
pub fn rem_px() -> f64 {
    web_sys::window()
        .and_then(|w| {
            let root = w.document()?.document_element()?;
            w.get_computed_style(&root).ok().flatten()
        })
        .and_then(|style| style.get_property_value("font-size").ok())
        .and_then(|v| v.trim().trim_end_matches("px").parse().ok())
        .unwrap_or(16.0)
}

/// Copy text through the page's navigator (escaped for a JS template literal;
/// paths can hold backslashes on Windows)
pub fn copy_to_clipboard(text: &str) {
    let escaped = text.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${");
    let _ = js_sys::eval(&format!("navigator.clipboard.writeText(`{escaped}`)"));
}

/// Parse a hex color string (e.g., "#ff0000") to RGBA bytes
pub fn parse_hex_color(hex: &str) -> Option<Color> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b, 255])
}

/// Format a Color as a hex string for HTML color inputs
pub fn color_to_hex(color: &Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// Default function for serde that returns true
pub fn default_true() -> bool {
    true
}

/// Scroll the `data-tip="{anchor}"` element into view and outline it for a
/// moment. Call right after switching tabs: it waits a frame for the render.
pub async fn reveal(anchor: &str) {
    gloo_timers::future::TimeoutFuture::new(100).await;
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector(&format!("[data-tip=\"{anchor}\"]")).ok().flatten())
    else {
        return;
    };
    el.scroll_into_view();
    let _ = el.class_list().add_1("tip-target");
    gloo_timers::future::TimeoutFuture::new(2500).await;
    let _ = el.class_list().remove_1("tip-target");
}
