use dioxus::prelude::*;

use crate::components::ability_icon::use_icon_url;
use crate::components::alert_sound_card::{self, AlertSound};
use crate::components::editor_common::FormCard;
use crate::components::effect_editor::slug_id;
use crate::components::form_fields::{
    CheckField, Deprecated, Field, NoteField, NumberField, PickField, TextField, TogglePill,
};
use crate::types::{BossTimerDefinition, FocusMode, TimerDisplayTarget};
use crate::utils::parse_hex_color;

const DISPLAY_TEXT_HELP: &str = "Text shown on the overlay timer bar. Defaults to timer name. Templates: {source}, {target}, {n}. Templating does not appear in previews.";
const ALERT_TEXT_HELP: &str = "Text shown in the alert notification. Defaults to timer name. Templates: {source}, {target}, {n}. Templating does not appear in previews.";

fn timer_targets() -> impl Iterator<Item = TimerDisplayTarget> {
    TimerDisplayTarget::all()
        .iter()
        .copied()
        .filter(|t| !matches!(t, TimerDisplayTarget::None))
}

const FOCUS_MODES: [(FocusMode, &str); 3] = [
    (FocusMode::Auto, "Last Seconds"),
    (FocusMode::Always, "From Start"),
    (FocusMode::Never, "Never"),
];

// ─────────────────────────────────────────────────────────────────────────────
// Basics: what it is and when it applies
// ─────────────────────────────────────────────────────────────────────────────

