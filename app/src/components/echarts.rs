use dioxus::prelude::*;
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::utils::js_set;

/// Loaded by a blocking `<script>` dx writes into the page head, so `echarts` exists before the app starts (and offline)
const _: Asset = asset!(
    "/assets/echarts.min.js",
    AssetOptions::js().with_static_head(true).with_minify(false)
);

#[wasm_bindgen]
extern "C" {
    // `catch`: when the CDN script failed to load, `echarts` is undefined and
    // the ReferenceError would otherwise unwind through wasm and wedge the UI
    #[wasm_bindgen(catch, js_namespace = echarts, js_name = init)]
    fn echarts_init(dom: &web_sys::Element, theme: &JsValue, opts: &JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = echarts, js_name = getInstanceByDom)]
    fn echarts_get_instance(dom: &web_sys::Element) -> Result<JsValue, JsValue>;
}

/// None when the element is not in the DOM (yet)
pub fn init_chart(element_id: &str) -> Option<JsValue> {
    init_with_renderer(element_id, "canvas")
}

/// SVG: text stays crisp at fractional display scales; suits charts with light data
pub fn init_svg_chart(element_id: &str) -> Option<JsValue> {
    init_with_renderer(element_id, "svg")
}

fn init_with_renderer(element_id: &str, renderer: &str) -> Option<JsValue> {
    let element = web_sys::window()?.document()?.get_element_by_id(element_id)?;
    let existing = echarts_get_instance(&element).ok()?;
    if !existing.is_null() && !existing.is_undefined() {
        return Some(existing);
    }
    let opts = json_to_js(&serde_json::json!({ "renderer": renderer }))?;
    let chart = echarts_init(&element, &JsValue::NULL, &opts).ok()?;
    hide_tooltip_on_leave(&chart);
    resize_with_host(&chart);
    Some(chart)
}

/// ECharts doesn't watch its container, so non-window layout changes would leave it at the old size.
fn resize_with_host(chart: &JsValue) {
    const BODY: &str = "const ro = new ResizeObserver((entries) => {
             if (chart.isDisposed()) { ro.disconnect(); return; }
             const r = entries[0].contentRect;
             if (r.width > 0 && r.height > 0) chart.resize();
         });
         ro.observe(chart.getDom());";
    let _ = js_sys::Function::new_with_args("chart", BODY).call1(&JsValue::NULL, chart);
}

/// ECharts doesn't cancel a pending delayed show on leave, so the tooltip would pop up and stick.
fn hide_tooltip_on_leave(chart: &JsValue) {
    let body = format!(
        "const zr = chart.getZr(); let out = false;
         zr.on('mousemove', () => {{ out = false; }});
         zr.on('globalout', () => {{
             out = true;
             setTimeout(() => {{ if (out && !chart.isDisposed()) chart.dispatchAction({{ type: 'hideTip' }}); }}, {});
         }});",
        TOOLTIP_SHOW_DELAY_MS + 20.0
    );
    let _ = js_sys::Function::new_with_args("chart", &body).call1(&JsValue::NULL, chart);
}

/// Never creates one
pub fn get_chart(element_id: &str) -> Option<JsValue> {
    let element = web_sys::window()?.document()?.get_element_by_id(element_id)?;
    let existing = echarts_get_instance(&element).ok()?;
    (!existing.is_null() && !existing.is_undefined()).then_some(existing)
}

fn method(target: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(target, &JsValue::from_str(name))
        .ok()?
        .dyn_into()
        .ok()
}

fn call0(target: &JsValue, name: &str) {
    if let Some(func) = method(target, name) {
        let _ = func.call0(target);
    }
}

/// ms; ECharts restarts the timer on each move, so a true debounce (the axis pointer still tracks live)
const TOOLTIP_SHOW_DELAY_MS: f64 = 45.0;

fn with_tooltip_delay(option: &JsValue) {
    let key = JsValue::from_str("showDelay");
    if let Ok(tooltip) = js_sys::Reflect::get(option, &JsValue::from_str("tooltip"))
        && tooltip.is_object()
        && !js_sys::Reflect::has(&tooltip, &key).unwrap_or(true)
    {
        let _ = js_sys::Reflect::set(&tooltip, &key, &JsValue::from_f64(TOOLTIP_SHOW_DELAY_MS));
    }
}

