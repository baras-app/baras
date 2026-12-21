use dioxus::prelude::*;

use super::toast::{ToastSeverity, use_toast};
use crate::api;

#[derive(Clone, PartialEq)]
pub enum ParselyUploadType {
    File {
        path: String,
        filename: String,
    },
    Encounter {
        path: String,
        encounter_name: String,
        enc_id: u64,
        start_line: u64,
        end_line: u64,
        area_entered_line: Option<u64>,
    },
}

#[derive(Clone)]
struct ParselyUploadRequest {
    upload_type: ParselyUploadType,
    visibility: u8,
    notes: String,
    guild_log: bool,
    /// None if the user has no guilds configured
    guild: Option<String>,
    /// Explicit opt-out: overrides the default fallback to the last-selected guild
    no_guild: bool,
}

#[derive(Clone, Copy)]
pub struct ParselyUploadManager {
    request: Signal<Option<ParselyUploadRequest>>,
    /// The user's last explicit "None" pick, kept for the session so later uploads default to no guild
    no_guild_default: Signal<bool>,
    /// The user's last explicit guild pick, kept for the session; ahead of the saved guild
    guild_pick: Signal<Option<String>>,
}

impl ParselyUploadManager {
    pub fn new() -> Self {
        Self {
            request: Signal::new(None),
            no_guild_default: Signal::new(false),
            guild_pick: Signal::new(None),
        }
    }

    pub fn open_file(&mut self, path: String, filename: String) {
        let no_guild = *self.no_guild_default.read();
        *self.request.write() = Some(ParselyUploadRequest {
            upload_type: ParselyUploadType::File { path, filename },
            visibility: 1,
            notes: String::new(),
            guild_log: false,
            guild: None,
            no_guild,
        });
    }

    pub fn open_encounter(
        &mut self,
        path: String,
        encounter_name: String,
        enc_id: u64,
        start_line: u64,
        end_line: u64,
        area_entered_line: Option<u64>,
    ) {
        let no_guild = *self.no_guild_default.read();
        *self.request.write() = Some(ParselyUploadRequest {
            upload_type: ParselyUploadType::Encounter {
                path,
                encounter_name,
                enc_id,
                start_line,
                end_line,
                area_entered_line,
            },
            visibility: 1,
            notes: String::new(),
            guild_log: false,
            guild: None,
            no_guild,
        });
    }

    pub fn close(&mut self) {
        *self.request.write() = None;
    }
}

impl Default for ParselyUploadManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn use_parsely_upload_provider() -> ParselyUploadManager {
    use_context_provider(ParselyUploadManager::new)
}

pub fn use_parsely_upload() -> ParselyUploadManager {
    use_context::<ParselyUploadManager>()
}

