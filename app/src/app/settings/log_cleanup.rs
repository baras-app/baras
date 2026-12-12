//! Settings → Log Management: the automatic cleanup rules, the archive folder and
//! the content that is never deleted. Every change saves immediately. The
//! actions that apply them (run cleanup, scan, rebuild) live on the Logs page.

use dioxus::prelude::*;

use baras_types::history::{ContentTag, LogCleanup};

use super::archive_folder::ArchiveFolder;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{ToastSeverity, use_toast};

const MB: f64 = 1_048_576.0;

async fn save_rules(rules: LogCleanup) -> Result<(), String> {
    let mut cfg = api::get_config().await.ok_or("Settings unavailable")?;
    cfg.log_cleanup = rules;
    api::update_config(&cfg).await
}

#[component]
pub(super) fn CleanupRules() -> Element {
    let mut toast = use_toast();
    let mut rules = use_signal(LogCleanup::default);
    let mut retain = use_signal(Vec::<ContentTag>::new);

    // Saved settings seed the controls once; edits save straight back
    let config = use_resource(|| async move { api::get_config().await });
    use_effect(move || {
        if let Some(Some(cfg)) = config.read().as_ref() {
            rules.set(cfg.log_cleanup.clone());
        }
    });
    let retain_loaded = use_resource(|| async move { api::get_retained_content().await.unwrap_or_default() });
    use_effect(move || {
        if let Some(r) = retain_loaded.read().as_ref() {
            retain.set(r.clone());
        }
    });

    let mut set_rules = move |r: LogCleanup| {
        rules.set(r.clone());
        spawn(async move {
            if let Err(err) = save_rules(r).await {
                toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
            }
        });
    };
    let mut toggle_retain = move |tag: ContentTag, on: bool| {
        let mut list = retain.read().clone();
        list.retain(|t| *t != tag);
        if on {
            list.push(tag);
        }
        retain.set(list.clone());
        spawn(async move {
            if let Err(err) = api::set_retained_content(&list).await {
                toast.show(format!("Failed to save retention list: {err}"), ToastSeverity::Normal);
            }
        });
    };
    let r = rules.read().clone();

    rsx! {
        SettingsGroup {
            id: "set-cleanup",
            title: "Log Management",
            desc: "Cleanup runs at startup or from the Logs tab.",
            note: "Archived logs can be restored from the Logs tab. Favorites, the live log and today's logs are never touched. Deleted logs keep their pulls in Statistics.",
            RuleRow {
                on: r.delete_smaller_than > 0,
                text: "Delete Logs Smaller Than",
                unit: "MB",
                step: "0.1",
                min: "0.1",
                value: format!("{:.1}", r.delete_smaller_than as f64 / MB),
                on_toggle: move |on: bool| {
                    let mut r = rules.read().clone();
                    r.delete_smaller_than = if on { MB as u64 } else { 0 };
                    set_rules(r);
                },
                on_value: move |v: String| {
                    if let Ok(mb) = v.parse::<f64>() && mb > 0.0 {
                        let mut r = rules.read().clone();
                        r.delete_smaller_than = (mb * MB) as u64;
                        set_rules(r);
                    }
                },
            }
            RuleRow {
                on: r.archive_after_days.is_some(),
                text: "Archive Logs Older Than",
                unit: "days",
                step: "1",
                min: "1",
                value: r.archive_after_days.unwrap_or(30).to_string(),
                on_toggle: move |on: bool| {
                    let mut r = rules.read().clone();
                    r.archive_after_days = on.then_some(30);
                    set_rules(r);
                },
                on_value: move |v: String| {
                    if let Ok(d) = v.parse::<u32>() && d > 0 {
                        let mut r = rules.read().clone();
                        r.archive_after_days = Some(d);
                        set_rules(r);
                    }
                },
            }
            RuleRow {
                on: r.delete_after_days.is_some(),
                text: "Delete Logs Older Than",
                unit: "days",
                step: "1",
                min: "1",
                value: r.delete_after_days.unwrap_or(90).to_string(),
                on_toggle: move |on: bool| {
                    let mut r = rules.read().clone();
                    r.delete_after_days = on.then_some(90);
                    set_rules(r);
                },
                on_value: move |v: String| {
                    if let Ok(d) = v.parse::<u32>() && d > 0 {
                        let mut r = rules.read().clone();
                        r.delete_after_days = Some(d);
                        set_rules(r);
                    }
                },
            }
            ArchiveFolder {}
            SettingRow { label: "Never Delete Logs Containing", hint: "Protected logs can still be archived",
                div { class: "app-settings-tags",
                    for tag in ContentTag::ALL {
                        {
                            let on = retain.read().contains(&tag);
                            rsx! {
                                label { key: "{tag.label()}", class: if on { "lib-tag-toggle on" } else { "lib-tag-toggle" },
                                    input { r#type: "checkbox", checked: on, onchange: move |e| toggle_retain(tag, e.checked()) }
                                    {tag.label()}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One rule: its wording, the number it applies, and an on/off switch
#[component]
fn RuleRow(
    on: bool,
    text: String,
    unit: String,
    step: String,
    min: String,
    value: String,
    on_toggle: EventHandler<bool>,
    on_value: EventHandler<String>,
) -> Element {
    rsx! {
        SwitchRow { label: text, checked: on, on_change: on_toggle,
            input {
                class: "input input-sm app-settings-num",
                r#type: "number",
                step: "{step}",
                min: "{min}",
                disabled: !on,
                value: "{value}",
                onchange: move |e| on_value.call(e.value()),
            }
            span { class: "app-settings-unit", "{unit}" }
        }
    }
}