/// JS helpers for tooltip formatters: a dimmed header line and a `label ⟷ value` row
pub const TOOLTIP_ROWS_JS: &str = "var esc = function (s) { return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\"/g, '&quot;'); };\
     var tipHead = function (t) { return '<div style=\"opacity:.7;margin-bottom:2px;text-align:left\">' + t + '</div>'; };\
     var tipRow = function (label, value, style) { return '<div style=\"display:flex;gap:16px;' + (style || '') + '\"><span style=\"flex:1;text-align:left\">' + label + '</span><b style=\"text-align:right\">' + value + '</b></div>'; };";

/// `esc` in `TOOLTIP_ROWS_JS` is its JS twin
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn set_chart_option(chart: &JsValue, option: &JsValue) {
    with_tooltip_delay(option);
    if let Some(func) = method(chart, "setOption") {
        let _ = func.call1(chart, option);
    }
}

/// Plain JS objects (not Maps)
pub fn json_to_js(option: &serde_json::Value) -> Option<JsValue> {
    option
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .ok()
}

/// For JS functions, which JSON cannot carry; creates missing objects
pub fn set_js_fn(obj: &JsValue, path: &[&str], args: &str, body: &str) {
    let mut cur = obj.clone();
    for key in &path[..path.len() - 1] {
        let next = js_sys::Reflect::get(&cur, &JsValue::from_str(key))
            .ok()
            .filter(|v| v.is_object());
        cur = match next {
            Some(v) => v,
            None => {
                let v = js_sys::Object::new().into();
                let _ = js_sys::Reflect::set(&cur, &JsValue::from_str(key), &v);
                v
            }
        };
    }
    let func = js_sys::Function::new_with_args(args, body);
    let _ = js_sys::Reflect::set(&cur, &JsValue::from_str(path[path.len() - 1]), &func);
}

/// `notMerge`, so a smaller series set replaces the previous one instead of stacking
pub fn set_option_replace(chart: &JsValue, option: &JsValue) {
    with_tooltip_delay(option);
    if let Some(func) = method(chart, "setOption") {
        let _ = func.call2(chart, option, &JsValue::TRUE);
    }
}

pub fn dispose_chart(element_id: &str) {
    if let Some(chart) = get_chart(element_id) {
        call0(&chart, "dispose");
    }
    // Off the chart with it: the closures can go
    X_CLICKS.with_borrow_mut(|m| m.remove(element_id));
    SPAN_CLICKS.with_borrow_mut(|m| m.remove(element_id));
    BRUSH_ENDS.with_borrow_mut(|m| m.remove(element_id));
}

/// Draws `build()` into the element `id`, again whenever a signal it reads or the theme changes;
/// None disposes the chart. `build` is kept from the first render, so props reach it through
/// signals or a memo. `prepare(chart, js, option)` adjusts the JS option before it is set
/// (formatters) and may register handlers on the chart.
pub fn use_echart(
    id: &'static str,
    mut build: impl FnMut() -> Option<serde_json::Value> + 'static,
    prepare: impl Fn(&JsValue, &JsValue, &serde_json::Value) + 'static,
) {
    let prepare = use_hook(|| std::rc::Rc::new(prepare));
    let theme = try_use_context::<crate::theme::ActiveTheme>();
    use_effect(move || {
        // Colors resolve from CSS when the option is built
        if let Some(crate::theme::ActiveTheme(t)) = theme {
            t.read();
        }
        let option = build();
        let prepare = prepare.clone();
        spawn(async move {
            // The host exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            let Some(option) = option else {
                return dispose_chart(id);
            };
            if let (Some(chart), Some(js)) = (init_chart(id), json_to_js(&option)) {
                prepare(&chart, &js, &option);
                set_option_replace(&chart, &js);
            }
        });
    });
    use_drop(move || dispose_chart(id));
}

