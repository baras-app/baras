use dioxus::prelude::*;

use crate::api;
use crate::components::{ToastManager, ToastSeverity};
use crate::types::AppConfig;

/// The UI's copy of the backend config. Edits go to the backend, and `config-changed` brings
/// back what was stored, whoever made the edit.
#[derive(Clone, Copy)]
pub struct Config {
    pub value: Signal<AppConfig>,
    /// The first read from the backend has finished (successfully or not)
    pub loaded: Signal<bool>,
}

pub fn use_config_provider() -> Config {
    use_context_provider(|| Config {
        value: Signal::new_in_scope(AppConfig::default(), ScopeId::ROOT),
        loaded: Signal::new_in_scope(false, ScopeId::ROOT),
    })
}

pub fn use_config() -> Config {
    use_context()
}

impl Config {
    pub async fn load(mut self) -> Option<AppConfig> {
        let config = api::get_config().await;
        if let Some(c) = &config {
            self.value.set(c.clone());
        }
        self.loaded.set(true);
        config
    }

    /// For event handlers: saves in the background, and a failure is the only feedback. The edit
    /// applies to the backend's current config, so a stale copy here can't undo other edits.
    pub fn save(what: &'static str, change: impl FnOnce(&mut AppConfig) + 'static) {
        let mut toast = consume_context::<ToastManager>();
        spawn(async move {
            if let Err(err) = api::patch_config(change).await {
                toast.show(format!("Failed to save {what}: {err}"), ToastSeverity::Normal);
            }
        });
    }
}

/// The number format setting; re-renders only when it changes, not on every config save
pub fn use_european() -> bool {
    let config = use_config().value;
    use_memo(move || config.read().european_number_format)()
}

/// Difficulty picks (lockout matrix, clears). All-off can only come from an old first-run default; the picks never allow it
pub fn shown_tiers(tiers: [bool; 3]) -> [bool; 3] {
    if tiers.iter().any(|on| *on) { tiers } else { [true; 3] }
}