/// `timer_id` is the saved ID; a draft (None) types its own
#[component]
pub(super) fn BasicsCard(
    mut draft: Signal<BossTimerDefinition>,
    timer_id: Option<String>,
    boss_id: String,
    prefs: PrefFields,
) -> Element {
    let d = draft.read().clone();
    rsx! {
        FormCard { icon: "fa-tag", title: "Basics",
            Field { label: "Type", help: "Countdown shows a timer bar; Instant alert only shows a brief notification",
                for (label, alert) in [("Countdown", false), ("Instant Alert", true)] {
                    TogglePill {
                        label,
                        active: d.is_alert == alert,
                        on_click: move |_| draft.write().is_alert = alert,
                    }
                }
            }
            TextField { label: "Name", value: d.name.clone(), on_input: move |v| draft.write().name = v }
            if let Some(timer_id) = timer_id {
                Field { label: "Timer ID",
                    code { class: "id-display", "{timer_id}" }
                }
            } else {
                Field { label: "Timer ID", help: "Unique ID, lowercase snake_case. Leave blank to make one from the name.",
                    input {
                        r#type: "text",
                        placeholder: "{boss_id}_{slug_id(&d.name)}",
                        value: "{d.id}",
                        oninput: move |e| draft.write().id = e.value(),
                    }
                }
            }
            Field { label: "Difficulties",
                for diff in ["story", "veteran", "master"] {
                    TogglePill {
                        label: diff,
                        active: d.difficulties.iter().any(|x| x == diff),
                        on_click: move |_| {
                            let mut d = draft.write();
                            if d.difficulties.iter().any(|x| x == diff) {
                                d.difficulties.retain(|x| x != diff);
                            } else {
                                d.difficulties.push(diff.to_string());
                            }
                        },
                    }
                }
            }
            Field { label: "Group Size",
                for (label, size) in [("All", None), ("8", Some(8u8)), ("16", Some(16u8))] {
                    TogglePill {
                        label,
                        active: d.group_size == size,
                        on_click: move |_| draft.write().group_size = size,
                    }
                }
            }
            CheckField { label: "Enabled", checked: d.enabled, on_change: move |v| draft.write().enabled = v }
            if !d.enabled {
                div { class: "text-xs text-warning mt-xs",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    " Disabling a timer may break phases, counters, or other timers that depend on it."
                }
            }
            NoteField { value: d.note.clone(), mark: prefs.mark(&["note"]), on_input: move |v| draft.write().note = v }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Preferences: cosmetic fields of a built-in timer are the player's own
// ─────────────────────────────────────────────────────────────────────────────

/// `active`: the timer ships with the app (a player's own timer has no preferences: every field is theirs)
#[derive(Clone, PartialEq)]
pub(super) struct PrefFields {
    pub active: bool,
    pub fields: Vec<String>,
    pub on_reset: EventHandler<&'static [&'static str]>,
}

impl PrefFields {
    /// Gold with a reset once the player set one of `fields`
    pub(super) fn mark(&self, fields: &'static [&'static str]) -> Option<Element> {
        if !self.active {
            return None;
        }
        let set = fields.iter().any(|f| self.fields.iter().any(|g| g == f));
        let on_reset = self.on_reset;
        Some(rsx! {
            span {
                class: if set { "timer-pref-mark is-set" } else { "timer-pref-mark" },
                title: if set {
                    "Your preference. This timer still gets every fix to the built-in version."
                } else {
                    "A preference: change it and this timer still gets every fix to the built-in version."
                },
                i { class: "fa-solid fa-user" }
                if set {
                    button {
                        class: "btn btn-ghost btn-xs",
                        title: "Use the built-in value",
                        onclick: move |_| on_reset.call(fields),
                        i { class: "fa-solid fa-rotate-left" }
                    }
                }
            }
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Display: where and how it shows
// ─────────────────────────────────────────────────────────────────────────────

/// An instant alert shows on no overlay: only its color and icon apply
#[component]
pub(super) fn DisplayCard(mut draft: Signal<BossTimerDefinition>, prefs: PrefFields) -> Element {
    let d = draft.read().clone();
    let (icon_preview_url, icon_loaded) = use_icon_url(d.icon_ability_id);
    let color_hex = format!("#{:02x}{:02x}{:02x}", d.color[0], d.color[1], d.color[2]);

    rsx! {
        FormCard { icon: "fa-display", title: "Display",
            if !d.is_alert {
                PickField {
                    label: "Overlays",
                    help: "Overlays this timer will appear on. Pick several to show the same timer on more than one overlay.",
                    none_label: "No Overlay",
                    mark: prefs.mark(&["display_targets"]),
                    noun: "overlays",
                    options: timer_targets().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                    picked: d.display_targets.iter().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                    on_change: move |picked: Vec<String>| {
                        let mut d = draft.write();
                        d.display_targets = timer_targets().filter(|t| picked.iter().any(|p| p == t.label())).collect();
                    },
                }
                TextField {
                    label: "Display Text",
                    help: DISPLAY_TEXT_HELP,
                    value: d.display_text.clone().unwrap_or_default(),
                    placeholder: "(defaults to name)",
                    mark: prefs.mark(&["display_text"]),
                    on_input: move |v: String| draft.write().display_text = (!v.is_empty()).then_some(v),
                }
                NumberField {
                    label: "Show at",
                    mark: prefs.mark(&["show_at_secs"]),
                    help: "Only show the timer when this many seconds remain. 0 = always visible",
                    value: d.show_at_secs.to_string(),
                    unit: "sec remaining",
                    min: "0",
                    max: d.duration_secs.to_string(),
                    on_input: move |v: String| if let Ok(v) = v.parse::<f32>() {
                        let mut d = draft.write();
                        d.show_at_secs = v.min(d.duration_secs).max(0.0);
                    },
                }
                Field { label: "Focus Timers", help: "When a large copy of this timer shows on the Focus Timers overlay", mark: prefs.mark(&["focus"]),
                    select {
                        onchange: move |e| {
                            if let Some(&(mode, _)) = FOCUS_MODES.iter().find(|(_, label)| *label == e.value()) {
                                draft.write().focus = mode;
                            }
                        },
                        for (mode, label) in FOCUS_MODES {
                            option { value: label, selected: mode == d.focus, "{label}" }
                        }
                    }
                }
            }
            Field { label: "Color", mark: prefs.mark(&["color"]),
                input {
                    class: "color-picker",
                    r#type: "color",
                    value: "{color_hex}",
                    oninput: move |e| {
                        if let Some(color) = parse_hex_color(&e.value()) {
                            draft.write().color = color;
                        }
                    }
                }
            }
            Field { label: "Icon ID", help: "Ability ID to use for the icon on the timer bar or alert. Leave blank for no icon.", mark: prefs.mark(&["icon_ability_id"]),
                if let Some(ref url) = icon_preview_url() {
                    img { src: "{url}", class: "icon-preview", width: "24", height: "24", alt: "Icon preview" }
                } else if !icon_loaded() {
                    span { class: "icon-preview pending" }
                }
                input {
                    r#type: "text",
                    placeholder: "(none)",
                    value: "{d.icon_ability_id.map(|id| id.to_string()).unwrap_or_default()}",
                    oninput: move |e| draft.write().icon_ability_id = e.value().parse::<u64>().ok(),
                }
                if icon_loaded() && icon_preview_url().is_none() && d.icon_ability_id.is_some() {
                    span { class: "field-unit", "(not found)" }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Alert & sound: how it announces itself
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub(super) fn AlertSoundCard(mut draft: Signal<BossTimerDefinition>, prefs: PrefFields) -> Element {
    let value = {
        let d = draft.read();
        AlertSound {
            is_alert: d.is_alert,
            alert_text: d.alert_text.clone(),
            alert_on: d.alert_on,
            alert_countdown_secs: d.alert_countdown_secs,
            audio: d.audio.clone(),
        }
    };
    rsx! {
        alert_sound_card::AlertSoundCard {
            value,
            noun: "Timer",
            text_help: ALERT_TEXT_HELP,
            text_placeholder: "(timer name)",
            marks: Callback::new(move |fields| prefs.mark(fields)),
            on_change: move |a: AlertSound| {
        let mut d = draft.write();
        d.alert_text = a.alert_text;
        d.alert_on = a.alert_on;
        d.alert_countdown_secs = a.alert_countdown_secs;
        d.audio = a.audio;
            },
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Timing (countdowns only)
// ─────────────────────────────────────────────────────────────────────────────

/// `had_chain`: the stored timer chains, so the deprecated option stays visible
#[component]
pub(super) fn TimingCard(
    mut draft: Signal<BossTimerDefinition>,
    all_timers: Vec<BossTimerDefinition>,
    had_chain: bool,
) -> Element {
    let d = draft.read().clone();
    let chains_to = d.chains_to.clone().unwrap_or_default();
    rsx! {
        FormCard { icon: "fa-clock", title: "Timing",
            NumberField {
                label: "Duration",
                help: "How long the countdown timer runs in seconds",
                value: d.duration_secs.to_string(),
                unit: "sec",
                min: "0",
                on_input: move |v: String| if let Ok(v) = v.parse::<f32>() { draft.write().duration_secs = v },
            }
            CheckField {
                label: "Can Refresh",
                help: "Resets the timer duration if triggered again while already running",
                checked: d.can_be_refreshed,
                on_change: move |v| draft.write().can_be_refreshed = v,
            }
            CheckField {
                label: "Per Caster",
                help: "Runs a separate timer for each caster, removed when that caster dies. Use {{n}} in the display text to number them",
                checked: d.per_source,
                on_change: move |v| draft.write().per_source = v,
            }
            CheckField {
                label: "Per Target",
                help: "Runs a separate timer for each target instead of one shared timer. Casters sharing a target share its timer",
                checked: d.per_target,
                on_change: move |v| draft.write().per_target = v,
            }
            NumberField {
                label: "Retrigger Lockout",
                help: "Ignores this timer's own trigger for this many seconds after it fires. 0 = off",
                value: d.retrigger_lockout_secs.unwrap_or(0.0).to_string(),
                unit: "sec",
                min: "0",
                on_input: move |v: String| draft.write().retrigger_lockout_secs = v.parse::<f32>().ok().filter(|&v| v > 0.0),
            }
            NumberField {
                label: "Repeats",
                help: "Number of times this timer auto-restarts after expiring. 0 = no repeat",
                value: d.repeats.to_string(),
                min: "0",
                max: "255",
                step: "1",
                on_input: move |v: String| if let Ok(v) = v.parse::<u8>() { draft.write().repeats = v },
            }
            // Deprecated: kept visible only for timers that already chain
            if had_chain || d.chains_to.is_some() {
                Field { label: "Chains To", help: "Starts another timer when this one expires",
                    select {
                        onchange: move |e| {
                            let v = e.value();
                            draft.write().chains_to = (!v.is_empty()).then_some(v);
                        },
                        option { value: "", selected: chains_to.is_empty(), "(none)" }
                        for t in all_timers.iter().filter(|t| t.id != d.id) {
                            option { value: "{t.id}", selected: t.id == chains_to, "{t.id}" }
                        }
                    }
                    Deprecated { note: "Deprecated: start the other timer with a Timer Expires trigger instead" }
                }
            }
        }
    }
}