/// Resolves on the next paint; two in a row let a fresh layout settle.
pub async fn next_animation_frame() {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(win) = web_sys::window() {
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });
            let _ = win.request_animation_frame(cb.unchecked_ref());
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Plot-area click → the data item in the x column nearest the cursor's height; skips `silent` series.
pub fn on_column_click(chart: &JsValue, handler: &Closure<dyn FnMut(JsValue)>) {
    const INSTALL: &str = "var zr = chart.getZr();\
        if (chart.__columnClick) zr.off('click', chart.__columnClick);\
        chart.__columnClick = function (e) {\
          var pt = [e.offsetX, e.offsetY];\
          if (!chart.containPixel('grid', pt)) return;\
          var i = Math.round(chart.convertFromPixel({ xAxisIndex: 0 }, e.offsetX));\
          var y = chart.convertFromPixel({ yAxisIndex: 0 }, e.offsetY);\
          var series = chart.getOption().series || [], best = null, gap = Infinity;\
          for (var k = 0; k < series.length; k++) {\
            if (series[k].silent) continue;\
            var d = (series[k].data || [])[i];\
            if (d === null || d === undefined) continue;\
            var v = typeof d === 'object' ? d.value : d, g = Math.abs(v - y);\
            if (best === null || g < gap) { best = d; gap = g; }\
          }\
          if (best !== null) cb(best);\
        };\
        zr.on('click', chart.__columnClick);";
    let install = js_sys::Function::new_with_args("chart, cb", INSTALL);
    let _ = install.call2(&JsValue::NULL, chart, handler.as_ref().unchecked_ref());
}

/// Span-bar chart (items `{ value, from, to }`): uses the plot area, not item hits, so it works under the always-on brush.
pub fn register_span_click(chart: &JsValue, mut sink: Signal<Option<(f64, f64)>>) {
    use wasm_bindgen::closure::Closure;
    const INSTALL: &str = "var zr = chart.getZr();\
        if (chart.__spanClick) zr.off('click', chart.__spanClick);\
        chart.__spanClick = function (e) {\
          var pt = [e.offsetX, e.offsetY];\
          if (!chart.containPixel('grid', pt)) return;\
          var c = chart.convertFromPixel({ gridIndex: 0 }, pt), x = c[0], row = Math.round(c[1]);\
          var series = chart.getOption().series || [];\
          for (var k = 0; k < series.length; k++) {\
            var d = (series[k].data || [])[row];\
            if (d && d.from !== undefined && d.from <= x && x <= d.to) { cb(d.from, d.to); return; }\
          }\
        };\
        zr.on('click', chart.__spanClick);";
    let closure = Closure::wrap(Box::new(move |from: f64, to: f64| {
        if to > from {
            sink.set(Some((from, to)));
        }
    }) as Box<dyn FnMut(f64, f64)>);
    let install = js_sys::Function::new_with_args("chart, cb", INSTALL);
    let _ = install.call2(&JsValue::NULL, chart, closure.as_ref().unchecked_ref());
    // The old handler is off the chart now: dropping its closure is safe
    SPAN_CLICKS.with_borrow_mut(|m| m.insert(dom_id(chart), closure));
}

thread_local! {
    /// One per chart, freed when replaced or the chart is disposed
    static X_CLICKS: std::cell::RefCell<std::collections::HashMap<String, wasm_bindgen::closure::Closure<dyn FnMut(f64)>>> =
        Default::default();
    static SPAN_CLICKS: std::cell::RefCell<std::collections::HashMap<String, wasm_bindgen::closure::Closure<dyn FnMut(f64, f64)>>> =
        Default::default();
    static BRUSH_ENDS: std::cell::RefCell<std::collections::HashMap<String, wasm_bindgen::closure::Closure<dyn FnMut(JsValue)>>> =
        Default::default();
}

/// The host element's id, which keys the chart's handler closures
fn dom_id(chart: &JsValue) -> String {
    method(chart, "getDom")
        .and_then(|f| f.call0(chart).ok())
        .and_then(|el| el.dyn_into::<web_sys::Element>().ok())
        .map(|el| el.id())
        .unwrap_or_default()
}

/// Replaces the chart's previous handler
pub fn register_x_click(element_id: &str, chart: &JsValue, f: impl FnMut(f64) + 'static) {
    use wasm_bindgen::closure::Closure;
    const INSTALL: &str = "var zr = chart.getZr();\
        if (chart.__xClick) zr.off('click', chart.__xClick);\
        chart.__xClick = function (e) {\
          var pt = [e.offsetX, e.offsetY];\
          if (chart.containPixel('grid', pt)) cb(chart.convertFromPixel({ xAxisIndex: 0 }, e.offsetX));\
        };\
        zr.on('click', chart.__xClick);";
    let closure = Closure::wrap(Box::new(f) as Box<dyn FnMut(f64)>);
    let install = js_sys::Function::new_with_args("chart, cb", INSTALL);
    let _ = install.call2(&JsValue::NULL, chart, closure.as_ref().unchecked_ref());
    // The old handler is off the chart now: dropping its closure is safe
    X_CLICKS.with_borrow_mut(|m| m.insert(element_id.to_string(), closure));
}

