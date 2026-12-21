use crate::types::Color;
use wasm_bindgen::JsValue;

/// Ignores failures instead of panicking
pub fn js_set(obj: &JsValue, key: &str, value: &JsValue) {
    let _ = js_sys::Reflect::set(obj, &JsValue::from_str(key), value);
}

/// ECharts can't read CSS variables, so chart options resolve theme colors through this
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

/// 16 unless desktop text scaling or a user stylesheet changes it, for px sizes that should grow with the text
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

/// Escaped for a JS template literal: Windows paths hold backslashes
pub fn copy_to_clipboard(text: &str) {
    let escaped = text.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${");
    let _ = js_sys::eval(&format!("navigator.clipboard.writeText(`{escaped}`)"));
}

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

pub fn color_to_hex(color: &Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

pub fn default_true() -> bool {
    true
}

/// Call right after switching tabs: it waits a frame for the render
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
