//! The Settings tab: one scrolling column of sections with a jump list beside
//! it. Every control saves as it changes. The config is read once when the page
//! opens and seeds each section's own state; state the rest of the app also
//! uses comes in as props.

use dioxus::prelude::*;

mod appearance;
mod archive_folder;
mod audio;
mod boss_timers;
mod game_environment;
mod general;
mod hotkeys;
mod log_cleanup;
mod log_folder;
mod name_recognition;
mod nav;
mod onedrive_note;
mod parsely;
mod replay_maps;
mod rows;
mod statistics;
mod streaming;

use appearance::AppearanceSection;
use audio::AudioSection;
use boss_timers::BossTimersSection;
use game_environment::GameEnvironmentSettings;
use general::GeneralSection;
use hotkeys::HotkeysSection;
use log_cleanup::CleanupRules;
use log_folder::LogFolderSection;
use name_recognition::NameRecognitionSection;
use nav::{JumpNav, PANE_ID, SECTIONS, active_section};
use parsely::ParselySettings;
use statistics::StatisticsSection;
use streaming::StreamingSection;

use crate::api;
use crate::types::{AppConfig, UiSessionState};

#[component]
pub(super) fn SettingsPage(
    ui_state: Signal<UiSessionState>,
    log_directory: Signal<String>,
    is_watching: Signal<bool>,
    european_number_format: Signal<bool>,
    /// Raid frame OCR name recognition is on (always false on macOS)
    ocr_enabled: Signal<bool>,
    parsely_guilds: Signal<Vec<String>>,
    parsely_selected_guild: Signal<Option<String>>,
) -> Element {
    // Snapshot the sections seed their controls from; never written after load
    let mut config = use_signal(AppConfig::default);
    // Nothing renders until the stored values are in, so controls never flash their defaults
    let mut loaded = use_signal(|| false);
    use_future(move || async move {
        if let Some(cfg) = api::get_config().await {
            config.set(cfg);
        }
        loaded.set(true);
    });
    let mut active = use_signal(|| SECTIONS[0].0);

    if !loaded() {
        return rsx! { section { class: "settings-page app-settings" } };
    }

    rsx! {
        section { class: "settings-page app-settings",
            div { class: "settings-header",
                h3 { "Settings" }
            }
            div { class: "app-settings-body",
                JumpNav { active }
                div {
                    id: PANE_ID,
                    class: "app-settings-pane",
                    onscroll: move |_| {
                        if let Some(id) = active_section() && id != active() {
                            active.set(id);
                        }
                    },
                    div { class: "app-settings-col",
                        LogFolderSection { config, log_directory, is_watching }
                        GameEnvironmentSettings {}
                        GeneralSection { config, ui_state, european_number_format }
                        AppearanceSection {}
                        HotkeysSection { config, ocr_enabled }
                        AudioSection { config }
                        BossTimersSection {}
                        StatisticsSection { config, ui_state }
                        div { "data-tip": "log-rules", CleanupRules {} }
                        ParselySettings { config, guilds: parsely_guilds, selected_guild: parsely_selected_guild }
                        StreamingSection { config }
                        NameRecognitionSection { config, ocr_enabled }
                    }
                    // Lets the last, short sections scroll up to the top of the pane
                    div { class: "app-settings-tail" }
                }
            }
        }
    }
}
