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

use crate::state::{Config, use_config};
use crate::types::Ui;

#[component]
pub(super) fn SettingsPage(ui_state: Ui, is_watching: Signal<bool>) -> Element {
    // Sections seed their controls from it; nothing renders before the first load, so controls never flash defaults
    let Config { value: config, loaded } = use_config();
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
                        LogFolderSection { config, is_watching }
                        GeneralSection { config, ui_state }
                        AppearanceSection {}
                        HotkeysSection { config }
                        AudioSection { config }
                        BossTimersSection {}
                        StatisticsSection { config, ui_state }
                        div { "data-tip": "log-rules", CleanupRules {} }
                        ParselySettings { config }
                        StreamingSection { config }
                        NameRecognitionSection { config }
                        GameEnvironmentSettings {}
                    }
                    // Lets the last, short sections scroll up to the top of the pane
                    div { class: "app-settings-tail" }
                }
            }
        }
    }
}
