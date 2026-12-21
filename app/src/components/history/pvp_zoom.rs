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
use super::pvp_winrate;
use crate::components::echarts::{set_js_fn, use_echart};
use crate::components::modal::Modal;

const ZOOM_ID: &str = "hist-pvp-zoom";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Zoomed {
    /// Index into `METRICS`
    Metric(usize),
    WinRate,
}

impl Zoomed {
    fn title(self) -> &'static str {
        match self {
            Zoomed::Metric(i) => METRICS[i].title,
            Zoomed::WinRate => "Win Rate Over Time",
        }
    }
}

#[component]
pub(super) fn PvpChartZoom(rows: ReadSignal<Vec<PvpMatchRow>>, chart: Zoomed, on_close: EventHandler<()>) -> Element {
    let european = crate::state::use_european();
    let clicked = use_match_opener();
    // The chart keeps its first build closure: read the plain props through a memo
    let props = use_memo(use_reactive!(|(european, chart)| (european, chart)));
    let handler: Rc<RefCell<Option<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(None)));
    use_echart(
        ZOOM_ID,
        move || {
            let (european, chart) = props();
            let rows = rows.read();
            let mut opt = match chart {
                Zoomed::Metric(i) => {
                    let mut opt = option(&METRICS[i], &chronological(&rows), european);
                    opt["grid"] = json!({ "left": 56, "right": 20, "top": 40, "bottom": 32 });
                    opt["xAxis"]["axisLabel"]["fontSize"] = json!(11);
                    opt["yAxis"]["axisLabel"]["fontSize"] = json!(11);
                    opt["yAxis"]["splitNumber"] = json!(5);
                    opt["dataZoom"] = json!([{ "type": "inside", "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
                    opt
                }
                Zoomed::WinRate => {
                    let mut opt = pvp_winrate::option(&rows)?;
                    pvp_winrate::enlarge(&mut opt);
                    opt
                }
            };
            opt["title"]["textStyle"]["fontSize"] = json!(14);
            Some(opt)
        },
        move |chart, js, opt| {
            if matches!(props.peek().1, Zoomed::Metric(_)) {
                set_js_fn(js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_js_fn(js, &["yAxis", "axisLabel", "formatter"], "v", AXIS_COMPACT);
            } else {
                set_js_fn(js, &["tooltip", "formatter"], "params", pvp_winrate::TOOLTIP);
            }
            set_match_labels(js, opt, 12);
            *handler.borrow_mut() = Some(match_click(chart, clicked));
        },
    );

    rsx! {
        Modal {
            title: chart.title(),
            class: "pvp-zoom",
            on_close: move |_| on_close.call(()),
            div { id: ZOOM_ID, class: "hist-chart-surface pvp-zoom-chart" }
            div { class: "modal-footer",
                span { class: "hint", "Scroll to zoom, drag to pan, click a match to open it" }
                button { class: "btn btn-sm", onclick: move |_| on_close.call(()), "Close" }
            }
        }
    }
}
