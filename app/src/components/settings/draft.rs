use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

use crate::api;
use crate::types::{OverlayAppearanceConfig, OverlaySettings, OverlayStepPatch};

/// Edits dirty the draft and schedule a debounced live preview; Save in the footer persists them
#[derive(Clone, Copy, PartialEq)]
pub struct SettingsDraft {
    settings: Signal<OverlaySettings>,
    saved: Signal<OverlaySettings>,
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
        saved: settings,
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

    pub fn with_saved<R>(&self, f: impl FnOnce(&OverlaySettings) -> R) -> R {
        f(&self.saved.peek())
    }

    /// Previews on the overlays after 300ms of quiet; back at the saved settings, ends the preview
    pub fn update(&self, mut new_settings: OverlaySettings) {
        let (mut settings, mut has_changes, mut request_id) =
            (self.settings, self.has_changes, self.preview_request_id);
        let changed = {
            let saved = self.saved.peek();
            // `edit_appearance` seeds an entry on first touch
            new_settings.appearances.retain(|key, a| {
                saved.appearances.contains_key(key) || *a != OverlayAppearanceConfig::default_for_type(key)
            });
            !new_settings.same_style(&saved)
        };
        settings.set(new_settings);
        has_changes.set(changed);
        self.set_status("");

        // `patch` gets here inside an effect: reading would subscribe it to every edit
        let id = *request_id.peek() + 1;
        request_id.set(id);
        if !changed {
            spawn(async move {
                api::refresh_overlay_settings().await;
            });
            return;
        }
        spawn(async move {
            TimeoutFuture::new(300).await;
            if request_id() == id {
                // Read at fire time: a step patch may have landed since the edit
                let latest = settings.peek().clone();
                api::preview_overlay_settings(&latest).await;
            }
        });
    }

    pub fn edit(&self, f: impl FnOnce(&mut OverlaySettings)) {
        let mut s = self.current();
        f(&mut s);
        self.update(s);
    }

    /// Drops any pending preview so a stale edit can't land on the newly loaded settings
    pub fn replace(&self, settings: OverlaySettings) {
        let (mut current, mut has_changes, mut request_id) = (self.settings, self.has_changes, self.preview_request_id);
        current.set(settings);
        has_changes.set(false);
        *request_id.write() += 1;
    }

    /// For a patch the saved settings already have: doesn't dirty the draft or preview
    pub fn patch(&self, patch: &OverlayStepPatch) {
        let mut settings = self.settings;
        patch.apply(&mut settings.write());
        if *self.has_changes.peek() && settings.peek().same_style(&self.saved.peek()) {
            let latest = settings.peek().clone();
            self.update(latest);
        }
    }

    /// Stops any pending preview; true when previewed edits need reverting (try_: signals may be torn down)
    pub fn abandon(&self) -> bool {
        let mut request_id = self.preview_request_id;
        if let Ok(mut id) = request_id.try_write() {
            *id += 1;
        }
        self.has_changes.try_peek().is_ok_and(|c| *c)
    }
}

pub fn appearance_for(settings: &OverlaySettings, key: &str) -> OverlayAppearanceConfig {
    settings
        .appearances
        .get(key)
        .cloned()
        .unwrap_or_else(|| OverlayAppearanceConfig::default_for_type(key))
}

/// Seeds it from its default on first change
pub fn edit_appearance(draft: SettingsDraft, key: &str, f: impl FnOnce(&mut OverlayAppearanceConfig)) {
    draft.edit(|s| {
        let a = s.appearances.entry(key.to_string());
        f(a.or_insert_with(|| OverlayAppearanceConfig::default_for_type(key)));
    });
}

/// Owned by the app, since the header switches profiles too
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
    pub fn confirm(&self, switch: impl FnMut(()) + 'static) {
        let switch = Callback::new(switch);
        if *self.dirty.peek() {
            let mut pending = self.pending;
            pending.set(Some(switch));
        } else {
            switch.call(());
        }
    }

    pub fn is_dirty(&self) -> bool {
        *self.dirty.peek()
    }

    pub fn is_pending(&self) -> bool {
        self.pending.read().is_some()
    }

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
