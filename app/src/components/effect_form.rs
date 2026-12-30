use baras_types::preview::{OverlayPreviewRequest, PreviewTarget};
use dioxus::prelude::*;

use super::effect_alerts::{AlertsCard, preview_sound, preview_text, with_heard_sounds};
use super::effect_conditions::ConditionsCard;
use super::effect_editor::effect_origin;
use super::effect_form_sections::{ActiveForCard, BasicsCard, DefinitionCard, DurationCard};
use super::effect_form_trigger::{RefreshCard, TriggerCard};
use super::effect_kit::KitBuild;
use super::effect_trigger::effect_icon_id;
use crate::components::editor_common::{ItemActions, PreviewButton, use_item_draft};
use crate::components::editor_drawer::EditorDrawer;
use crate::components::mirror_names::on_side;
use crate::types::{DisplayTarget, EffectListItem};

#[component]
pub(crate) fn EffectEditForm(
    effect: EffectListItem,
    #[props(default = false)] is_draft: bool,
    kit: KitBuild,
    on_save: EventHandler<EffectListItem>,
    on_delete: EventHandler<()>,
    on_duplicate: EventHandler<()>,
    #[props(default)] on_export: EventHandler<bool>,
    on_close: EventHandler<()>,
) -> Element {
    let effect = with_heard_sounds(effect);
    let (mut draft, edited) = use_item_draft(effect.clone());

    // The row's switch and the bulk actions save straight to the stored effect: follow
    // them, or the next Save here would write the draft's stale values back
    let (row_enabled, row_audio) = (effect.enabled, effect.audio.enabled);
    use_effect(use_reactive!(|(row_enabled, row_audio)| {
        if draft.peek().enabled != row_enabled || draft.peek().audio.enabled != row_audio {
            let mut d = draft.write();
            d.enabled = row_enabled;
            d.audio.enabled = row_audio;
        }
    }));
    // On its own: a flipped switch must not drop overlays picked here but not saved yet
    let row_targets = effect.display_targets.clone();
    use_effect(use_reactive!(|row_targets| {
        if draft.peek().display_targets != row_targets {
            draft.write().display_targets = row_targets;
        }
    }));

    let has_changes = use_memo(move || is_draft || edited());

    let tracked = !draft.read().is_alert;
    // A changed length of a built-in is the player's own once saved
    let is_own_duration =
        effect.is_bundled && (effect.is_duration_from_player || draft.read().duration_secs != effect.duration_secs);
    let is_republic = kit.is_republic;
    let name = effect.name_for(is_republic);
    let body = rsx! {
        div { class: "list-item-body effect-edit-form",
            BasicsCard { draft, is_republic }
            AlertsCard { draft, is_republic, kit: kit.clone() }
            details { class: "kit-advanced", open: is_draft,
                summary { class: "collapsible-summary", "Advanced" }
                div { class: "edit-grid form-grid-2",
                    div { class: "edit-grid-left",
                        if tracked {
                            DurationCard { draft, kit: kit.clone(), is_own_duration }
                        }
                        ActiveForCard { draft, kit: kit.clone() }
                        DefinitionCard { draft, is_draft, effect_id: effect.id.clone() }
                    }
                    div { class: "edit-grid-right",
                        TriggerCard { draft }
                        ConditionsCard { draft, kit: kit.clone() }
                        if tracked {
                            RefreshCard { draft }
                        }
                        super::modifier_editor::ModifierListEditor {
                            modifiers: draft().modifiers.clone(),
                            kit: kit.clone(),
                            on_change: move |new_mods: Vec<baras_types::EffectModifier>| draft.write().modifiers = new_mods,
                        }
                    }
                }
            }
        }
    };

    rsx! {
        EditorDrawer {
            title: if name.is_empty() { "New effect".to_string() } else { name.to_string() },
            dirty: has_changes(),
            on_close: on_close,
            actions: rsx! {
                ItemActions {
                    has_changes: has_changes(),
                    origin: effect_origin(is_draft, effect.is_bundled, effect.is_user_override),
                    on_save: move |_| {
                        on_save.call(draft());
                    },
                    on_delete: move |_| on_delete.call(()),
                    on_duplicate: (!is_draft).then_some(on_duplicate),
                    menu: (!is_draft && effect.is_user_override).then(|| rsx! {
                        button { class: "nav-menu-item", onclick: move |_| on_export.call(false),
                            i { class: "fa-solid fa-file-export" }
                            "Export"
                        }
                        button { class: "nav-menu-item", onclick: move |_| on_export.call(true),
                            i { class: "fa-solid fa-copy" }
                            "Copy"
                        }
                    }),
                    PreviewButton {
                        request: preview_request(&draft(), is_republic),
                    }
                }
            },
            {body}
        }
    }
}

fn preview_request(effect: &EffectListItem, is_republic: bool) -> OverlayPreviewRequest {
    let mut targets = Vec::new();
    if !effect.is_alert {
        targets.extend(effect.display_targets.iter().filter_map(|t| match t {
            DisplayTarget::RaidFrames => Some(PreviewTarget::RaidFrames),
            DisplayTarget::EffectsA => Some(PreviewTarget::EffectsA),
            DisplayTarget::EffectsB => Some(PreviewTarget::EffectsB),
            DisplayTarget::EffectsC => Some(PreviewTarget::EffectsC),
            DisplayTarget::Cooldowns => Some(PreviewTarget::Cooldowns),
            DisplayTarget::CooldownsB => Some(PreviewTarget::CooldownsB),
            DisplayTarget::DotTracker => Some(PreviewTarget::DotTracker),
            DisplayTarget::BossHealth => Some(PreviewTarget::BossHealth),
            DisplayTarget::EffectsOverlay | DisplayTarget::None => None,
        }));
    }
    let name = effect.name_for(is_republic);
    let (alert_text, alert_timing) = preview_text(effect, name);
    if alert_text.is_some() {
        targets.push(PreviewTarget::Alerts);
    }
    OverlayPreviewRequest {
        text: effect.display_text.clone().unwrap_or_else(|| name.to_string()),
        alert_text,
        alert_timing,
        duration_secs: effect.duration_secs.unwrap_or(0.0),
        color: effect.color.unwrap_or([128, 128, 128, 255]),
        icon_ability_id: effect_icon_id(effect.icon_ability_id, &effect.trigger).map(|id| on_side(id, is_republic)),
        show_icon: effect.show_icon,
        display_source: effect.display_source,
        show_target: effect.show_target,
        show_single_stack: effect.show_single_stack,
        show_countdown: effect.show_countdown,
        stack_priority: effect.stack_priority,
        stacks: Some(effect.default_stacks.unwrap_or(1)),
        targets,
        audio: preview_sound(effect),
    }
}
