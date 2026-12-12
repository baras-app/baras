//! Sharing a pull to Discord: the group or personal summary card, or one challenge.

use dioxus::prelude::*;

use crate::api::{self, SummaryKind};
use crate::components::nav_menu::NavMenu;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::UiSessionState;

/// Percentiles on the shared card: off to share numbers without ranking people.
/// Kept for the session, across encounters.
static WITH_PERCENTILES: GlobalSignal<bool> = Signal::global(|| true);

/// Sends one card to the clipboard or a file and reports it in a toast.
/// `pending` holds the card in flight: one request at a time.
fn share(
    encounter_idx: u32,
    card: SummaryKind,
    output: &'static str,
    pending: Signal<Option<SummaryKind>>,
) -> EventHandler<()> {
    share_as(encounter_idx, card, None, output, pending)
}

/// `share`, for a card about one named player
fn share_as(
    encounter_idx: u32,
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
            match api::copy_encounter_summary(encounter_idx, card, output, WITH_PERCENTILES(), player.as_deref()).await
            {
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

/// In the timeline's controls row: one click copies the group or personal card as an image; the
/// rest (percentiles, text, saving) sits behind Options.
#[component]
pub(super) fn CopySummaryBar(encounter_idx: u32, state: Signal<UiSessionState>) -> Element {
    let pending = use_signal(|| None);
    let (group, personal) = (SummaryKind::Group, SummaryKind::Personal);
    let copy_group = share(encounter_idx, group, "image", pending);
    let copy_personal = share(encounter_idx, personal, "image", pending);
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
                title: "Copy the whole group's card as an image, ready to paste into Discord",
                onclick: move |_| copy_group.call(()),
                i { class: icon(pending() == Some(group), "fa-solid fa-users") }
                " Share Group"
            }
            button {
                class: "btn btn-sm",
                title: "Copy a card of your own numbers as an image, ready to paste into Discord",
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
                        share(encounter_idx, group, "text", pending)),
                    ("fa-solid fa-align-left", "Copy Personal as Text".into(), "A Discord code block of your own numbers",
                        share(encounter_idx, personal, "text", pending)),
                    ("fa-solid fa-floppy-disk", "Save Group as PNG".into(), "Save the group's card to a file",
                        share(encounter_idx, group, "file", pending)),
                    ("fa-solid fa-floppy-disk", "Save Personal as PNG".into(), "Save your own card to a file",
                        share(encounter_idx, personal, "file", pending)),
                ],
                state,
            }
        }
    }
}

/// One click copies a challenge (or one of its windows) as an image.
#[component]
pub(super) fn CopyChallengeButton(encounter_idx: u32, index: usize, occurrence: Option<usize>) -> Element {
    let pending = use_signal(|| None);
    let copy = share(
        encounter_idx,
        SummaryKind::Challenge { index, occurrence },
        "image",
        pending,
    );
    rsx! {
        button {
            class: "btn btn-xs",
            title: "Share this challenge: copies it as an image, ready to paste into Discord",
            onclick: move |_| copy.call(()),
            i { class: icon(pending().is_some(), "fa-solid fa-share-nodes") }
        }
    }
}

/// One click copies a training dummy parse as an image.
#[component]
pub(super) fn CopyDummyButton(encounter_idx: u32, player: String) -> Element {
    let pending = use_signal(|| None);
    let copy = share_as(encounter_idx, SummaryKind::Dummy, Some(player), "image", pending);
    rsx! {
        button {
            class: "btn btn-sm ml-auto",
            title: "Copy this parse's card as an image, ready to paste into Discord",
            onclick: move |_| copy.call(()),
            i { class: icon(pending().is_some(), "fa-solid fa-share-nodes") }
            " Share Parse"
        }
    }
}
