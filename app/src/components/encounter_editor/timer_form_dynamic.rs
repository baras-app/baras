//! Timer form card for model-driven (dynamic) timers. Advanced: folded unless the timer uses it

use dioxus::prelude::*;

use crate::components::editor_common::FormCard;
use crate::components::form_fields::{CheckField, Field, NumberField};
use crate::types::BossTimerDefinition;

use super::challenges::IdChipEditor;

#[component]
pub(super) fn DynamicTimerCard(mut draft: Signal<BossTimerDefinition>) -> Element {
    let d = draft();
    let mut open = use_signal(|| !d.wait_for_ability.is_empty());
    let dynamic = !d.wait_for_ability.is_empty();

    rsx! {
        FormCard {
            icon: "fa-wave-square",
            title: "Dynamic Timers Beta",
            action: rsx! {
                button {
                    class: "btn btn-sm",
                    onclick: move |_| open.toggle(),
                    if open() { "Hide" } else { "Advanced" }
                }
            },
            if open() {
                Field {
                    label: "Follow Ability",
                    help: "The bar ends when the boss model predicts this ability's next cast, and moves when the boss does something that changes it. Needs a boss model for this fight; without one the bar runs its fixed duration.",
                    top: true,
                    IdChipEditor {
                        ids: d.wait_for_ability.clone(),
                        placeholder: "Ability ID",
                        on_change: move |ids| draft.write().wait_for_ability = ids,
                    }
                }
                if dynamic {
                    NumberField {
                        label: "Early Window",
                        help: "Boxes drawn before the bar's zero where the cast may land early, in boss GCDs. Leave empty for the default.",
                        value: d.window_gcds.map(|v| v.to_string()).unwrap_or_default(),
                        unit: "GCD",
                        min: "0",
                        max: "4",
                        step: "1",
                        placeholder: "default",
                        on_input: move |v: String| draft.write().window_gcds = v.parse::<f32>().ok().filter(|&v| v >= 0.0),
                    }
                    CheckField {
                        label: "Hold on Near Tie",
                        help: "When another ability is almost tied with this one, the bar never moves earlier.",
                        checked: d.hold_on_near_tie,
                        on_change: move |v| draft.write().hold_on_near_tie = v,
                    }
                }
            }
        }
    }
}
