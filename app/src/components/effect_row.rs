use baras_types::{EffectAlert, EffectList};
use dioxus::html::geometry::ClientPoint;
use dioxus::prelude::*;

use super::effect_editor::effect_origin;
use super::effect_form_sections::effect_targets;
use super::effect_kit::{KitBuild, secs_text};
use super::effect_trigger::{effect_icon_id, trigger_filters};
use super::toggle_switch::ToggleSwitch;
use crate::components::ability_icon::ColorIcon;
use crate::components::def_list::{Column, NoteMark};
use crate::components::editor_common::{Origin, OriginBadge};
use crate::components::mirror_names::on_side;
use crate::components::multi_select::Entry;
use crate::types::{DisplayTarget, EffectListItem, EntityFilter};
use crate::utils::color_to_hex;

fn party(filter: &EntityFilter) -> &'static str {
    match filter {
        EntityFilter::LocalPlayer => "You",
        EntityFilter::OtherPlayers => "Others",
        EntityFilter::AnyPlayer | EntityFilter::AnyPlayerOrCompanion => "Players",
        EntityFilter::AnyFriendlyPlayer => "Allies",
        EntityFilter::AnyEnemyPlayer => "Enemy Players",
        EntityFilter::AnyCompanion => "Companions",
        EntityFilter::AnyExceptLocal => "Not You",
        EntityFilter::CurrentTarget => "Target",
        EntityFilter::Boss => "Boss",
        EntityFilter::NpcExceptBoss => "Adds",
        EntityFilter::AnyNpc => "NPCs",
        EntityFilter::Selector(_) => "Specific",
        EntityFilter::Any => "Anyone",
    }
}

const NAME: Column = Column::new("Effect", "", "Sort by name");
const TYPE: Column = Column::new("Type", "col-drop-2", "What kind of effect it is");
const LENGTH: Column = Column::new("Length", "", "How long the bar runs, before alacrity");
const BUILD: Column = Column::new("Build Choices", "", "Picked talents and gear that change the effect");
const ON: Column = Column::new("On", "col-drop-1", "Who the effect lands on");
const CAST_BY: Column = Column::new("Cast By", "col-drop-1", "Who casts or applies it");
const SHOWN_ON: Column = Column::new("Shown On", "", "Overlays the effect is shown on");

/// Grid class and columns
pub(crate) fn columns(tab: EffectList) -> (&'static str, &'static [Column]) {
    match tab {
        EffectList::Kit => (
            "kit-cols",
            &[
                Column::BLANK,
                NAME,
                TYPE,
                LENGTH,
                BUILD,
                SHOWN_ON,
                Column::BLANK,
                Column::BLANK,
            ],
        ),
        EffectList::Group => (
            "kit-group-cols",
            &[
                Column::BLANK,
                NAME,
                TYPE,
                LENGTH,
                ON,
                CAST_BY,
                SHOWN_ON,
                Column::BLANK,
                Column::BLANK,
            ],
        ),
        EffectList::General | EffectList::Custom => (
            "kit-custom-cols",
            &[
                Column::BLANK,
                NAME,
                TYPE,
                LENGTH,
                SHOWN_ON,
                Column::BLANK,
                Column::BLANK,
            ],
        ),
    }
}

pub(crate) fn sort_text(column: Column, e: &EffectListItem, kit: &KitBuild) -> String {
    let (source, target) = trigger_filters(&e.trigger);
    match column {
        TYPE => (e.kind as u8).to_string(),
        LENGTH => format!("{:09.1}", kit.length_secs(e).unwrap_or(0.0)),
        BUILD => kit.because(e),
        ON => party(&target).to_string(),
        CAST_BY => party(&source).to_string(),
        SHOWN_ON => shown_on(e),
        _ => e.name_for(kit.is_republic).to_string(),
    }
}

fn overlays_of(e: &EffectListItem) -> impl Iterator<Item = &DisplayTarget> {
    e.display_targets.iter().filter(|t| **t != DisplayTarget::None)
}

const NO_OVERLAY: &str = "No Overlay";

/// What the overlay filter offers
pub(crate) fn overlay_entries() -> Vec<Entry> {
    let labels = std::iter::once(NO_OVERLAY).chain(effect_targets().map(|t| t.label()));
    labels.map(|l| (l.to_string(), vec![l.to_string()])).collect()
}

/// An instant alert is on none, "No Overlay" included
pub(crate) fn is_on_one_of(e: &EffectListItem, labels: &[String]) -> bool {
    let has = |label: &str| labels.iter().any(|l| l == label);
    !e.is_alert && (overlays_of(e).any(|t| has(t.label())) || (overlays_of(e).next().is_none() && has(NO_OVERLAY)))
}

fn shown_on(e: &EffectListItem) -> String {
    if e.is_alert {
        return "Alert".to_string();
    }
    let overlays: Vec<&str> = overlays_of(e).map(|t| t.label()).collect();
    if overlays.is_empty() {
        "None".to_string()
    } else {
        overlays.join(", ")
    }
}

