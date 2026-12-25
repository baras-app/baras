//! Moving effects people already track over to the catalogue: the offer above the list, and
//! the dialog to review, move and move back

use baras_types::catalogue::EffectMoveView;
use dioxus::prelude::*;

use crate::components::modal::Modal;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum MoveAction {
    /// Ids of the moves
    Move(Vec<String>),
    Undo(Vec<String>),
    /// Leave these effects as they are and stop asking
    Keep(Vec<String>),
}

fn ids<'a>(moves: impl IntoIterator<Item = &'a EffectMoveView>) -> Vec<String> {
    moves.into_iter().map(|m| m.id.clone()).collect()
}

fn count<'a>(moves: impl IntoIterator<Item = &'a EffectMoveView>) -> String {
    match moves.into_iter().map(|m| m.names.len()).sum::<usize>() {
        1 => "1 effect".to_string(),
        n => format!("{n} effects"),
    }
}

/// Offered until everything is moved or kept
#[component]
pub(super) fn MoveBanner(
    movable: Vec<EffectMoveView>,
    busy: bool,
    on_action: EventHandler<MoveAction>,
    on_review: EventHandler<()>,
) -> Element {
    let open: Vec<&EffectMoveView> = movable.iter().filter(|m| !m.kept).collect();
    if open.is_empty() {
        return rsx! {};
    }
    let ready: Vec<&EffectMoveView> = open.iter().copied().filter(|m| m.notes.is_empty()).collect();
    let (ready_ids, open_ids) = (ids(ready.iter().copied()), ids(open.iter().copied()));
    let check: Vec<&EffectMoveView> = open.iter().copied().filter(|m| !m.notes.is_empty()).collect();
    rsx! {
        div { class: "catalogue-moves",
            i { class: "fa-solid fa-right-left" }
            div { class: "catalogue-moves-text",
                strong { "{count(open.iter().copied())} you track are in the catalogue too. " }
                "Move them over and they keep your colors, overlays, sounds and alerts, and start following your talents. Your old effects are only switched off, so you can move back at any time."
                if !check.is_empty() {
                    " The catalogue does something different for {count(check.iter().copied())}: see Review."
                }
            }
            div { class: "catalogue-actions",
                if !ready.is_empty() {
                    button {
                        class: "btn btn-success",
                        disabled: busy,
                        onclick: move |_| on_action.call(MoveAction::Move(ready_ids.clone())),
                        "Move {count(ready.iter().copied())}"
                    }
                }
                button { class: "btn", onclick: move |_| on_review.call(()), "Review" }
                button {
                    class: "btn btn-ghost",
                    disabled: busy,
                    title: "Keep your effects as they are. You can still move them from \"Your effects\"",
                    onclick: move |_| on_action.call(MoveAction::Keep(open_ids.clone())),
                    "Not now"
                }
            }
        }
    }
}

#[component]
pub(super) fn MoveReview(
    movable: Vec<EffectMoveView>,
    moved: Vec<EffectMoveView>,
    busy: bool,
    on_action: EventHandler<MoveAction>,
    on_close: EventHandler<()>,
) -> Element {
    let (ready, check): (Vec<EffectMoveView>, Vec<EffectMoveView>) =
        movable.into_iter().partition(|m| m.notes.is_empty());
    let (ready_ids, moved_ids) = (ids(&ready), ids(&moved));
    rsx! {
        Modal {
            title: "Your effects and the catalogue",
            class: "catalogue-review",
            on_close,
            footer: rsx! {
                if !moved_ids.is_empty() {
                    button {
                        class: "btn btn-warning",
                        disabled: busy,
                        onclick: move |_| on_action.call(MoveAction::Undo(moved_ids.clone())),
                        "Move everything back"
                    }
                }
                button { class: "btn", "data-esc-close": true, onclick: move |_| on_close.call(()), "Close" }
                if !ready_ids.is_empty() {
                    button {
                        class: "btn btn-success",
                        disabled: busy,
                        onclick: move |_| on_action.call(MoveAction::Move(ready_ids.clone())),
                        "Move all that are ready"
                    }
                }
            },
            div { class: "modal-body",
                if ready.is_empty() && check.is_empty() && moved.is_empty() {
                    p { class: "hint", "None of your effects are in the catalogue." }
                }
                MoveSection { title: "Ready to move", hint: "These look, sound and behave as they do now.", moves: ready, undo: false, busy, on_action }
                MoveSection { title: "Check first", hint: "The catalogue does something different here.", moves: check, undo: false, busy, on_action }
                MoveSection { title: "Moved", hint: "Moving back turns your old effects on again and the entries off.", moves: moved, undo: true, busy, on_action }
            }
        }
    }
}

#[component]
fn MoveSection(
    title: &'static str,
    hint: &'static str,
    moves: Vec<EffectMoveView>,
    undo: bool,
    busy: bool,
    on_action: EventHandler<MoveAction>,
) -> Element {
    if moves.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "catalogue-review-section",
            h4 { "{title} ({moves.len()})" }
            p { class: "hint", "{hint}" }
            for m in moves {
                div { class: "catalogue-review-row", key: "{m.id}",
                    div { class: "catalogue-row-text",
                        div {
                            strong { "{m.names.join(\", \")}" }
                            if !m.entries.is_empty() {
                                span { class: "text-muted", " → {m.entries.join(\", \")}" }
                            }
                        }
                        for note in m.notes.iter() {
                            div { class: "catalogue-review-note", "{note}" }
                        }
                    }
                    button {
                        class: "btn btn-sm",
                        disabled: busy,
                        onclick: move |_| {
                            let ids = vec![m.id.clone()];
                            on_action.call(if undo { MoveAction::Undo(ids) } else { MoveAction::Move(ids) });
                        },
                        if undo { "Move back" } else { "Move" }
                    }
                }
            }
        }
    }
}
