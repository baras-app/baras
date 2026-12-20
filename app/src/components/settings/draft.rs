//! The panel's working copy of `OverlaySettings`.

use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

use crate::api;
use crate::types::{OverlayAppearanceConfig, OverlaySettings, OverlayStepPatch};

/// Draft of the overlay settings being edited. Edits mark the draft dirty and
/// schedule a debounced live preview; Save in the panel footer persists them.
/// Copyable so every tab component takes it as a plain prop.
#[derive(Clone, Copy, PartialEq)]
pub struct SettingsDraft {
    settings: Signal<OverlaySettings>,
    has_changes: Signal<bool>,
    status: Signal<String>,
    /// Debounce token: each edit bumps it and only the latest preview fires
    preview_request_id: Signal<u32>,
}

pub fn use_settings_draft(settings: Signal<OverlaySettings>) -> SettingsDraft {
    let mut pending_steps = use_context::<Signal<Vec<OverlayStepPatch>>>();
    let draft = SettingsDraft {
        #[allow(clippy::redundant_closure)]
        settings: use_signal(|| settings()),
        has_changes: use_signal(|| false),
        status: use_signal(String::new),
        preview_request_id: use_signal(|| 0),
    };
    // Follow the persisted settings one way: any save, profile load (header,
    // panel or role auto-switch) or late config load resets the draft. Overlay
    // step buttons patch it instead, keeping unsaved edits. The first run only
    // drops patches left from before the page opened: `settings` already has them.
    // Hook state, not a local: `use_effect` swaps in a fresh closure every render
    let mut mounted = use_hook(|| CopyValue::new(false));
    use_effect(move || {
        let latest = settings();
        let has_steps = !pending_steps.peek().is_empty();
        if has_steps && *mounted.peek() {
            for patch in pending_steps.write().drain(..) {
                draft.patch(&patch);
            }
        } else {
            if has_steps {
                pending_steps.write().clear();
            }
            draft.replace(latest);
        }
        mounted.set(true);
    });
    draft
}

impl SettingsDraft {
    pub fn current(&self) -> OverlaySettings {
        (self.settings)()
    }

    pub fn has_changes(&self) -> bool {
        (self.has_changes)()
    }

    pub fn status(&self) -> String {
        (self.status)()
    }

    pub fn set_status(&self, msg: impl Into<String>) {
        let mut status = self.status;
        status.set(msg.into());
    }

    /// Apply an edit: dirty the draft and preview it on the overlays after 300ms of quiet
    pub fn update(&self, new_settings: OverlaySettings) {
        let (mut settings, mut has_changes, mut request_id) =
            (self.settings, self.has_changes, self.preview_request_id);
        settings.set(new_settings);
        has_changes.set(true);
        self.set_status("");

        let id = request_id() + 1;
        request_id.set(id);
        spawn(async move {
            TimeoutFuture::new(300).await;
            if request_id() == id {
                // Read at fire time: a step patch may have landed since the edit
                let latest = settings.peek().clone();
                api::preview_overlay_settings(&latest).await;
            }
        });
    }

    /// Change the draft in place: `draft.edit(|s| s.animations = v)`
    pub fn edit(&self, f: impl FnOnce(&mut OverlaySettings)) {
        let mut s = self.current();
        f(&mut s);
        self.update(s);
    }

    /// Replace the draft with persisted settings, dropping any pending preview
    /// so a stale edit can't land on the newly loaded settings
    pub fn replace(&self, settings: OverlaySettings) {
        let (mut current, mut has_changes, mut request_id) = (self.settings, self.has_changes, self.preview_request_id);
        current.set(settings);
        has_changes.set(false);
        *request_id.write() += 1;
    }

    /// Apply an overlay step button's change without dirtying the draft or previewing
    pub fn patch(&self, patch: &OverlayStepPatch) {
        let mut settings = self.settings;
        patch.apply(&mut settings.write());
    }

    /// Take window positions saved by the backend (overlays dragged) without
    /// dirtying the draft: saves never write positions from it
    pub fn sync_positions(&self, from: OverlaySettings) {
        let mut settings = self.settings;
        settings.write().positions = from.positions;
    }

    /// Unmount cleanup (leaving the Overlays page): stop any pending preview;
    /// true when unsaved edits were previewed and need reverting. try_: the
    /// panel's signals may already be torn down
    pub fn abandon(&self) -> bool {
        let mut request_id = self.preview_request_id;
        if let Ok(mut id) = request_id.try_write() {
            *id += 1;
        }
        self.has_changes.try_peek().is_ok_and(|c| *c)
    }
}

/// Appearance for an overlay key, falling back to its bundled default
pub fn appearance_for(settings: &OverlaySettings, key: &str) -> OverlayAppearanceConfig {
    settings
        .appearances
        .get(key)
        .cloned()
        .or_else(|| settings.default_appearances.get(key).cloned())
        .unwrap_or_default()
}

/// Edit an overlay's appearance, seeding it from its default on first change
pub fn edit_appearance(draft: SettingsDraft, key: &str, f: impl FnOnce(&mut OverlayAppearanceConfig)) {
    draft.edit(|s| {
        let default = s.default_appearances.get(key).cloned().unwrap_or_default();
        f(s.appearances.entry(key.to_string()).or_insert(default));
    });
}

/// Holds a profile switch while the draft has unsaved edits. Owned by the app,
/// since the header switches profiles too; the panel keeps `dirty` in step and
/// answers the prompt
#[derive(Clone, Copy, PartialEq)]
pub struct ProfileSwitchGuard {
    dirty: Signal<bool>,
    pending: Signal<Option<Callback<()>>>,
}

pub fn use_profile_switch_guard() -> ProfileSwitchGuard {
    ProfileSwitchGuard {
        dirty: use_signal(|| false),
        pending: use_signal(|| None),
    }
}

impl ProfileSwitchGuard {
    /// Run `switch` now, or once the prompt saves or discards the draft
    pub fn confirm(&self, switch: impl FnMut(()) + 'static) {
        let switch = Callback::new(switch);
        if *self.dirty.peek() {
            let mut pending = self.pending;
            pending.set(Some(switch));
        } else {
            switch.call(());
        }
    }

    pub fn is_pending(&self) -> bool {
        self.pending.read().is_some()
    }

    /// The prompt's answer: the held switch, to run unless canceled
    pub fn take(&self) -> Option<Callback<()>> {
        let mut pending = self.pending;
        pending.take()
    }

    pub fn set_dirty(&self, dirty: bool) {
        let mut flag = self.dirty;
        if let Ok(mut w) = flag.try_write() {
            *w = dirty;
        }
    }
}
