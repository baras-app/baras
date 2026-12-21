use dioxus::prelude::*;

// ─────────────────────────────────────────────────────────────────────────
// Size: dragged width and folded state, shared by both editors for the session
// ─────────────────────────────────────────────────────────────────────────

/// None = the CSS default
static DRAWER_WIDTH: GlobalSignal<Option<f64>> = Signal::global(|| None);
/// Folded until an item is opened, so a page first shows its list alone
static DRAWER_COLLAPSED: GlobalSignal<bool> = Signal::global(|| true);

const MIN_WIDTH: f64 = 360.0;

pub fn window_width() -> f64 {
    web_sys::window()
        .and_then(|w| w.inner_width().ok())
        .and_then(|v| v.as_f64())
        .unwrap_or(1600.0)
}

/// The CSS default: clamp(440px, 46vw, 860px)
fn default_width() -> f64 {
    (window_width() * 0.46).clamp(440.0, 860.0)
}

/// Both the drawer and the push padding read the dragged width
pub fn layout_style() -> String {
    DRAWER_WIDTH()
        .map(|w| format!("--editor-drawer-w: {w:.0}px"))
        .unwrap_or_default()
}

/// Double-click for the default; `fallback` approximates the CSS default for the drag start
#[component]
pub fn ResizeHandle(width: Signal<Option<f64>>, fallback: f64) -> Element {
    // (pointer x, width) when the drag started
    let mut drag = use_signal(|| None::<(f64, f64)>);
    rsx! {
        div {
            class: "editor-drawer-resize",
            title: "Drag to resize · double-click to reset",
            onmousedown: move |e| {
                e.prevent_default();
                drag.set(Some((e.client_coordinates().x, width.peek().unwrap_or(fallback))));
            },
            ondoubleclick: move |_| width.set(None),
        }
        // Full-window catcher while dragging, so the pointer can leave the grip
        if let Some((x0, w0)) = drag() {
            div {
                class: "editor-drawer-drag-capture",
                onmousemove: move |e| {
                    let w = (w0 + x0 - e.client_coordinates().x).clamp(MIN_WIDTH, window_width() * 0.7);
                    width.set(Some(w));
                },
                onmouseup: move |_| drag.set(None),
            }
        }
    }
}

#[component]
fn CollapseButton() -> Element {
    let collapsed = DRAWER_COLLAPSED();
    rsx! {
        button {
            class: "btn btn-xs btn-ghost editor-drawer-fold",
            title: if collapsed { "Expand the editor" } else { "Collapse the editor" },
            onclick: move |_| *DRAWER_COLLAPSED.write() = !collapsed,
            i { class: if collapsed { "fa-solid fa-angles-left" } else { "fa-solid fa-angles-right" } }
        }
    }
}

#[derive(Clone, Copy)]
pub struct DrawerGuard {
    dirty: Signal<bool>,
    pending: Signal<Option<Callback<()>>>,
}

impl DrawerGuard {
    pub fn confirm(&self, action: impl FnMut(()) + 'static) {
        let action = Callback::new(action);
        if *self.dirty.peek() {
            let mut pending = self.pending;
            pending.set(Some(action));
        } else {
            action.call(());
        }
    }

    pub fn switch(&self, mut target: impl Writable<Target = Option<String>> + 'static, value: Option<String>) {
        self.confirm(move |_| target.set(value.clone()));
    }
}

/// Call once at the panel root, and render `DiscardPrompt` inside it
pub fn provide_drawer_guard() -> DrawerGuard {
    use_context_provider(|| DrawerGuard {
        dirty: Signal::new(false),
        pending: Signal::new(None),
    })
}

pub fn use_drawer_guard() -> DrawerGuard {
    use_context()
}

#[component]
pub fn DiscardPrompt() -> Element {
    let guard = use_drawer_guard();
    let Some(action) = *guard.pending.read() else {
        return rsx! {};
    };
    let (mut dirty, mut pending) = (guard.dirty, guard.pending);
    rsx! {
        div { class: "modal-overlay",
            div { class: "modal-content discard-prompt",
                div { class: "modal-header", h3 { "Discard Unsaved Changes?" } }
                p { "The open item has edits that have not been saved. Discard them and continue?" }
                div { class: "modal-footer",
                    button { class: "btn btn-sm", onclick: move |_| pending.set(None), "Keep Editing" }
                    button {
                        class: "btn btn-danger btn-sm",
                        onclick: move |_| {
                            pending.set(None);
                            dirty.set(false);
                            action.call(());
                        },
                        "Discard"
                    }
                }
            }
        }
    }
}

/// `on_close` (none = no close button) runs through the guard
#[component]
pub fn EditorDrawer(
    title: String,
    dirty: bool,
    #[props(default)] on_close: Option<EventHandler<()>>,
    #[props(default = VNode::empty())] actions: Element,
    children: Element,
) -> Element {
    let guard = use_drawer_guard();
    let mut flag = guard.dirty;
    use_effect(use_reactive!(|dirty| flag.set(dirty)));
    use_effect(|| *DRAWER_COLLAPSED.write() = false);
    // Unmounted with edits (boss or tab switch): nothing is left to guard
    // (try_: the panel owning the flag may already be gone)
    use_drop(move || {
        if let Ok(mut w) = flag.try_write() {
            *w = false;
        }
    });
    let close = move || {
        if let Some(on_close) = on_close {
            guard.confirm(move |_| on_close.call(()));
        }
    };

    let collapsed = DRAWER_COLLAPSED();

    rsx! {
        aside {
            // Folded, the form stays mounted (hidden) so its edits survive
            class: if collapsed { "editor-drawer collapsed" } else { "editor-drawer" },
            if !collapsed {
                ResizeHandle { width: DRAWER_WIDTH.signal(), fallback: default_width() }
            }
            div { class: "editor-drawer-header",
                CollapseButton {}
                div { class: "editor-drawer-heading",
                    h3 { title: "{title}", onclick: move |_| if collapsed { *DRAWER_COLLAPSED.write() = false }, "{title}" }
                    if dirty {
                        span { class: "unsaved-indicator", title: "Unsaved changes" }
                    }
                    if !collapsed {
                        span { class: "editor-drawer-actions", {actions} }
                    }
                }
                if on_close.is_some() {
                    button {
                        class: "btn btn-xs btn-ghost editor-drawer-close",
                        title: "Close (Esc)",
                        "data-esc-close": true,
                        onclick: move |_| close(),
                        i { class: "fa-solid fa-xmark" }
                    }
                }
            }
            // `list-item-body` keeps the form input rules the inline forms had
            div { class: "editor-drawer-body list-item-body", {children} }
        }
    }
}

/// Holds the drawer's place so switching between lists does not resize the panel
#[component]
pub fn EmptyDrawer(hint: String) -> Element {
    let collapsed = DRAWER_COLLAPSED();
    rsx! {
        aside { class: if collapsed { "editor-drawer empty collapsed" } else { "editor-drawer empty" },
            if collapsed {
                div { class: "editor-drawer-header", CollapseButton {} }
            } else {
                ResizeHandle { width: DRAWER_WIDTH.signal(), fallback: default_width() }
                div { class: "empty-state-guidance",
                    i { class: "fa-solid fa-pen-to-square" }
                    p { class: "hint", "{hint}" }
                }
            }
        }
    }
}