#[component]
pub fn ParselyUploadModal() -> Element {
    let mut manager = use_parsely_upload();
    let config = crate::state::use_config().value;
    let (guilds, saved_guild) = {
        let c = config.read();
        (c.parsely.guilds.clone(), c.parsely.selected_guild.clone())
    };
    let mut guild_pick = manager.guild_pick;
    let mut toast = use_toast();

    let request = manager.request.read();
    let mut is_uploading = use_signal(|| false);

    let guild_configured = !guilds.is_empty();

    let Some(req) = request.as_ref() else {
        return rsx! {};
    };

    // Explicit pick, else the saved guild, else the first configured; "None" skips the fallbacks
    let active_guild: Option<String> = if req.no_guild {
        None
    } else {
        req.guild
            .clone()
            .or_else(|| {
                guild_pick
                    .read()
                    .clone()
                    .or(saved_guild)
                    .filter(|g| guilds.iter().any(|x| x == g))
            })
            .or_else(|| guilds.first().cloned())
    };

    let display_name = match &req.upload_type {
        ParselyUploadType::File { filename, .. } => filename.clone(),
        ParselyUploadType::Encounter { encounter_name, .. } => encounter_name.clone(),
    };

    rsx! {
        div {
            class: "modal-backdrop",
            onclick: move |_| {
                manager.close();
            },
            div {
                class: "parsely-upload-modal",
                onclick: move |e| e.stop_propagation(),
                div { class: "modal-header",
                    h3 { "Parsely Upload" }
                    button {
                        class: "btn btn-close",
                        onclick: move |_| manager.close(),
                        title: "Close",
                        i { class: "fa-solid fa-xmark" }
                    }
                }

                div { class: "modal-content",
                    p { class: "upload-message",
                        "Uploading "
                        strong { "{display_name}" }
                    }

                    label { r#for: "parsely-notes", class: "field-header", "Optional Note" }
                    textarea {
                        id: "parsely-notes",
                        class: "parsely-upload-notes",
                        placeholder: "Add a note about this upload...",
                        rows: 3,
                        disabled: is_uploading(),
                        value: "{req.notes}",
                        oninput: move |e| {
                            if let Some(req) = manager.request.write().as_mut() {
                                req.notes = e.value();
                            }
                        }
                    }

                    div { class: "parsely-upload-visibility",
                        label { class: "field-header", "Visibility" }
                        div { class: "radio-group",
                            label { class: "radio-option",
                                input {
                                    r#type: "radio",
                                    name: "visibility",
                                    value: "1",
                                    checked: req.visibility == 1,
                                    disabled: is_uploading(),
                                    onchange: move |_| {
                                        if let Some(req) = manager.request.write().as_mut() {
                                            req.visibility = 1;
                                        }
                                    }
                                }
                                " Public"
                            }
                            label { class: "radio-option",
                                input {
                                    r#type: "radio",
                                    name: "visibility",
                                    value: "2",
                                    checked: req.visibility == 2,
                                    disabled: is_uploading(),
                                    onchange: move |_| {
                                        if let Some(req) = manager.request.write().as_mut() {
                                            req.visibility = 2;
                                        }
                                    }
                                }
                                " Guild Only"
                            }
                            label { class: "radio-option",
                                input {
                                    r#type: "radio",
                                    name: "visibility",
                                    value: "0",
                                    checked: req.visibility == 0,
                                    disabled: is_uploading(),
                                    onchange: move |_| {
                                        if let Some(req) = manager.request.write().as_mut() {
                                            req.visibility = 0;
                                        }
                                    }
                                }
                                " Private"
                            }
                        }
                    }

                    if guild_configured {
                        div { class: "parsely-upload-guild-select",
                            label { r#for: "parsely-guild-select", class: "field-header", "Guild" }
                            select {
                                id: "parsely-guild-select",
                                class: "select",
                                disabled: is_uploading(),
                                value: active_guild.clone().unwrap_or_default(),
                                onchange: move |e| {
                                    let val = e.value();
                                    let mut req = manager.request.write();
                                    let Some(req) = req.as_mut() else { return };
                                    if val.is_empty() {
                                        req.no_guild = true;
                                        req.guild = None;
                                        req.guild_log = false;
                                        manager.no_guild_default.set(true);
                                    } else {
                                        req.no_guild = false;
                                        req.guild = Some(val.clone());
                                        guild_pick.set(Some(val));
                                        manager.no_guild_default.set(false);
                                    }
                                },
                                option {
                                    key: "__no_guild__",
                                    value: "",
                                    selected: req.no_guild,
                                    "None"
                                }
                                for g in guilds.iter() {
                                    option {
                                        key: "{g}",
                                        value: "{g}",
                                        selected: active_guild.as_deref() == Some(g.as_str()),
                                        "{g}"
                                    }
                                }
                            }
                        }
                    }

                    {
                        let guild_log_enabled = guild_configured && !req.no_guild;
                        rsx! {
                            div { class: "parsely-upload-guild-log", style: "text-align: left;",
                                label {
                                    class: if guild_log_enabled { "checkbox-option" } else { "checkbox-option disabled" },
                                    input {
                                        r#type: "checkbox",
                                        checked: req.guild_log,
                                        disabled: is_uploading() || !guild_log_enabled,
                                        onchange: move |e| {
                                            if let Some(req) = manager.request.write().as_mut() {
                                                req.guild_log = e.checked();
                                            }
                                        }
                                    }
                                    " Tag All Participants as Guild Members"
                                    if !guild_configured {
                                        span { class: "guild-log-hint", " (No guild configured)" }
                                    } else if req.no_guild {
                                        span { class: "guild-log-hint", " (No guild selected)" }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "modal-footer",
                    button {
                        class: "btn btn-secondary",
                        onclick: move |_| manager.close(),
                        "Cancel"
                    }
                    button {
                        class: "btn btn-primary",
                        disabled: is_uploading(),
                        onclick: move |_| {
                            let Some(upload_req) = manager.request.read().clone() else { return };
                            let visibility = upload_req.visibility;
                            let no_guild = upload_req.no_guild;
                            // guild_log only makes sense with a guild attribution.
                            let guild_log = upload_req.guild_log && !no_guild;
                            let guild = if no_guild {
                                None
                            } else {
                                upload_req.guild.clone().or_else(|| active_guild.clone())
                            };
                            let notes = if upload_req.notes.is_empty() {
                                None
                            } else {
                                Some(upload_req.notes.clone())
                            };

                            is_uploading.set(true);

                            spawn(async move {
                                let is_file_upload = matches!(&upload_req.upload_type, ParselyUploadType::File { .. });
                                let upload_path = match &upload_req.upload_type {
                                    ParselyUploadType::File { path, .. } => path.clone(),
                                    ParselyUploadType::Encounter { path, .. } => path.clone(),
                                };
                                let display_name = match &upload_req.upload_type {
                                    ParselyUploadType::File { filename, .. } => filename.clone(),
                                    ParselyUploadType::Encounter { encounter_name, .. } => encounter_name.clone(),
                                };

                                let result = match upload_req.upload_type {
                                    ParselyUploadType::File { path, .. } => {
                                        let resp = api::upload_to_parsely(&path, visibility, notes, guild_log, guild, no_guild).await;
                                        // Remember the upload so the Library can link instead of re-uploading
                                        if let Ok(ref r) = resp
                                            && r.success
                                            && let Some(ref link) = r.link
                                        {
                                            let _ = api::set_log_parsely_link(&path, link, visibility).await;
                                        }
                                        resp
                                    }
                                    ParselyUploadType::Encounter {
                                        path,
                                        enc_id,
                                        start_line,
                                        end_line,
                                        area_entered_line,
                                        ..
                                    } => {
                                        let resp = api::upload_encounter_to_parsely(
                                            &path,
                                            start_line,
                                            end_line,
                                            area_entered_line,
                                            visibility,
                                            notes,
                                            guild_log,
                                            guild,
                                            no_guild,
                                        ).await;

                                        if let Ok(ref r) = resp
                                            && r.success
                                                && let Some(ref link) = r.link {
                                                    let _ = api::set_encounter_parsely_link(enc_id, link, visibility).await;

                                                    if let Some(window) = web_sys::window()
                                                        && let Ok(event) = web_sys::CustomEvent::new("parsely-upload-success") {
                                                            let _ = window.dispatch_event(&event);
                                                        }
                                                }

                                        resp
                                    }
                                };

                                is_uploading.set(false);
                                manager.close();

                                // File uploads only: encounter uploads update through parsely_link and parsely-upload-success
                                if is_file_upload
                                    && let Some(window) = web_sys::window() {
                                        let global = js_sys::global();
                                        match &result {
                                            Ok(resp) if resp.success => {
                                                let link = resp.link.clone().unwrap_or_default();
                                                let data = format!("{}|true|{}", upload_path, link);
                                                js_sys::Reflect::set(&global, &"__parsely_upload_result".into(), &data.into()).ok();
                                            }
                                            Ok(resp) => {
                                                let err = resp.error.clone().unwrap_or_else(|| "Upload failed".to_string());
                                                let data = format!("{}|false|{}", upload_path, err);
                                                js_sys::Reflect::set(&global, &"__parsely_upload_result".into(), &data.into()).ok();
                                            }
                                            Err(e) => {
                                                let data = format!("{}|false|{}", upload_path, e);
                                                js_sys::Reflect::set(&global, &"__parsely_upload_result".into(), &data.into()).ok();
                                            }
                                        }

                                        if let Ok(event) = web_sys::Event::new("parsely-upload-complete") {
                                            let _ = window.dispatch_event(&event);
                                        }
                                    }

                                match result {
                                    Ok(resp) if resp.success => {
                                        if let Some(link) = resp.link {
                                            toast.show_with_link(
                                                format!("Uploaded {}: ", display_name),
                                                link,
                                                ToastSeverity::Success,
                                                15_000,
                                            );
                                        } else {
                                            toast.show(
                                                format!("Uploaded {}", display_name),
                                                ToastSeverity::Success,
                                            );
                                        }
                                    }
                                    Ok(resp) => {
                                        let err = resp.error.unwrap_or_else(|| "Upload failed".to_string());
                                        toast.show(format!("Upload failed: {}", err), ToastSeverity::Critical);
                                    }
                                    Err(e) => {
                                        toast.show(format!("Upload error: {}", e), ToastSeverity::Critical);
                                    }
                                }
                            });
                        },
                        if is_uploading() {
                            i { class: "fa-solid fa-spinner fa-spin" }
                            " Uploading..."
                        } else {
                            i { class: "fa-solid fa-cloud-arrow-up" }
                            " Upload"
                        }
                    }
                }
            }
        }
    }
}
