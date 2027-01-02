use dioxus::prelude::*;

use crate::api::{self, SummaryKind};
use crate::components::nav_menu::NavMenu;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::Ui;

/// Off shares numbers without ranking people; kept for the session
static WITH_PERCENTILES: GlobalSignal<bool> = Signal::global(|| true);

/// `pending` holds the card in flight: one request at a time
fn share(
    fight_id: u32,
    card: SummaryKind,
    output: &'static str,
    pending: Signal<Option<SummaryKind>>,
) -> EventHandler<()> {
    share_as(fight_id, card, None, output, pending)
}

fn share_as(
    fight_id: u32,
    card: SummaryKind,
    player: Option<String>,
    output: &'static str,
    mut pending: Signal<Option<SummaryKind>>,
) -> EventHandler<()> {
    let mut toast = use_toast();
    EventHandler::new(move |_| {
        if pending().is_some() {
            return;
        }
        pending.set(Some(card));
        let player = player.clone();
        spawn(async move {
            let (done, failed) = if output == "file" {
                ("Card saved", "Failed to save card")
            } else {
                ("Card copied", "Failed to copy card")
            };
            match api::copy_encounter_summary(fight_id, card, output, WITH_PERCENTILES(), player.as_deref()).await {
                Ok(copied) if !copied.done => {}
                Ok(copied) => match copied.link {
                    Some(link) => toast.show_with_copy(done, link),
                    None => toast.show(done, ToastSeverity::Success),
                },
                Err(e) => toast.show(format!("{failed}: {e}"), ToastSeverity::Normal),
            }
            pending.set(None);
        });
    })
}

fn icon(busy: bool, idle: &'static str) -> &'static str {
    if busy { "fa-solid fa-spinner fa-spin" } else { idle }
}

#[component]
pub(super) fn CopySummaryBar(fight_id: u32, state: Ui) -> Element {
    let pending = use_signal(|| None);
    let (group, personal) = (SummaryKind::Group, SummaryKind::Personal);
    let copy_group = share(fight_id, group, "image", pending);
    let copy_personal = share(fight_id, personal, "image", pending);
    let percentiles = if WITH_PERCENTILES() {
        (
            "fa-solid fa-eye",
            "Percentiles: Shown".into(),
            "Click to leave percentiles off the cards",
            EventHandler::new(|_| *WITH_PERCENTILES.write() = false),
        )
    } else {
        (
            "fa-solid fa-eye-slash",
            "Percentiles: Hidden".into(),
            "Click to include percentiles on the cards",
            EventHandler::new(|_| *WITH_PERCENTILES.write() = true),
        )
    };

    rsx! {
        div { class: "flex gap-sm",
            button {
                class: "btn btn-sm",
                title: "Copy shareable card",
                onclick: move |_| copy_group.call(()),
                i { class: icon(pending() == Some(group), "fa-solid fa-users") }
                " Share Group"
            }
            button {
                class: "btn btn-sm",
                title: "Copy shareable card of your own numbers",
                onclick: move |_| copy_personal.call(()),
                i { class: icon(pending() == Some(personal), "fa-solid fa-user") }
                " Share Personal"
            }
            NavMenu {
                label: "Options",
                icon: "fa-solid fa-ellipsis-vertical",
                icon_only: true,
                button_class: "btn btn-sm",
                align_right: true,
                items: vec![],
                actions: vec![
                    percentiles,
                    ("fa-solid fa-align-left", "Copy Group as Text".into(), "A Discord code block of the group's numbers",
                        share(fight_id, group, "text", pending)),
                    ("fa-solid fa-align-left", "Copy Personal as Text".into(), "A Discord code block of your own numbers",
                        share(fight_id, personal, "text", pending)),
                    ("fa-solid fa-floppy-disk", "Save Group as PNG".into(), "Save the group's card to a file",
                        share(fight_id, group, "file", pending)),
                    ("fa-solid fa-floppy-disk", "Save Personal as PNG".into(), "Save your own card to a file",
                        share(fight_id, personal, "file", pending)),
                ],
                state,
            }
        }
    }
}

#[component]
pub(super) fn CopyChallengeButton(fight_id: u32, index: usize, occurrence: Option<usize>) -> Element {
    let pending = use_signal(|| None);
    let copy = share(fight_id, SummaryKind::Challenge { index, occurrence }, "image", pending);
    rsx! {
        button {
            class: "btn btn-xs",
            title: "Copy shareable card of this challenge",
            onclick: move |_| copy.call(()),
            i { class: icon(pending().is_some(), "fa-solid fa-share-nodes") }
        }
    }
}

/// A sidebar row's card: the group's, or the parse's own for a dummy fight
#[component]
pub(super) fn CopyFightIcon(fight_id: u32, dummy_player: Option<String>) -> Element {
    let pending = use_signal(|| None);
    let card = if dummy_player.is_some() {
        SummaryKind::Dummy
    } else {
        SummaryKind::Group
    };
    let copy = share_as(fight_id, card, dummy_player, "image", pending);
    let busy = pending().is_some();
    rsx! {
        button {
            class: "fight-action",
            class: if busy { "busy" },
            "data-hint": "Copy shareable card",
            "aria-label": "Copy shareable card",
            onclick: move |e: MouseEvent| {
                e.stop_propagation();
                copy.call(());
            },
            i { class: icon(busy, "fa-solid fa-users") }
        }
    }
}

#[component]
pub(super) fn CopyDummyButton(fight_id: u32, player: String) -> Element {
    let pending = use_signal(|| None);
    let copy = share_as(fight_id, SummaryKind::Dummy, Some(player), "image", pending);
    rsx! {
        button {
            class: "btn btn-sm",
            title: "Copy shareable card",
            onclick: move |_| copy.call(()),
            i { class: icon(pending().is_some(), "fa-solid fa-share-nodes") }
            " Share Parse"
        }
    }
}