pub(crate) fn row_icon(effect: &EffectListItem, is_republic: bool) -> Option<u64> {
    let icon = effect_icon_id(effect.icon_ability_id, &effect.trigger).filter(|_| effect.show_icon);
    icon.map(|id| on_side(id, is_republic))
}

/// A draft has nothing saved to switch on
#[component]
pub(crate) fn EffectRow(
    effect: EffectListItem,
    tab: EffectList,
    kit: KitBuild,
    is_open: bool,
    /// Overlays that are turned off
    off: Vec<DisplayTarget>,
    #[props(default = false)] is_draft: bool,
    on_open: EventHandler<()>,
    #[props(default)] on_switch: EventHandler<bool>,
    #[props(default)] on_audio: EventHandler<bool>,
    /// Where the overlays were clicked
    #[props(default)]
    on_overlays: EventHandler<ClientPoint>,
) -> Element {
    let color = effect.color.unwrap_or([128, 128, 128, 255]);
    let (source, target) = trigger_filters(&effect.trigger);
    let is_locked = tab == EffectList::Kit && kit.is_locked(&effect);
    let is_blocked = is_locked && kit.is_blocked(&effect);
    let because = kit.because(&effect);
    let length = kit.length_secs(&effect).filter(|s| *s > 0.0).map(secs_text);
    let overlays = shown_on(&effect);
    let origin = effect_origin(is_draft, effect.is_bundled, effect.is_user_override);
    let (cols, _) = columns(tab);
    // On without a sound of its own, it speaks its text
    let has_audio = effect.audio.enabled;
    let has_sound = has_audio || effect.alerts.iter().any(EffectAlert::is_audible);
    let name = effect.name_for(kit.is_republic);

    rsx! {
        div {
            id: "effect-{effect.id}",
            class: "list-item",
            class: if is_open { "expanded" },
            class: if is_locked { "kit-locked" },
            div {
                class: "list-item-header def-row {cols}",
                onclick: move |_| on_open.call(()),

                if is_draft {
                    span {}
                } else {
                    ToggleSwitch {
                        label: String::new(),
                        class: "kit-switch",
                        title: if is_blocked { because.clone() } else if effect.enabled { "Turn off".to_string() } else { "Turn on".to_string() },
                        checked: effect.enabled,
                        disabled: is_blocked,
                        stop_propagation: true,
                        on_change: move |on| on_switch.call(on),
                    }
                }
                span { class: "col-name", title: if is_draft { "" } else { "{effect.id}" },
                    ColorIcon {
                        icon_id: row_icon(&effect, kit.is_republic),
                        color: color_to_hex(&color),
                    }
                    span { class: "effect-name def-name truncate", "{name}" }
                    if !effect.content.is_all() {
                        span { class: "tag effect-content", title: "Only works in {effect.content.label()}", "{effect.content.label()}" }
                    }
                    NoteMark { note: effect.note.clone() }
                }
                span { class: "col-dim col-drop-2", "{effect.kind.label()}" }
                span { class: "kit-length",
                    if let Some(length) = length {
                        "{length}"
                    } else {
                        span { class: "text-muted", title: "Until the game removes it", "—" }
                    }
                }
                if tab == EffectList::Kit {
                    span { class: "kit-because truncate", title: "{because}", "{because}" }
                }
                if tab == EffectList::Group {
                    span { class: "col-dim col-drop-1 truncate", title: "{target.label()}", "{party(&target)}" }
                    span { class: "col-dim col-drop-1 truncate", title: "{source.label()}", "{party(&source)}" }
                }
                if is_draft || effect.is_alert {
                    span { class: "col-dim truncate", title: "{overlays}", "{overlays}" }
                } else {
                    button {
                        class: "col-dim kit-overlays",
                        title: "{overlays}\nClick to change",
                        onclick: move |e| {
                            e.stop_propagation();
                            on_overlays.call(e.client_coordinates());
                        },
                        span { class: "truncate",
                            if !effect.enabled {
                                "{overlays}"
                            } else if overlays_of(&effect).next().is_none() {
                                span { class: "text-warning", title: "Not shown on any overlay\nClick to change", "{overlays}" }
                            } else {
                                for (i, target) in overlays_of(&effect).enumerate() {
                                    if i > 0 { ", " }
                                    if off.contains(target) {
                                        span { class: "text-warning", title: "This overlay is turned off\nClick to change", "{target.label()}" }
                                    } else {
                                        "{target.label()}"
                                    }
                                }
                            }
                        }
                        i { class: "fa-solid fa-caret-down" }
                    }
                }
                if has_sound && !is_draft {
                    span {
                        class: "row-toggle",
                        class: if !has_audio { "row-toggle-quiet" },
                        title: if has_audio { "Disable audio" } else { "Enable audio" },
                        onclick: move |e| {
                            e.stop_propagation();
                            on_audio.call(!has_audio);
                        },
                        i { class: if has_audio { "fa-solid fa-volume-high text-primary" } else { "fa-solid fa-volume-xmark text-muted" } }
                    }
                } else {
                    span {}
                }
                if matches!(origin, Origin::Modified | Origin::New) {
                    OriginBadge { origin, kind: "effect" }
                } else {
                    span {}
                }
            }
        }
    }
}
