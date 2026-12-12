//! Sound picker for timer/effect audio cues: one select-looking button over
//! a menu that searches every sound category at once, with the categories as
//! headings and a preview on each row.
//!
//! The picked value is persisted as `"folder/filename.mp3"`
//! (e.g. `"mechanic-sounds/Acid Deluge.mp3"`); legacy bare filenames stay
//! readable since the backend resolver falls back to the General `sounds/`
//! folder when no folder prefix is present.

use dioxus::prelude::*;

use crate::api;
use crate::components::form_fields::Field;
use crate::types::SoundCategory;

#[derive(Props, Clone, PartialEq)]
pub struct SoundPickerProps {
    /// The persisted audio file reference, or `None` for no selection.
    pub value: Option<String>,

    /// Fires when the user changes the selection, picks a new file via
    /// Browse, or clears it to `(speak name)`.
    pub on_change: EventHandler<Option<String>>,
    /// After the "Sound" label (a timer's preference marker)
    #[props(default)]
    pub mark: Option<Element>,
    #[props(default = "Sound")]
    pub label: &'static str,
    /// Offer `(speak name)`: off where there is no single name to speak
    #[props(default = true)]
    pub speak_name: bool,
}

#[component]
pub fn SoundPicker(props: SoundPickerProps) -> Element {
    let mut categories = use_signal(Vec::<SoundCategory>::new);
    let mut open = use_signal(|| false);
    let mut search = use_signal(String::new);
    use_future(move || async move { categories.set(api::list_sound_files().await) });

    let on_change = props.on_change;
    let cats = categories();
    let current = props.value.clone().unwrap_or_default();
    let is_silent = current == baras_types::NO_SOUND;
    let has_file = !current.is_empty() && !is_silent;
    let found = find(&cats, &current);
    let label = match (&found, current.as_str()) {
        (_, "") => "(speak name)".to_string(),
        _ if is_silent => "(no sound)".to_string(),
        (Some((cat, name)), _) => format!("{name} · {cat}"),
        // A browsed file: its name, the full path in the tooltip
        (None, path) => format!("{} (custom)", path.rsplit(['/', '\\']).next().unwrap_or(path)),
    };
    let query = search().to_lowercase();
    let mut pick = move |v: Option<String>| {
        open.set(false);
        search.set(String::new());
        on_change.call(v);
    };
    let preview = |file: String| {
        move |e: MouseEvent| {
            e.stop_propagation();
            let file = file.clone();
            spawn(async move {
                let _ = api::preview_sound(&file).await;
            });
        }
    };

    rsx! {
        Field { label: props.label, mark: props.mark.clone(),
            div { class: "nav-menu sound-picker",
                button {
                    class: "select-trigger sound-picker-trigger",
                    r#type: "button",
                    title: if found.is_none() && has_file { current.clone() } else { label.clone() },
                    onclick: move |_| open.toggle(),
                    "{label}"
                }
                if open() {
                    div { class: "nav-menu-backdrop", onclick: move |_| { open.set(false); search.set(String::new()); } }
                    div { class: "nav-menu-list sound-picker-list",
                        input {
                            r#type: "text",
                            class: "sound-picker-search",
                            placeholder: "Search all sounds",
                            autofocus: true,
                            value: "{search}",
                            oninput: move |e| search.set(e.value()),
                        }
                        if query.is_empty() {
                            if props.speak_name {
                                button {
                                    class: if current.is_empty() { "nav-menu-item active" } else { "nav-menu-item" },
                                    r#type: "button",
                                    onclick: move |_| pick(None),
                                    "(speak name)"
                                }
                            }
                            button {
                                class: if is_silent { "nav-menu-item active" } else { "nav-menu-item" },
                                r#type: "button",
                                onclick: move |_| pick(Some(baras_types::NO_SOUND.to_string())),
                                "(no sound)"
                            }
                        }
                        for cat in cats.iter() {
                            {
                                let files: Vec<&String> = cat.files.iter().filter(|n| query.is_empty() || n.to_lowercase().contains(&query)).collect();
                                rsx! {
                                    if !files.is_empty() {
                                        div { key: "{cat.folder}", class: "sound-picker-group", "{cat.name}" }
                                        for name in files {
                                            {
                                                let value = format!("{}/{}", cat.folder, name);
                                                let active = is_selected(&current, &value, name, &cat.folder);
                                                let picked = value.clone();
                                                rsx! {
                                                    div {
                                                        key: "{value}",
                                                        class: if active { "nav-menu-item sound-picker-item active" } else { "nav-menu-item sound-picker-item" },
                                                        onclick: move |_| pick(Some(picked.clone())),
                                                        span { class: "sound-picker-name", "{name}" }
                                                        button {
                                                            class: "btn btn-xs btn-ghost btn-icon",
                                                            r#type: "button",
                                                            title: "Preview",
                                                            onclick: preview(value.clone()),
                                                            i { class: "fa-solid fa-play" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            button {
                class: "btn btn-sm btn-icon",
                r#type: "button",
                disabled: !has_file,
                title: if has_file { "Preview sound" } else { "Select a sound first" },
                onclick: preview(current.clone()),
                i { class: "fa-solid fa-play" }
            }
            button {
                class: "btn btn-sm btn-icon",
                r#type: "button",
                title: "Choose an .mp3 or .wav file",
                onclick: move |_| {
                    spawn(async move {
                        if let Some(path) = api::pick_audio_file().await {
                            let lower = path.to_lowercase();
                            if lower.ends_with(".mp3") || lower.ends_with(".wav") {
                                on_change.call(Some(path));
                            }
                        }
                    });
                },
                i { class: "fa-solid fa-folder-open" }
            }
        }
    }
}

/// A stored value names this file; legacy bare names mean the General folder
fn is_selected(current: &str, value: &str, name: &str, folder: &str) -> bool {
    current == value || (folder == "sounds" && current == name)
}

/// (category name, file name) the stored value points at, if it is a bundled sound
fn find<'a>(cats: &'a [SoundCategory], value: &str) -> Option<(&'a str, &'a str)> {
    cats.iter().find_map(|c| {
        c.files
            .iter()
            .find(|n| is_selected(value, &format!("{}/{}", c.folder, n), n, &c.folder))
            .map(|n| (c.name.as_str(), n.as_str()))
    })
}
