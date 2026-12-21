use dioxus::prelude::*;

use crate::state::Config;

use super::super::helpers::is_macos;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::components::NumberInput;
use crate::types::AppConfig;

#[component]
pub(super) fn NameRecognitionSection(config: Signal<AppConfig>) -> Element {
    let ocr_enabled = config.read().ocr_enabled;
    let mut save_images = use_signal(|| config.read().ocr_debug_dump);
    let mut keep = use_signal(|| config.read().ocr_debug_max_dumps);

    rsx! {
        SettingsGroup { id: "set-ocr", title: "Name Recognition",
            if is_macos() {
                SettingRow { label: "Read Names From Raid Frames", hint: "Not supported on macOS.", dim: true }
            } else {
                SwitchRow {
                    label: "Read Names From Raid Frames",
                    hint: "Fills the raid frames overlay with your group",
                    checked: ocr_enabled,
                    on_change: move |on: bool| {
                        Config::save("settings", move |cfg| cfg.ocr_enabled = on);
                    },
                }
                if ocr_enabled {
                    SwitchRow {
                        label: "Save Detection Images",
                        hint: "Saved to baras/ocr-debug, for reporting misread names",
                        checked: save_images(),
                        on_change: move |on: bool| {
                            save_images.set(on);
                            Config::save("settings", move |cfg| cfg.ocr_debug_dump = on);
                        },
                    }
                    SettingRow { label: "Images to Keep", hint: "Oldest are removed first", dim: !save_images(),
                        NumberInput {
                            value: keep() as f64,
                            min: 1.0,
                            max: 1000.0,
                            disabled: !save_images(),
                            on_change: move |v: f64| {
                                let count = v as u32;
                                keep.set(count);
                                Config::save("settings", move |cfg| cfg.ocr_debug_max_dumps = count);
                            },
                        }
                    }
                }
            }
        }
    }
}
