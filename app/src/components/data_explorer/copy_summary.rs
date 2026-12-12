//! Copy Summary: a boss pull's summary card as an image or text for Discord.

use dioxus::prelude::*;

use crate::api;
use crate::components::nav_menu::NavMenu;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::UiSessionState;

/// Percentiles on the shared card: off to share numbers without ranking people.
/// Kept for the session, across encounters.
static WITH_PERCENTILES: GlobalSignal<bool> = Signal::global(|| true);

#[component]
pub(super) fn CopySummaryMenu(encounter_idx: u32, state: Signal<UiSessionState>) -> Element {
    let toast = use_toast();
    // The image may wait on a ratings download: one request at a time
    let mut pending = use_signal(|| false);
    let run = move |output: &'static str, done: &'static str, failed: &'static str| {
        EventHandler::new(move |_| {
            if pending() {
                return;
            }
            pending.set(true);
            let mut toast = toast;
            spawn(async move {
                match api::copy_encounter_summary(encounter_idx, output, WITH_PERCENTILES()).await {
                    Ok(true) => toast.show(done, ToastSeverity::Success),
                    Ok(false) => {}
                    Err(e) => toast.show(format!("{failed}: {e}"), ToastSeverity::Normal),
                }
                pending.set(false);
            });
        })
    };

    let icon = if pending() {
        "fa-solid fa-spinner fa-spin"
    } else {
        "fa-solid fa-copy"
    };

    rsx! {
        NavMenu {
            label: "Copy Summary",
            icon,
            button_class: "btn btn-sm",
            align_right: true,
            items: vec![],
            actions: vec![
                ("fa-solid fa-image", "Copy Image".into(), "Copy the summary card as an image, ready to paste into Discord",
                    run("image", "Summary copied", "Failed to copy summary")),
                ("fa-solid fa-align-left", "Copy as Text".into(), "Copy the summary as a Discord code block",
                    run("text", "Summary copied", "Failed to copy summary")),
                ("fa-solid fa-floppy-disk", "Save as PNG".into(), "Save the summary card to a file",
                    run("file", "Summary saved", "Failed to save summary")),
                if WITH_PERCENTILES() {
                    ("fa-solid fa-eye", "Percentiles: Shown".into(), "Click to leave percentiles off the copied summary",
                        EventHandler::new(|_| *WITH_PERCENTILES.write() = false))
                } else {
                    ("fa-solid fa-eye-slash", "Percentiles: Hidden".into(), "Click to include percentiles in the copied summary",
                        EventHandler::new(|_| *WITH_PERCENTILES.write() = true))
                },
            ],
            state,
        }
    }
}