pub fn dispatch_action(chart: &JsValue, action: &serde_json::Value) {
    if let Some(action) = json_to_js(action)
        && let Some(func) = method(chart, "dispatchAction")
    {
        let _ = func.call1(chart, &action);
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Drag-to-select time range (brush)
// ─────────────────────────────────────────────────────────────────────────

/// Always active, no toolbox icon; reset via the phase timeline bar
pub fn apply_brush_config(obj: &js_sys::Object) {
    let brush = js_sys::Object::new();
    let x_axis_index = js_sys::Array::new();
    x_axis_index.push(&JsValue::from_f64(0.0));
    js_set(&brush, "xAxisIndex", &x_axis_index);
    js_set(&brush, "brushType", &JsValue::from_str("lineX"));
    js_set(&brush, "throttleType", &JsValue::from_str("debounce"));
    js_set(&brush, "throttleDelay", &JsValue::from_f64(300.0));
    let toolbox_arr = js_sys::Array::new();
    js_set(&brush, "toolbox", &toolbox_arr);
    let brush_style = js_sys::Object::new();
    js_set(&brush_style, "color", &JsValue::from_str("rgba(100, 200, 255, 0.15)"));
    js_set(
        &brush_style,
        "borderColor",
        &JsValue::from_str("rgba(100, 200, 255, 0.6)"),
    );
    js_set(&brush_style, "borderWidth", &JsValue::from_f64(1.0));
    js_set(&brush, "brushStyle", &brush_style);

    js_set(obj, "brush", &brush);

    // Explicitly hide the top-level toolbox — ECharts auto-creates one when
    // brush is configured, even if brush.toolbox is empty.
    let toolbox = js_sys::Object::new();
    js_set(&toolbox, "show", &JsValue::from_bool(false));
    js_set(obj, "toolbox", &toolbox);
}

/// Required without a toolbox: the brush won't auto-activate otherwise
pub fn activate_brush(chart: &JsValue) {
    dispatch_action(
        chart,
        &serde_json::json!({ "type": "takeGlobalCursor", "key": "brush", "brushOption": { "brushType": "lineX" } }),
    );
}

/// Clears the selection from the chart; replaces any earlier handler so re-applied options don't fire it once per registration
pub fn register_brush_handler(chart: &JsValue, mut sink: Signal<Option<(f64, f64)>>) {
    use wasm_bindgen::closure::Closure;

    let target = chart.clone();
    let closure = Closure::wrap(Box::new(move |params: JsValue| {
        // params.areas[0].coordRange = [start, end] in x-axis coordinates
        let Some(area) = js_sys::Reflect::get(&params, &JsValue::from_str("areas"))
            .ok()
            .and_then(|a| a.dyn_into::<js_sys::Array>().ok())
            .filter(|a| a.length() > 0)
            .map(|a| a.get(0))
        else {
            return;
        };
        if let Ok(range) = js_sys::Reflect::get(&area, &JsValue::from_str("coordRange"))
            && let Some(range) = range.dyn_ref::<js_sys::Array>()
            && let (Some(start), Some(end)) = (range.get(0).as_f64(), range.get(1).as_f64())
            && end > start
        {
            sink.set(Some((start, end)));
        }
        dispatch_action(&target, &serde_json::json!({ "type": "brush", "areas": [] }));
    }) as Box<dyn FnMut(JsValue)>);

    if let Some(off) = method(chart, "off") {
        let _ = off.call1(chart, &JsValue::from_str("brushEnd"));
    }
    if let Some(on) = method(chart, "on") {
        let _ = on.call2(chart, &JsValue::from_str("brushEnd"), closure.as_ref().unchecked_ref());
    }
    BRUSH_ENDS.with_borrow_mut(|m| m.insert(dom_id(chart), closure));
}
