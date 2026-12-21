use dioxus::prelude::*;

use crate::components::encounter_editor::import_preview::{ChangeRow, ImportErrors};
use crate::components::modal::Modal;
use crate::types::{EffectImportDiff, EffectImportPreview};

fn names(effects: &[EffectImportDiff]) -> Vec<String> {
    effects.iter().map(|e| e.name.clone()).collect()
}

#[component]
pub(crate) fn EffectImportPreviewModal(
    preview: EffectImportPreview,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let has_errors = !preview.errors.is_empty();
    let unchanged = preview.effects_unchanged;
    let nothing = preview.effects_to_replace.is_empty() && preview.effects_to_add.is_empty();

    rsx! {
        Modal {
            title: "Import Effect Definitions",
            class: "import-preview",
            on_close: move |_| on_cancel.call(()),
            if has_errors {
                ImportErrors { errors: preview.errors.clone() }
            }

            div { class: "import-body",
                section { class: "import-boss",
                    if !preview.effects_to_replace.is_empty() {
                        ChangeRow { kind: "replace", item_type: "effect", names: names(&preview.effects_to_replace) }
                    }
                    if !preview.effects_to_add.is_empty() {
                        ChangeRow { kind: "add", item_type: "effect", names: names(&preview.effects_to_add) }
                    }
                    if nothing {
                        div { class: "import-summary", "No new or changed effects" }
                    }
                    if unchanged > 0 {
                        div { class: "import-summary", "{unchanged} unchanged" }
                    }
                }
            }

            div { class: "modal-footer",
                button { class: "btn", onclick: move |_| on_cancel.call(()), "Cancel" }
                button { class: "btn btn-success", disabled: has_errors || nothing, onclick: move |_| on_confirm.call(()), "Import" }
            }
        }
    }
}
