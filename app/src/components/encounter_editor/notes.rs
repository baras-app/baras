use dioxus::prelude::*;

use crate::api;
use crate::app::helpers::is_macos;
use crate::components::editor_drawer::EditorDrawer;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::shortcuts::key_text;
use crate::types::BossWithPath;

// ─────────────────────────────────────────────────────────────────────────────
// Notes Tab
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub fn NotesTab(boss_with_path: BossWithPath, on_change: EventHandler<Option<String>>) -> Element {
    let mut toast = use_toast();
    let mut notes_text = use_signal(|| boss_with_path.boss.notes.clone().unwrap_or_default());
    let mut is_dirty = use_signal(|| false);
    let mut is_saving = use_signal(|| false);

    let boss_id = boss_with_path.boss.id.clone();
    let file_path = boss_with_path.file_path.clone();
    let save = use_callback(move |_: ()| {
        if !is_dirty() || is_saving() {
            return;
        }
        let notes_value = notes_text();
        let notes_to_save = (!notes_value.trim().is_empty()).then_some(notes_value);
        let (boss_id, file_path) = (boss_id.clone(), file_path.clone());
        is_saving.set(true);
        spawn(async move {
            if toast
                .ok(
                    api::update_boss_notes(&boss_id, &file_path, notes_to_save.clone()).await,
                    "Failed to save",
                )
                .is_some()
            {
                on_change.call(notes_to_save);
                is_dirty.set(false);
                toast.show("Notes saved", ToastSeverity::Success);
            }
            is_saving.set(false);
        });
    });

    rsx! {
        div { class: "notes-tab text-sm text-muted",
            p { "Notes show on the Notes overlay during this encounter." }
            p {
                "Markdown: "
                code { "## headers" }
                ", "
                code { "**bold**" }
                ", "
                code { "*italic*" }
                ", "
                code { "- bullets" }
                ", "
                code { "1. numbered lists" }
                ", "
                code { "---" }
                " dividers, "
                code { "| a | b |" }
                {key_text(" tables. Ctrl+S saves.")}
            }
        }
        EditorDrawer {
            title: "Encounter Notes".to_string(),
            dirty: is_dirty(),
            actions: rsx! {
                button {
                    class: "btn btn-success btn-sm",
                    disabled: !is_dirty() || is_saving(),
                    onclick: move |_| save.call(()),
                    if is_saving() { "Saving..." } else { "Save" }
                }
            },
            textarea {
                class: "notes-textarea",
                placeholder: "## Tank Notes\n- Swap at 3 stacks\n\n## Healer Notes\n- Watch for raid damage\n\n## DPS Notes\n- Kill adds first",
                value: "{notes_text}",
                oninput: move |e| {
                    notes_text.set(e.value());
                    is_dirty.set(true);
                },
                onkeydown: move |e: Event<KeyboardData>| {
                    let held = e.modifiers();
                    if (held.ctrl() || (is_macos() && held.meta())) && e.key() == Key::Character("s".to_string()) {
                        e.prevent_default();
                        save.call(());
                    }
                },
            }
            div { class: "text-xs text-muted mt-xs text-right", "{notes_text().len()} characters" }
        }
    }
}
