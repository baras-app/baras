//! One PvP trend chart, enlarged in a dialog: the same option as its grid
//! tile, with larger text and mouse-wheel zoom along the match axis.
//! Clicking a match still opens it; Escape, the backdrop or Close dismiss.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use baras_types::history::PvpMatchRow;

use super::pvp_trends::{
    AXIS_COMPACT, METRICS, TOOLTIP, chronological, match_click, option, set_match_labels, use_match_opener,
};
use crate::components::echarts::{
    dispose_chart, init_chart, json_to_js, next_animation_frame, set_js_fn, set_option_replace,
};

const ZOOM_ID: &str = "hist-pvp-zoom";

#[component]
pub(super) fn PvpChartZoom(
    rows: ReadSignal<Vec<PvpMatchRow>>,
    european: bool,
    metric: usize,
    on_close: EventHandler<()>,
) -> Element {
    let clicked = use_match_opener();
    // The effect keeps its first closure: read the plain props through a memo
    let props = use_memo(use_reactive!(|(european, metric)| (european, metric)));
    let handler: Rc<RefCell<Option<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(None)));
    use_effect(move || {
        let (european, metric) = props();
        let rows = rows.read();
        let matches = chronological(&rows);
        let mut opt = option(&METRICS[metric], &matches, european);
        // Room for larger text, and wheel/drag zoom along the matches
        opt["title"]["textStyle"]["fontSize"] = json!(14);
        opt["grid"] = json!({ "left": 56, "right": 20, "top": 40, "bottom": 32 });
        opt["xAxis"]["axisLabel"]["fontSize"] = json!(11);
        opt["yAxis"]["axisLabel"]["fontSize"] = json!(11);
        opt["yAxis"]["splitNumber"] = json!(5);
        opt["dataZoom"] = json!([{ "type": "inside", "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
        let handler = handler.clone();
        spawn(async move {
            // The dialog exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            if let (Some(chart), Some(js)) = (init_chart(ZOOM_ID), json_to_js(&opt)) {
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_js_fn(&js, &["yAxis", "axisLabel", "formatter"], "v", AXIS_COMPACT);
                set_match_labels(&js, &opt, 12);
                set_option_replace(&chart, &js);
                *handler.borrow_mut() = Some(match_click(&chart, clicked));
            }
        });
    });
    use_drop(|| dispose_chart(ZOOM_ID));

    rsx! {
        div { class: "modal-overlay", tabindex: "-1",
            onclick: move |_| on_close.call(()),
            onkeydown: move |e: KeyboardEvent| if e.key() == Key::Escape { on_close.call(()) },
            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            div { class: "modal-content pvp-zoom", onclick: move |e| e.stop_propagation(),
                div { class: "modal-header", h3 { "{METRICS[metric].title}" } }
                div { id: ZOOM_ID, class: "pvp-zoom-chart" }
                div { class: "modal-footer",
                    span { class: "hint", "Scroll to zoom, drag to pan, click a match to open it" }
                    button { class: "btn btn-sm", onclick: move |_| on_close.call(()), "Close" }
                }
            }
        }
    }
}
