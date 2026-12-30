use baras_types::EffectBulkEdit;
use dioxus::prelude::*;

use super::effect_form_sections::effect_targets;
use super::form_fields::TogglePill;
use super::modal::ConfirmDialog;
use crate::types::DisplayTarget;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BulkAction {
    Enabled(bool),
    Audio(bool),
    Overlays,
    Export,
    /// From every tab
    ExportOwn,
}

const ACTIONS: [(BulkAction, &str, &str); 6] = [
    (BulkAction::Enabled(true), "fa-power-off", "Enable..."),
    (BulkAction::Enabled(false), "fa-ban", "Disable..."),
    (BulkAction::Audio(true), "fa-volume-high", "Audio On"),
    (BulkAction::Audio(false), "fa-volume-xmark", "Audio Off"),
    (BulkAction::Overlays, "fa-layer-group", "Set Overlay..."),
    (BulkAction::Export, "fa-file-export", "Export"),
];

#[component]
pub(crate) fn BulkMenu(count: usize, total: usize, on_pick: EventHandler<BulkAction>) -> Element {
    let mut open = use_signal(|| false);
    let filtered = count < total;
    let scope = if filtered {
        format!("the {count} effects shown")
    } else {
        format!("all {count} effects in this list")
    };
    rsx! {
        div { class: "nav-menu",
            button {
                class: if filtered { "btn btn-sm bulk-trigger filtered" } else { "btn btn-sm bulk-trigger" },
                title: "Bulk actions on {scope}",
                onclick: move |_| open.toggle(),
                if filtered { "{count} of {total} shown " } else { "All {total} shown " }
                i { class: "fa-solid fa-caret-down" }
            }
            if open() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                div { class: "nav-menu-list align-right", onclick: move |_| open.set(false),
                    div { class: "multi-select-group", "For {scope}" }
                    for (action, icon, label) in ACTIONS {
                        button { class: "nav-menu-item", disabled: count == 0, onclick: move |_| on_pick.call(action),
                            i { class: "fa-solid {icon}" }
                            "{label}"
                        }
                    }
                    div { class: "nav-menu-divider" }
                    button {
                        class: "nav-menu-item",
                        title: "Your custom and modified effects from every list",
                        onclick: move |_| on_pick.call(BulkAction::ExportOwn),
                        i { class: "fa-solid fa-file-export" }
                        "Export All Custom and Modified"
                    }
                }
            }
        }
    }
}

/// A bulk action waiting for its answer
#[derive(Clone, PartialEq)]
pub(crate) struct PendingBulk {
    pub action: BulkAction,
    pub ids: Vec<String>,
    /// How many the list shows; more than `ids` when some cannot be changed
    pub shown: usize,
    pub total: usize,
    pub list: &'static str,
}

impl PendingBulk {
    fn question(&self, verb: &str) -> String {
        let n = self.ids.len();
        format!("{verb} {n} Effect{}?", if n == 1 { "" } else { "s" })
    }

    fn scope(&self) -> String {
        let (n, shown, list) = (self.ids.len(), self.shown, self.list);
        if n < shown {
            format!("{n} of the {} shown in {list}", effects_text(shown))
        } else if n == self.total {
            format!("all {} in {list}", effects_text(n))
        } else {
            format!("the {} shown in {list}", effects_text(n))
        }
    }
}

pub(crate) fn effects_text(n: usize) -> String {
    format!("{n} effect{}", if n == 1 { "" } else { "s" })
}

#[component]
pub(crate) fn BulkDialog(
    pending: PendingBulk,
    on_confirm: EventHandler<EffectBulkEdit>,
    on_cancel: EventHandler<()>,
) -> Element {
    let BulkAction::Enabled(on) = pending.action else {
        return rsx! {
            BulkOverlayDialog { pending, on_confirm, on_cancel }
        };
    };
    let (verb, state, tone) = if on {
        ("Enable", "on", "btn-primary")
    } else {
        ("Disable", "off", "btn-danger")
    };
    rsx! {
        ConfirmDialog {
            question: pending.question(verb),
            consequence: "Turns {state} {pending.scope()}. This cannot be undone.",
            confirm_label: verb,
            tone,
            on_confirm: move |_| on_confirm.call(EffectBulkEdit { enabled: Some(on), ..Default::default() }),
            on_cancel,
            if pending.ids.len() < pending.shown {
                p { class: "hint", "Effects your talents or gear rule out are left out." }
            }
        }
    }
}

#[component]
fn BulkOverlayDialog(
    pending: PendingBulk,
    on_confirm: EventHandler<EffectBulkEdit>,
    on_cancel: EventHandler<()>,
) -> Element {
    // None until the first pick: nothing is preselected, "No Overlay" included
    let mut picked = use_signal(|| None::<Vec<DisplayTarget>>);
    let is_on = |t: DisplayTarget| picked.read().as_ref().is_some_and(|p| p.contains(&t));
    let skipped = pending.shown - pending.ids.len();
    rsx! {
        ConfirmDialog {
            question: pending.question("Set Overlay for"),
            consequence: "Replaces the overlays of {pending.scope()}.",
            confirm_label: "Set Overlay",
            tone: "btn-primary",
            confirm_disabled: picked.read().is_none(),
            on_confirm: move |_| {
                let targets = effect_targets().filter(|t| picked.peek().iter().flatten().any(|p| p == t));
                on_confirm.call(EffectBulkEdit { display_targets: Some(targets.collect()), ..Default::default() });
            },
            on_cancel,
            if skipped > 0 {
                p { class: "hint", "Instant alerts are left out: they have no overlay." }
            }
            div { class: "flex flex-wrap gap-xs mt-sm",
                TogglePill {
                    label: "No Overlay",
                    active: picked.read().as_ref().is_some_and(Vec::is_empty),
                    on_click: move |_| picked.set(Some(Vec::new())),
                }
                for target in effect_targets() {
                    TogglePill {
                        label: target.label(),
                        active: is_on(target),
                        on_click: move |_| {
                            let mut next = picked.peek().clone().unwrap_or_default();
                            match next.iter().position(|t| *t == target) {
                                Some(i) => { next.remove(i); }
                                None => next.push(target),
                            }
                            picked.set(Some(next));
                        },
                    }
                }
            }
        }
    }
}
