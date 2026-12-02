//! Arena win rate over time: the running win percentage after each decided
//! match (undecided ones count for neither side, as in the Record card),
//! numbered 1…n like the trend charts, against a 50 % line. Clicking a
//! match opens it.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use baras_types::history::PvpMatchRow;

use super::overview::short_ts;
use super::pvp_trends::{match_click, set_match_labels, use_match_opener};
use crate::components::echarts::{
    dispose_chart, escape, init_chart, json_to_js, next_animation_frame, set_js_fn, set_option_replace,
};
use crate::theme::ActiveTheme;
use crate::utils::css_var;

const CHART_ID: &str = "hist-pvp-winrate";
const LINE_COLOR: &str = "--text-blue";

/// Reads the fields `option` puts on each point
const TOOLTIP: &str = "var d = params.data; if (!d || !d.when) return '';\
    return '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">#' + d.n + ' · ' + d.when + '</div>'\
      + '<div>' + d.map + ' · ' + d.result + '</div>'\
      + '<div><b>' + d.value + ' %</b> after ' + d.record + '</div>';";

fn option(rows: &[PvpMatchRow]) -> Option<Value> {
    let mut decided: Vec<&PvpMatchRow> = rows.iter().filter(|r| r.won.is_some()).collect();
    if decided.len() < 2 {
        return None;
    }
    decided.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    let (mut wins, mut losses) = (0u32, 0u32);
    let points: Vec<Value> = decided
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let won = r.won == Some(true);
            wins += u32::from(won);
            losses += u32::from(!won);
            json!({
                "value": wins * 100 / (wins + losses),
                "n": i + 1,
                "when": short_ts(&r.timestamp),
                "map": escape(&r.map),
                "result": if won { "Win" } else { "Loss" },
                "record": format!("{wins}–{losses}"),
                "path": r.path,
                "eid": r.encounter_id,
            })
        })
        .collect();
    let muted = css_var("--text-muted");
    Some(json!({
        "animation": false,
        "title": { "text": "Win rate over time", "left": 8, "top": 4, "textStyle": { "color": css_var("--text-primary"), "fontSize": 11, "fontWeight": 600 } },
        "grid": { "left": 40, "right": 12, "top": 28, "bottom": 20 },
        "tooltip": { "trigger": "item", "backgroundColor": css_var("--bg-elevated"), "borderColor": css_var("--border-strong"), "textStyle": { "color": css_var("--text-primary") } },
        "xAxis": {
            "type": "category",
            "data": (1..=points.len()).collect::<Vec<_>>(),
            "boundaryGap": false,
            "axisLabel": { "color": muted, "fontSize": 9, "hideOverlap": true },
            "axisTick": { "show": false },
        },
        "yAxis": { "type": "value", "min": 0, "max": 100, "interval": 25, "axisLabel": { "color": muted, "fontSize": 9, "formatter": "{value} %" }, "splitLine": { "lineStyle": { "color": css_var("--border-subtle") } } },
        "series": [{
            "type": "line", "name": "Win rate", "data": points, "symbol": "circle", "symbolSize": 4, "showAllSymbol": true,
            "itemStyle": { "color": css_var(LINE_COLOR) }, "lineStyle": { "color": css_var(LINE_COLOR), "width": 1.5 },
            "markLine": {
                "silent": true, "symbol": "none", "label": { "show": false },
                "lineStyle": { "color": muted, "type": "dashed", "width": 1 },
                "data": [{ "yAxis": 50 }],
            },
        }],
    }))
}

#[component]
pub(super) fn WinRateChart(rows: ReadSignal<Vec<PvpMatchRow>>) -> Element {
    let clicked = use_match_opener();
    let has_data = rows.read().iter().filter(|r| r.won.is_some()).count() >= 2;
    let handler: Rc<RefCell<Option<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(None)));
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colours resolve from CSS when the option is built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let option = option(&rows.read());
        let handler = handler.clone();
        spawn(async move {
            // The host exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            let Some(option) = option else {
                return dispose_chart(CHART_ID);
            };
            if let (Some(chart), Some(js)) = (init_chart(CHART_ID), json_to_js(&option)) {
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_match_labels(&js, &option, 8);
                set_option_replace(&chart, &js);
                *handler.borrow_mut() = Some(match_click(&chart, clicked));
            }
        });
    });
    use_drop(|| dispose_chart(CHART_ID));

    rsx! {
        if has_data {
            div { id: CHART_ID, class: "pvp-winrate" }
        } else {
            div { class: "pvp-winrate chart-empty", "Win rate needs two decided matches" }
        }
    }
}
