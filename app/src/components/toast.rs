use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

use crate::api;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastSeverity {
    /// 5 second duration
    Success,
    /// 5 second duration
    Info,
    Normal,
    Critical,
}

#[derive(Clone)]
pub struct Toast {
    pub id: u32,
    pub message: String,
    pub severity: ToastSeverity,
    pub link: Option<String>,
    pub copy: Option<String>,
}

#[derive(Clone, Copy)]
pub struct ToastManager {
    toasts: Signal<Vec<Toast>>,
    next_id: Signal<u32>,
}

impl ToastManager {
    pub fn new() -> Self {
        Self {
            // Root-owned: `spawn_forever` tasks (the file opener) show toasts
            toasts: Signal::new_in_scope(vec![], ScopeId::ROOT),
            next_id: Signal::new_in_scope(0, ScopeId::ROOT),
        }
    }

    /// Success and Info auto-dismiss after 5 seconds; a failure stays until closed. At most 5 shown, oldest dropped
    pub fn show(&mut self, message: impl Into<String>, severity: ToastSeverity) {
        self.show_id(message, severity);
    }

    /// The value, or None after a failure toast: `fail: error`, or the error alone when `fail` is empty
    pub fn ok<T>(mut self, result: Result<T, String>, fail: &str) -> Option<T> {
        result
            .map_err(|e| {
                let msg = if fail.is_empty() { e } else { format!("{fail}: {e}") };
                self.show(msg, ToastSeverity::Normal);
            })
            .ok()
    }

    /// `ok`, plus `done` as a success toast
    pub fn done<T>(mut self, result: Result<T, String>, done: &str, fail: &str) -> Option<T> {
        let value = self.ok(result, fail)?;
        self.show(done, ToastSeverity::Success);
        Some(value)
    }

    /// Copies through the backend, then toasts `done`
    pub fn copy(self, text: String, done: String) {
        // A menu entry closes its menu on click, which drops the entry and any task it owns
        spawn_forever(async move {
            self.done(api::copy_text(&text).await, &done, "Failed to copy");
        });
    }

    /// Returns the toast's id for `dismiss`
    pub fn show_id(&mut self, message: impl Into<String>, severity: ToastSeverity) -> u32 {
        let id = *self.next_id.peek();
        *self.next_id.write() += 1;

        let toast = Toast {
            id,
            message: message.into(),
            severity,
            link: None,
            copy: None,
        };

        {
            let mut toasts = self.toasts.write();
            if toasts.len() >= 5 {
                toasts.remove(0);
            }
            toasts.push(toast);
        }

        if matches!(severity, ToastSeverity::Success | ToastSeverity::Info) {
            self.dismiss_after(id, 5000);
        }
        id
    }

    /// A plain browser task, not a Dioxus `spawn`: toasts also come from Tauri callbacks outside the runtime, and the timer must outlive the asking component
    fn dismiss_after(&self, id: u32, duration_ms: u32) {
        let mut toasts = self.toasts;
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(duration_ms).await;
            let _ = toasts.try_write().map(|mut w| w.retain(|t| t.id != id));
        });
    }

    pub fn show_with_link(
        &mut self,
        message: impl Into<String>,
        link: String,
        severity: ToastSeverity,
        duration_ms: u32,
    ) {
        let id = *self.next_id.peek();
        *self.next_id.write() += 1;

        let toast = Toast {
            id,
            message: message.into(),
            severity,
            link: Some(link),
            copy: None,
        };

        {
            let mut toasts = self.toasts.write();
            if toasts.len() >= 5 {
                toasts.remove(0);
            }
            toasts.push(toast);
        }

        self.dismiss_after(id, duration_ms);
    }

    /// Stays longer than a plain one so the action can be reached after pasting the card
    pub fn show_with_copy(&mut self, message: impl Into<String>, link: String) {
        // Shown as `Normal` so `show_id` sets no timer of its own
        let id = self.show_id(message, ToastSeverity::Normal);
        if let Some(t) = self.toasts.write().iter_mut().find(|t| t.id == id) {
            t.severity = ToastSeverity::Success;
            t.copy = Some(link);
        }
        self.dismiss_after(id, 10_000);
    }

    pub fn dismiss(&mut self, id: u32) {
        self.toasts.write().retain(|t| t.id != id);
    }
}

impl Default for ToastManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn use_toast_provider() -> ToastManager {
    use_context_provider(ToastManager::new)
}

pub fn use_toast() -> ToastManager {
    use_context::<ToastManager>()
}

#[component]
pub fn ToastFrame() -> Element {
    let mut manager = use_toast();
    let toasts = manager.toasts.read();

    rsx! {
        div { class: "toast-container",
            for toast in toasts.iter() {
                div {
                    key: "{toast.id}",
                    class: match toast.severity {
                        ToastSeverity::Success => "toast toast-success",
                        ToastSeverity::Info => "toast toast-info",
                        ToastSeverity::Normal => "toast",
                        ToastSeverity::Critical => "toast toast-critical",
                    },
                    span { class: "toast-icon",
                        match toast.severity {
                            ToastSeverity::Success => rsx! { i { class: "fa-solid fa-circle-check" } },
                            ToastSeverity::Info => rsx! { i { class: "fa-solid fa-circle-info" } },
                            _ => rsx! { i { class: "fa-solid fa-triangle-exclamation" } },
                        }
                    }
                    span { class: "toast-message",
                        "{toast.message}"
                        if let Some(link) = &toast.link {
                            a {
                                class: "toast-link",
                                onclick: {
                                    let link = link.clone();
                                    move |e: Event<MouseData>| {
                                        e.prevent_default();
                                        let link = link.clone();
                                        spawn(async move { api::open_url(&link).await; });
                                    }
                                },
                                "{link}"
                            }
                        }
                        if let Some(text) = &toast.copy {
                            a {
                                class: "toast-link",
                                onclick: {
                                    let text = text.clone();
                                    move |e: Event<MouseData>| {
                                        e.prevent_default();
                                        let text = text.clone();
                                        spawn(async move {
                                            let _ = api::copy_text(&text).await;
                                        });
                                    }
                                },
                                "Copy Parsely Link"
                            }
                        }
                    }
                    button {
                        class: "toast-close",
                        title: "Dismiss",
                        onclick: {
                            let id = toast.id;
                            move |_| manager.dismiss(id)
                        },
                        i { class: "fa-solid fa-xmark" }
                    }
                }
            }
        }
    }
}
