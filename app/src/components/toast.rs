//! Toast notification system for displaying user-facing messages.
//!
//! Provides a global toast manager accessible via context, with auto-dismiss
//! and manual close functionality.

use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

use crate::api;

/// Severity level for toast notifications.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastSeverity {
    /// Success messages - 5 second duration
    Success,
    /// Notices that need no action - 5 second duration
    Info,
    /// Warnings/errors - stay until dismissed
    Normal,
    /// Critical errors - stay until dismissed
    Critical,
}

/// A single toast notification.
#[derive(Clone)]
pub struct Toast {
    pub id: u32,
    pub message: String,
    pub severity: ToastSeverity,
    /// Optional clickable link displayed after the message.
    pub link: Option<String>,
    /// Text a "Copy Parsely Link" action puts on the clipboard
    pub copy: Option<String>,
}

/// Global toast manager for showing notifications.
///
/// Access via `use_toast()` from any component.
#[derive(Clone, Copy)]
pub struct ToastManager {
    toasts: Signal<Vec<Toast>>,
    next_id: Signal<u32>,
}

impl ToastManager {
    /// Create a new toast manager with empty state.
    pub fn new() -> Self {
        Self {
            // Root-owned: `spawn_forever` tasks (the file opener) show toasts
            toasts: Signal::new_in_scope(vec![], ScopeId::ROOT),
            next_id: Signal::new_in_scope(0, ScopeId::ROOT),
        }
    }

    /// Show a toast notification.
    ///
    /// Success and Info auto-dismiss after 5 seconds; a failure stays until
    /// closed so it can't be missed. Maximum 5 toasts are shown at once -
    /// oldest is removed if exceeded.
    pub fn show(&mut self, message: impl Into<String>, severity: ToastSeverity) {
        self.show_id(message, severity);
    }

    /// `show`, returning the toast's id for `dismiss`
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

        // Add toast, cap at 5 max (remove oldest if exceeded)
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

    /// Auto-dismiss on a plain browser task rather than a Dioxus `spawn`: toasts
    /// are also shown from Tauri event callbacks, outside the runtime, and the
    /// timer must outlive whichever component asked for the toast.
    fn dismiss_after(&self, id: u32, duration_ms: u32) {
        let mut toasts = self.toasts;
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(duration_ms).await;
            let _ = toasts.try_write().map(|mut w| w.retain(|t| t.id != id));
        });
    }

    /// Show a toast with a clickable link that auto-dismisses after `duration_ms`.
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

    /// A success toast offering to copy `link`; it stays longer than a plain
    /// one so the action can be reached after pasting the card.
    pub fn show_with_copy(&mut self, message: impl Into<String>, link: String) {
        // Shown as `Normal` so `show_id` sets no timer of its own
        let id = self.show_id(message, ToastSeverity::Normal);
        if let Some(t) = self.toasts.write().iter_mut().find(|t| t.id == id) {
            t.severity = ToastSeverity::Success;
            t.copy = Some(link);
        }
        self.dismiss_after(id, 10_000);
    }

    /// Manually dismiss a toast by ID.
    pub fn dismiss(&mut self, id: u32) {
        self.toasts.write().retain(|t| t.id != id);
    }
}

impl Default for ToastManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Initialize toast provider at app root.
///
/// Call this once in your App component before any children that might use toasts.
pub fn use_toast_provider() -> ToastManager {
    use_context_provider(ToastManager::new)
}

/// Get the toast manager from context.
///
/// Use this in any component to show toasts.
pub fn use_toast() -> ToastManager {
    use_context::<ToastManager>()
}

/// Toast container component - renders all active toasts.
///
/// Place this once at the end of your main layout.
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
