//! One header row over the encounter editor: area › boss, the open boss's
//! final-boss / enabled toggles, export and delete, and the area's own actions in a menu.

use dioxus::prelude::*;

use crate::api;
use crate::types::BossWithPath;

#[component]
pub fn EditorHeader(
    area_name: String,
    /// The open boss, if any
    boss: Option<BossWithPath>,
    on_refetch: EventHandler<()>,
    on_status: EventHandler<(String, bool)>,
    on_export_area: EventHandler<()>,
    on_import: EventHandler<()>,
    /// Offered only for an area the user created
    #[props(default)]
    on_delete_area: Option<EventHandler<()>>,
) -> Element {
    let mut menu_open = use_signal(|| false);
    let mut confirm_delete_area = use_signal(|| false);

    rsx! {
        div { class: "editor-header",
            h2 {
                span { class: if boss.is_some() { "editor-header-area" } else { "" }, "{area_name}" }
                if let Some(bwp) = boss.as_ref() {
                    i { class: "fa-solid fa-chevron-right editor-header-sep" }
                    span { title: "{bwp.boss.id}", "{bwp.boss.name}" }
                }
            }
            div { class: "editor-header-actions",
                if let Some(bwp) = boss.clone() {
                    BossActions { bwp, on_refetch, on_status }
                }
                if let Some(delete_area) = on_delete_area.filter(|_| confirm_delete_area()) {
                    span { class: "flex items-center gap-xs",
                        "Delete this area and every boss in it?"
                        button {
                            class: "btn btn-danger btn-sm",
                            onclick: move |_| {
                                confirm_delete_area.set(false);
                                delete_area.call(());
                            },
                            "Yes"
                        }
                        button { class: "btn btn-sm", onclick: move |_| confirm_delete_area.set(false), "No" }
                    }
                }
                div { class: "nav-menu",
                    button { class: "btn btn-sm btn-ghost", title: "Area actions", onclick: move |_| menu_open.toggle(),
                        i { class: "fa-solid fa-ellipsis-vertical" }
                    }
                    if menu_open() {
                        div { class: "nav-menu-backdrop", onclick: move |_| menu_open.set(false) }
                        div { class: "nav-menu-list",
                            for (icon, label, handler) in [
                                ("fa-solid fa-file-export", "Export Area", on_export_area),
                                ("fa-solid fa-file-import", "Import Into Area", on_import),
                            ] {
                                button {
                                    class: "nav-menu-item",
                                    onclick: move |_| {
                                        menu_open.set(false);
                                        handler.call(());
                                    },
                                    i { class: icon }
                                    " {label}"
                                }
                            }
                            if on_delete_area.is_some() {
                                button {
                                    class: "nav-menu-item",
                                    onclick: move |_| {
                                        menu_open.set(false);
                                        confirm_delete_area.set(true);
                                    },
                                    i { class: "fa-solid fa-trash" }
                                    " Delete Area"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Final-boss flag, enabled toggle, export and (for a user-created boss) delete
#[component]
fn BossActions(bwp: BossWithPath, on_refetch: EventHandler<()>, on_status: EventHandler<(String, bool)>) -> Element {
    let (id, path) = (bwp.boss.id.clone(), bwp.file_path.clone());
    let is_final = bwp.boss.is_final_boss;
    let enabled = bwp.boss.enabled;
    let (id_f, path_f, id_e, path_e) = (id.clone(), path.clone(), id.clone(), path.clone());
    let (id_d, path_d) = (id.clone(), path.clone());
    let mut confirm_delete = use_signal(|| false);

    rsx! {
        button {
            class: if is_final { "btn btn-sm btn-ghost text-warning" } else { "btn btn-sm btn-ghost text-muted" },
            title: if is_final { "Final boss (auto-stops ops timer): click to unset" } else { "Mark as final boss (auto-stops ops timer on kill)" },
            onclick: move |_| {
                let (bid, fp) = (id_f.clone(), path_f.clone());
                spawn(async move {
                    match api::update_boss_is_final_boss(&bid, &fp, !is_final).await {
                        Ok(()) => on_refetch.call(()),
                        Err(e) => on_status.call((e, true)),
                    }
                });
            },
            i { class: "fa-solid fa-flag" }
        }
        button {
            class: if enabled { "btn btn-sm btn-ghost text-success" } else { "btn btn-sm btn-ghost text-muted" },
            title: if enabled { "Enabled: click to disable this boss" } else { "Disabled: click to enable this boss" },
            onclick: move |_| {
                let (bid, fp) = (id_e.clone(), path_e.clone());
                spawn(async move {
                    match api::update_boss_enabled(&bid, &fp, !enabled).await {
                        Ok(()) => on_refetch.call(()),
                        Err(e) => on_status.call((e, true)),
                    }
                });
            },
            i { class: if enabled { "fa-solid fa-circle-check" } else { "fa-regular fa-circle" } }
        }
        button {
            class: "btn btn-sm",
            title: "Export this boss as TOML",
            onclick: move |_| {
                let (bid, fp) = (id.clone(), path.clone());
                spawn(async move {
                    match export_encounter(Some(&bid), &fp, &bid).await {
                        Ok(true) => on_status.call(("Boss exported".to_string(), false)),
                        Ok(false) => {}
                        Err(e) => on_status.call((e, true)),
                    }
                });
            },
            "Export"
        }
        if !bwp.is_builtin && confirm_delete() {
            span { class: "flex items-center gap-xs",
                "Delete Boss?"
                button {
                    class: "btn btn-danger btn-sm",
                    onclick: move |_| {
                        confirm_delete.set(false);
                        let (bid, fp) = (id_d.clone(), path_d.clone());
                        spawn(async move {
                            match api::delete_boss(&bid, &fp).await {
                                Ok(()) => {
                                    on_status.call(("Boss deleted".to_string(), false));
                                    on_refetch.call(());
                                }
                                Err(e) => on_status.call((e, true)),
                            }
                        });
                    },
                    "Yes"
                }
                button { class: "btn btn-sm", onclick: move |_| confirm_delete.set(false), "No" }
            }
        } else if !bwp.is_builtin {
            button {
                class: "btn btn-sm btn-ghost text-muted",
                title: "Delete this boss and its timers, phases and counters",
                onclick: move |_| confirm_delete.set(true),
                i { class: "fa-solid fa-trash" }
            }
        }
    }
}

/// A boss (or with no id, the whole area) as TOML in a file the user picks;
/// `Ok(false)` when the save dialog was cancelled
pub(super) async fn export_encounter(boss_id: Option<&str>, file_path: &str, stem: &str) -> Result<bool, String> {
    let result = api::export_encounter_toml(boss_id, file_path).await?;
    let suffix = if result.is_bundled { "_custom" } else { "" };
    let Some(path) = api::save_file_dialog(&format!("{stem}{suffix}.toml")).await else {
        return Ok(false);
    };
    api::save_export_file(&path, &result.toml).await?;
    Ok(true)
}
