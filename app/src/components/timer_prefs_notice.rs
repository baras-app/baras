//! One-time notice after a player's custom timer edits moved into preferences

use dioxus::prelude::*;

use crate::api;
use crate::types::TimerPrefsNotice;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Shows once, when the migration changed something. `on_show_pinned`: open the encounter
/// builder on the timers still pinned to the player's edits
#[component]
pub fn TimerPrefsNoticeModal(on_show_pinned: EventHandler<()>) -> Element {
    let mut notice = use_signal(|| None::<TimerPrefsNotice>);
    use_future(move || async move {
        notice.set(api::take_timer_prefs_notice().await);
    });
    let Some(n) = notice() else {
        return rsx! {};
    };
    let pinned = n.pinned.len();

    rsx! {
        div { class: "modal-overlay", onclick: move |_| notice.set(None),
            div { class: "modal-content", onclick: move |e| e.stop_propagation(),
                div { class: "modal-header",
                    h3 { "Your timer setup is now kept as preferences" }
                }
                div { class: "flex flex-col gap-sm",
                    if n.prefs_set > 0 {
                        p {
                            "{plural(n.prefs_set, \"timer keeps\", \"timers keep\")} your colours, sounds, countdowns and lead-ins. "
                            "They now follow every fix to the built-in timers."
                        }
                    }
                    if n.copies_removed > 0 {
                        p {
                            "{plural(n.copies_removed, \"saved copy\", \"saved copies\")} held nothing else of yours "
                            "and now follow the built-in timers again."
                        }
                    }
                    if pinned > 0 {
                        p {
                            "{plural(pinned, \"timer has\", \"timers have\")} your own changes to how they work "
                            "and stay pinned to your version until you choose otherwise."
                        }
                    }
                    if !n.skipped_files.is_empty() {
                        p { class: "hint hint-warning",
                            "Left as they were (could not be read): {n.skipped_files.join(\", \")}"
                        }
                    }
                    p { class: "hint", "Your previous files are backed up beside the originals (.pre-timer-prefs.bak)." }
                }
                div { class: "modal-footer",
                    if pinned > 0 {
                        button {
                            class: "btn btn-sm",
                            onclick: move |_| {
                                notice.set(None);
                                on_show_pinned.call(());
                            },
                            "Show pinned timers"
                        }
                    }
                    button { class: "btn btn-primary btn-sm", onclick: move |_| notice.set(None), "OK" }
                }
            }
        }
    }
}
