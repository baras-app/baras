use std::collections::HashSet;
use std::pin::pin;
use std::rc::Rc;

use baras_types::{
    BuildPicks, ContentBuilds, Discipline, EffectAlert, EffectBulkEdit, EffectContent, EffectKind, EffectList,
    InstanceKind, TalentTree,
};
use dioxus::html::geometry::ClientPoint;
use dioxus::prelude::*;
use futures_util::future::{join, join_all, select};
use gloo_timers::future::TimeoutFuture;

use crate::state::{EffectsEditorStateStoreExt, UiSessionStateStoreExt, use_config};

use super::def_list::{ColSort, ListHead, sort_by_column};
use super::effect_bulk::{BulkAction, BulkDialog, BulkMenu, PendingBulk, effects_text};
use super::effect_form::EffectEditForm;
use super::effect_import_modal::EffectImportPreviewModal;
use super::effect_kit::{KitBuild, KitHeader};
use super::effect_kit_content::KitContent;
use super::effect_overlay_menu::EffectOverlayMenu;
use super::effect_row::{self, EffectRow};
use super::encounter_editor::InlineNameCreator;
use super::talent_picker::{TalentPicker, fetch_icon};
use crate::api;
use crate::components::ProfileSync;
use crate::components::ability_icon::fetch_icon_url;
use crate::components::definition_problems::DefinitionProblems;
use crate::components::editor_common::{Origin, OriginFilter, origin_counts};
use crate::components::editor_drawer::{DiscardPrompt, layout_style, provide_drawer_guard};
use crate::components::editor_sort::{apply_rank, use_stable_rank};
use crate::components::mirror_names;
use crate::components::multi_select::MultiSelect;
use crate::components::segmented::Segmented;
use crate::components::toast::{ToastManager, ToastSeverity, use_toast};
use crate::types::{DefinitionProblem, DisplayTarget, EffectImportPreview, EffectListItem, EntityFilter, Trigger, Ui};

fn default_effect(name: String) -> EffectListItem {
    EffectListItem {
        id: String::new(),
        name,
        mirror_name: None,
        display_text: None,
        note: None,
        is_user_override: false,
        is_bundled: false,
        list: Default::default(),
        kind: Default::default(),
        is_duration_from_player: false,
        enabled: true,
        trigger: Trigger::EffectApplied {
            effects: vec![],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        conditions: vec![],
        comes_from: vec![],
        ignore_effect_removed: false,
        refresh_abilities: vec![],
        duration_secs: Some(15.0),
        is_aoe_refresh: false,
        aoe_refresh_immediate: false,
        is_refreshed_on_modify: false,
        single_instance_per_target: false,
        default_stacks: None,
        max_charges: None,
        color: Some([80, 200, 80, 255]),
        show_at_secs: 0.0,
        display_targets: vec![DisplayTarget::EffectsA],
        icon_ability_id: None,
        show_icon: true,
        display_source: false,
        show_target: false,
        track_uptime: false,
        track_uptime_after_first: false,
        stack_priority: false,
        show_countdown: true,
        show_single_stack: false,
        is_affected_by_alacrity: false,
        cooldown_ready_secs: 0.0,
        disciplines: vec![],
        source_disciplines: vec![],
        target_disciplines: vec![],
        ignore_refreshes: false,
        retrigger_lockout_secs: None,
        tracked_per: Default::default(),
        persist_past_death: false,
        track_outside_combat: true,
        content: Default::default(),
        on_apply_trigger_timer: None,
        on_expire_trigger_timer: None,
        is_alert: false,
        alerts: vec![],
        audio: Default::default(),
        modifiers: vec![],
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Main Panel
// ─────────────────────────────────────────────────────────────────────────────

const DRAFT_EFFECT_ID: &str = "__new_draft__";

const TABS: [(EffectList, &str); 4] = [
    (EffectList::Kit, "Class Kits"),
    (EffectList::General, "General"),
    (EffectList::Group, "Group and Enemies"),
    (EffectList::Custom, "Custom"),
];

/// "Imported 12: 10 in Class Kits, 2 in Custom"
fn imported_text(effects: &[EffectListItem], ids: &HashSet<String>) -> String {
    let count = |list| effects.iter().filter(|e| e.list == list && ids.contains(&e.id)).count();
    let lists: Vec<String> = (TABS.iter())
        .map(|(list, label)| (count(*list), label))
        .filter(|(n, _)| *n > 0)
        .map(|(n, label)| format!("{n} in {label}"))
        .collect();
    format!("Imported {}: {}", ids.len(), lists.join(", "))
}

fn is_listed(e: &EffectListItem, tab: EffectList, kit: &KitBuild) -> bool {
    e.list == tab && (tab != EffectList::Kit || kit.has_effect(e))
}

fn kit_row_icons(kit: &KitBuild, effects: &[EffectListItem]) -> HashSet<u64> {
    (effects.iter())
        .filter(|e| is_listed(e, EffectList::Kit, kit))
        .filter_map(|e| effect_row::row_icon(e, kit.is_republic))
        .collect()
}

/// Gives up on slow ones: they pop in later
async fn load_icons(rows: HashSet<u64>, header: Vec<String>) {
    let icons = join(
        join_all(rows.into_iter().map(fetch_icon_url)),
        join_all(header.iter().map(|icon| fetch_icon(icon))),
    );
    select(pin!(icons), TimeoutFuture::new(300)).await;
}

fn tab_label(list: EffectList) -> &'static str {
    TABS.iter().find(|(l, _)| *l == list).map_or("", |(_, label)| label)
}

/// Bundled + user override = edited built-in
pub(crate) fn effect_origin(is_draft: bool, is_bundled: bool, is_user_override: bool) -> Origin {
    if is_draft {
        Origin::New
    } else {
        Origin::of(is_bundled && !is_user_override, is_bundled && is_user_override)
    }
}

/// None = every user effect
async fn export_effects(toast: ToastManager, effect_ids: Option<&[String]>, default_name: &str, copy: bool) {
    let Some(toml) = toast.ok(api::export_effects_toml(effect_ids).await, "") else {
        return;
    };
    if copy {
        toast.done(api::copy_text(&toml).await, "Copied", "");
    } else if let Some(true) = toast.ok(api::save_export_file(default_name, &toml).await, "") {
        toast.done(Ok(()), "Exported", "");
    }
}

async fn preview_import(
    toast: ToastManager,
    content: String,
    mut content_slot: Signal<Option<String>>,
    mut preview_slot: Signal<Option<EffectImportPreview>>,
) {
    if let Some(preview) = toast.ok(api::preview_import_effects(&content).await, "") {
        content_slot.set(Some(content));
        preview_slot.set(Some(preview));
    }
}

/// Lowercase snake_case ("Force Shroud (Copy)" → force_shroud_copy)
pub(crate) fn slug_id(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

#[derive(Props, Clone, PartialEq)]
pub struct EffectEditorProps {
    pub state: Ui,
    /// Class Kits starts on it
    #[props(default)]
    pub player_discipline: Option<String>,
}

#[component]
pub fn EffectEditorPanel(props: EffectEditorProps) -> Element {
    mirror_names::ensure_loaded();
    let guard = provide_drawer_guard();
    let toast = use_toast();
    let mut effects = use_signal(Vec::<EffectListItem>::new);
    let mut loading = use_signal(|| true);
    let mut draft_effect = use_signal(|| None::<EffectListItem>);
    let mut import_preview = use_signal(|| None::<EffectImportPreview>);
    let mut import_toml_content = use_signal(|| None::<String>);

    let ee = props.state.effects_editor();
    let mut tab = ee.tab();
    let mut search_query = ee.search_query();
    let mut expanded_effect = ee.expanded_effect();
    let mut kit_discipline = ee.kit_discipline();
    let mut sort = use_signal(|| ColSort::None);
    let mut kind = use_signal(|| None::<EffectKind>);
    let mut content = use_signal(|| None::<EffectContent>);
    let mut origin = use_signal(|| None::<Origin>);
    let mut enabled = use_signal(|| None::<bool>);
    // Labels; empty = any overlay
    let mut on_overlay = use_signal(Vec::<String>::new);
    let mut clear_filters = move || {
        kind.set(None);
        content.set(None);
        origin.set(None);
        enabled.set(None);
        on_overlay.set(Vec::new());
    };
    let overlay_status = use_context::<ProfileSync>().status;
    let off_overlays = use_memo(move || {
        let on = overlay_status.enabled.read();
        let is_off = |t: &DisplayTarget| t.overlay().is_some_and(|o| !on.contains(o.config_key()));
        DisplayTarget::all().iter().copied().filter(is_off).collect::<Vec<_>>()
    });
    // (effect ID, where it was clicked)
    let mut overlay_menu = use_signal(|| None::<(String, ClientPoint)>);

    let mut problems = use_signal(Vec::<DefinitionProblem>::new);
    let reload = move || async move {
        if let Some(e) = toast.ok(api::get_effect_definitions().await, "") {
            effects.set(e);
        }
        problems.set(api::get_effect_problems().await);
    };
    use_future(move || async move {
        reload().await;
        loading.set(false);
    });

    // Restored open effect into view once, on first load; later picks must not move the list (peek: no subscription)
    use_effect(move || {
        if !loading()
            && let Some(effect_id) = expanded_effect.peek().clone()
        {
            spawn(async move {
                TimeoutFuture::new(100).await;
                if let Some(element) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id(&format!("effect-{effect_id}")))
                {
                    element.scroll_into_view();
                }
            });
        }
    });

    // ─── The build Class Kits is shown for ───────────────────────────────────
    let player = props.player_discipline.as_deref().and_then(Discipline::from_name);
    let wanted_discipline = use_memo(use_reactive!(|player| kit_discipline().or(player)));
    // Follows once everything of the wanted one is loaded, so the page changes in one step
    let mut shown_discipline = use_signal(|| None::<Discipline>);
    // (tree, saved builds) of one discipline
    let mut talents = use_signal(|| None::<(Rc<TalentTree>, ContentBuilds)>);
    // None = the build in use
    let mut picked_content = use_signal(|| None::<Option<InstanceKind>>);
    let mut picking = use_signal(|| false);
    let config = use_config().value;
    use_effect(move || {
        let Some(discipline) = wanted_discipline() else {
            shown_discipline.set(None);
            return;
        };
        spawn(async move {
            let tree = api::get_talent_tree(discipline).await.map(Rc::new);
            let builds = api::get_talent_picks(discipline).await;
            let played = || config.peek().last_profile_context.as_ref().map(|c| c.instance);
            let content = picked_content.peek().unwrap_or_else(played);
            let next = KitBuild::new(Some(discipline), tree.as_ref().map(|tree| (tree, builds.get(content))));
            // Not peeked across the await: the list can be written to meanwhile
            let rows = kit_row_icons(&next, &effects.peek());
            load_icons(rows, next.icons()).await;
            if *wanted_discipline.peek() == Some(discipline) {
                shown_discipline.set(Some(discipline));
                talents.set(tree.map(|tree| (tree, builds)));
            }
        });
    });
    // The content being played; without a build of its own the default one runs
    let in_use = use_memo(move || {
        let content = config.read().last_profile_context.as_ref()?.instance;
        let talents = talents.read();
        let (_, builds) = talents.as_ref()?;
        Some(builds.has_own(content).then_some(content))
    });
    let shown_content = use_memo(move || picked_content().or(in_use()).flatten());
    let kit = use_memo(move || {
        let talents = talents.read();
        let build = (talents.as_ref()).map(|(tree, builds)| (tree, builds.get(shown_content())));
        KitBuild::new(shown_discipline(), build)
    });

    let mut save_build = move |content: Option<InstanceKind>, picks: Option<BuildPicks>| {
        let Some(discipline) = shown_discipline() else { return };
        let Some((tree, before)) = talents.peek().clone() else {
            return;
        };
        let mut builds = before.clone();
        builds.set(content, picks.clone());
        // Zoning must not switch the build under an edit
        picked_content.set(Some(content));
        talents.set(Some((tree.clone(), builds)));
        spawn(async move {
            let saved = toast.ok(
                api::set_talent_picks(discipline, content, picks.as_ref()).await,
                "Failed to save",
            );
            if saved.is_none() && *shown_discipline.peek() == Some(discipline) {
                talents.set(Some((tree, before)));
            }
        });
    };

    let save_picks = move |picks: BuildPicks| save_build(*shown_content.peek(), Some(picks));

    // ─── The list ────────────────────────────────────────────────────────────
    // A–Z first (the backend order is arbitrary); a rename keeps its row in place
    let [imperial_rank, republic_rank] = [false, true]
        .map(|side| use_stable_rank(effects.read().iter().map(|e| (e.id.as_str(), e.name_for(side))), true));
    let tab_effects = use_memo(move || {
        let (tab, kit) = (tab(), kit.read());
        let mut list: Vec<EffectListItem> = (effects.read().iter())
            .filter(|e| is_listed(e, tab, &kit))
            .cloned()
            .collect();
        let rank = if kit.is_republic { republic_rank } else { imperial_rank };
        apply_rank(&mut list, &rank.read(), |e| &e.id);
        // Rotational cooldowns last: few players watch them
        let is_rotational =
            |e: &EffectListItem| e.kind == EffectKind::Cooldown && e.duration_secs.is_some_and(|s| s < 30.0);
        list.sort_by_key(|e| (e.kind, is_rotational(e)));
        list
    });
    // Only on opening the page: later picks keep the previous discipline up
    let kit_loading = tab() == EffectList::Kit && wanted_discipline().is_some() && shown_discipline().is_none();
    // Whoever casts a group effect has a build we do not know
    let row_kit = if tab() == EffectList::Group {
        kit().without_build()
    } else {
        kit()
    };
    let origin_of = |e: &EffectListItem| effect_origin(false, e.is_bundled, e.is_user_override);
    let origins = origin_counts(tab_effects.read().iter().map(origin_of));
    let query = search_query().trim().to_lowercase();
    let hit = |s: &str| s.to_lowercase().contains(&query);
    let is_match = |e: &EffectListItem| {
        query.is_empty()
            || [false, true].iter().any(|s| hit(e.name_for(*s)))
            || hit(&e.id)
            || e.display_text.as_deref().is_some_and(hit)
    };
    let mut shown_effects: Vec<EffectListItem> = (tab_effects.read().iter())
        .filter(|e| kind().is_none_or(|k| e.kind == k) && content().is_none_or(|c| e.content == c))
        .filter(|e| origin().is_none_or(|o| origin_of(e) == o))
        .filter(|e| enabled().is_none_or(|on| e.enabled == on))
        .filter(|e| on_overlay.read().is_empty() || effect_row::is_on_one_of(e, &on_overlay.read()))
        .filter(|e| is_match(e))
        .cloned()
        .collect();
    // (list, matches) of the other tabs, when the search has none here
    let found_in: Vec<(EffectList, usize)> = if query.is_empty() || tab_effects.read().iter().any(is_match) {
        Vec::new()
    } else {
        let (effects, kit) = (effects.read(), kit.read());
        (TABS.iter().filter(|(list, _)| *list != tab()))
            .map(|(list, _)| {
                (
                    *list,
                    effects
                        .iter()
                        .filter(|e| is_listed(e, *list, &kit) && is_match(e))
                        .count(),
                )
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    };
    let (cols, columns) = effect_row::columns(tab());
    sort_by_column(&mut shown_effects, sort(), |i, e| {
        effect_row::sort_text(columns[i], e, &row_kit)
    });
    let mut kinds: Vec<_> = (tab_effects.read().iter())
        .map(|e| (Some(e.kind), e.kind.plural()))
        .collect();
    kinds.dedup();
    kinds.insert(0, (None, "All"));
    let has_content = tab_effects.read().iter().any(|e| !e.content.is_all());
    let shown_draft = draft_effect().filter(|_| tab() == EffectList::Custom);

    let switch_tab = move |to: EffectList| {
        if to == *tab.peek() {
            return;
        }
        guard.confirm(move |_| {
            draft_effect.set(None);
            expanded_effect.set(None);
            sort.set(None);
            clear_filters();
            tab.set(to);
        });
    };

    // The list shows the switch at once; the saved state comes back if saving fails
    let on_switch = move |id: String, on: bool| {
        spawn(async move {
            if let Some(e) = effects.write().iter_mut().find(|e| e.id == id) {
                e.enabled = on;
            }
            let ids = std::slice::from_ref(&id);
            let edit = EffectBulkEdit {
                enabled: Some(on),
                ..Default::default()
            };
            if (toast.ok(api::edit_effects_in_bulk(ids, &edit).await, "Failed to save")).is_none() {
                reload().await;
            }
        });
    };

    let on_audio = move |id: String, on: bool| {
        spawn(async move {
            if let Some(e) = effects.write().iter_mut().find(|e| e.id == id) {
                e.audio.enabled = on;
            }
            let edit = EffectBulkEdit {
                audio: Some(on),
                ..Default::default()
            };
            toast.ok(
                api::edit_effects_in_bulk(std::slice::from_ref(&id), &edit).await,
                "Failed to save",
            );
            // Switching off can write down the sound it had
            reload().await;
        });
    };

    let on_overlays = move |id: String, targets: Vec<DisplayTarget>| {
        spawn(async move {
            let updated = effects.write().iter_mut().find(|e| e.id == id).map(|e| {
                e.display_targets = targets;
                e.clone()
            });
            let Some(updated) = updated else { return };
            toast.ok(api::update_effect_definition(&updated).await, "Failed to save");
            reload().await;
        });
    };

    let on_save = move |updated: EffectListItem| {
        spawn(async move {
            if toast
                .done(api::update_effect_definition(&updated).await, "Saved", "")
                .is_some()
            {
                // The saved values reach the list first, exactly as the form
                // holds them, so its draft reads as saved; only then the
                // refetch, whose changed origin flags the draft follows
                if let Some(e) = effects.write().iter_mut().find(|e| e.id == updated.id) {
                    *e = updated;
                }
                reload().await;
            }
        });
    };

    let mut on_delete = move |effect: EffectListItem| {
        expanded_effect.set(None);
        spawn(async move {
            let done = if effect.is_bundled {
                "Reset to Built-In"
            } else {
                "Deleted"
            };
            toast.done(api::delete_effect_definition(&effect.id).await, done, "");
            reload().await;
        });
    };

    // A copy opens as an unsaved draft, so its ID can be set before it is created
    let on_duplicate = move |effect: EffectListItem| {
        guard.confirm(move |_| {
            let mut copy = EffectListItem {
                id: String::new(),
                name: format!("{} (Copy)", effect.name),
                mirror_name: effect.mirror_name.as_ref().map(|name| format!("{name} (Copy)")),
                is_bundled: false,
                is_user_override: false,
                list: EffectList::Custom,
                is_duration_from_player: false,
                ..effect.clone()
            };
            // The player's own length holds in the copy too
            if effect.is_duration_from_player {
                copy.modifiers.retain(|m| m.trigger.is_some());
            }
            draft_effect.set(Some(copy));
            expanded_effect.set(Some(DRAFT_EFFECT_ID.to_string()));
            sort.set(None);
            clear_filters();
            tab.set(EffectList::Custom);
        });
    };

    let on_export_effect = move |effect: EffectListItem, copy: bool| {
        spawn(async move {
            export_effects(
                toast,
                Some(std::slice::from_ref(&effect.id)),
                &format!("{}.toml", effect.id),
                copy,
            )
            .await;
        });
    };

    let (shown_count, total) = (shown_effects.len(), tab_effects.read().len());
    let mut pending_bulk = use_signal(|| None::<PendingBulk>);
    let run_bulk = move |ids: Vec<String>, edit: EffectBulkEdit| {
        spawn(async move {
            let what = effects_text(ids.len());
            let done = match &edit {
                EffectBulkEdit { enabled: Some(on), .. } => {
                    format!("{} {what}", if *on { "Enabled" } else { "Disabled" })
                }
                EffectBulkEdit { audio: Some(on), .. } => {
                    format!("Audio {} for {what}", if *on { "on" } else { "off" })
                }
                _ => format!("Overlay set for {what}"),
            };
            if (toast.done(api::edit_effects_in_bulk(&ids, &edit).await, &done, "Failed to save")).is_some() {
                reload().await;
            }
        });
    };
    let shown_ids: Vec<String> = shown_effects.iter().map(|e| e.id.clone()).collect();
    // A blocked row keeps its switch
    let blocked: HashSet<String> = (shown_effects.iter())
        .filter(|e| tab() == EffectList::Kit && row_kit.is_blocked(e))
        .map(|e| e.id.clone())
        .collect();
    let on_bulk = move |action: BulkAction| {
        let can_change = |e: &EffectListItem| match action {
            BulkAction::Enabled(_) => !blocked.contains(&e.id),
            BulkAction::Audio(true) => e.alerts.iter().any(EffectAlert::is_audible),
            BulkAction::Overlays => !e.is_alert,
            BulkAction::Audio(false) | BulkAction::Export | BulkAction::ExportOwn => true,
        };
        let ids: Vec<String> = (shown_ids.iter())
            .filter(|id| effects.peek().iter().any(|e| e.id == **id && can_change(e)))
            .cloned()
            .collect();
        if ids.is_empty() && action != BulkAction::ExportOwn {
            let mut toast = toast;
            toast.show("None of these effects can be changed this way", ToastSeverity::Info);
            return;
        }
        match action {
            BulkAction::Audio(on) => run_bulk(
                ids,
                EffectBulkEdit {
                    audio: Some(on),
                    ..Default::default()
                },
            ),
            BulkAction::Enabled(_) | BulkAction::Overlays => {
                let list = tab_label(*tab.peek());
                pending_bulk.set(Some(PendingBulk {
                    action,
                    ids,
                    shown: shown_count,
                    total,
                    list,
                }));
            }
            BulkAction::Export => {
                spawn(async move { export_effects(toast, Some(&ids), "effects.toml", false).await });
            }
            BulkAction::ExportOwn => {
                spawn(async move { export_effects(toast, None, "effects_custom.toml", false).await });
            }
        }
    };

    // A new effect is a local draft until its first save
    let on_create = move |name: String| {
        guard.confirm(move |_| {
            clear_filters();
            draft_effect.set(Some(default_effect(name.clone())));
            expanded_effect.set(Some(DRAFT_EFFECT_ID.to_string()));
        });
    };

    let on_save_draft = move |mut effect: EffectListItem| {
        effect.id = slug_id(if effect.id.trim().is_empty() {
            &effect.name
        } else {
            &effect.id
        });
        spawn(async move {
            if let Some(created) = toast.done(api::create_effect_definition(&effect).await, "Created", "") {
                let created_id = created.id.clone();
                effects.write().push(created);
                draft_effect.set(None);
                expanded_effect.set(Some(created_id));
            }
        });
    };

    let mut on_cancel_draft = move |_: ()| {
        draft_effect.set(None);
        expanded_effect.set(None);
    };

    let open_effect = expanded_effect().and_then(|id| {
        if id == DRAFT_EFFECT_ID {
            draft_effect()
        } else {
            effects.read().iter().find(|e| e.id == id).cloned()
        }
    });

    let open_menu = overlay_menu().and_then(|(id, at)| {
        let effect = effects.read().iter().find(|e| e.id == id).cloned();
        effect.map(|e| (e, at))
    });

    rsx! {
        div { class: "editor-layout", style: layout_style(),
            DiscardPrompt {}
            div { class: "editor-main effect-editor-panel kit-panel",
                div { class: "data-tab-selector kit-tabs",
                    for (list, label) in TABS {
                        button {
                            class: if tab() == list { "data-tab active" } else { "data-tab" },
                            onclick: move |_| switch_tab(list),
                            "{label}"
                        }
                    }
                }

                DefinitionProblems { problems: problems() }

                if tab() == EffectList::Kit && !kit_loading {
                    KitHeader {
                        kit: kit(),
                        effects: tab_effects(),
                        // Back on the player's own, it follows them again
                        on_discipline: move |d| kit_discipline.set((Some(d) != player).then_some(d)),
                        on_change_talents: move |_| {
                            picked_content.set(Some(shown_content()));
                            picking.set(true);
                        },
                        on_pick: save_picks,
                        if kit.read().tree.is_some() && let Some((_, builds)) = talents() {
                            KitContent {
                                builds,
                                shown: shown_content(),
                                // Another discipline's builds are not running
                                in_use: in_use().filter(|_| shown_discipline().map(Discipline::imperial) == player.map(Discipline::imperial)),
                                on_show: move |content| picked_content.set(Some(content)),
                                on_drop: move |content| save_build(Some(content), None),
                            }
                        }
                    }
                }
                div { class: "history-toolbar effect-filter-bar",
                    input {
                        class: "search-input",
                        r#type: "text",
                        placeholder: "Search name or ID...",
                        value: "{search_query}",
                        oninput: move |e| search_query.set(e.value()),
                    }
                    if kinds.len() > 2 || kind().is_some() {
                        Segmented {
                            title: "Type of effect",
                            value: kind(),
                            options: kinds,
                            on_change: move |k| kind.set(k),
                        }
                    }
                    if has_content || content().is_some() {
                        Segmented {
                            title: "Effects set to one kind of content",
                            value: content(),
                            options: vec![(None, "All Content"), (Some(EffectContent::Pve), "PvE"), (Some(EffectContent::Pvp), "PvP")],
                            on_change: move |c| content.set(c),
                        }
                    }
                    if tab() != EffectList::Custom {
                        OriginFilter {
                            selected: origin(),
                            counts: origins,
                            kind: "effects",
                            custom: false,
                            on_pick: move |o| origin.set(o),
                        }
                    }
                    // Nothing lit = both, like the origins
                    Segmented {
                        title: "Effects switched on or off",
                        value: enabled(),
                        options: vec![(Some(true), "Enabled"), (Some(false), "Disabled")],
                        on_change: move |on| enabled.set(if enabled() == on { None } else { on }),
                    }
                    MultiSelect {
                        any_label: "All Overlays",
                        noun: "overlays",
                        title: "Overlays the effect is shown on",
                        entries: effect_row::overlay_entries(),
                        picked: on_overlay(),
                        on_change: move |picked| on_overlay.set(picked),
                    }
                    div { class: "kit-actions",
                        BulkMenu { count: shown_count, total, on_pick: on_bulk }
                        button {
                            class: "btn btn-sm",
                            title: "Import effects copied to the clipboard",
                            onclick: move |_| {
                                spawn(async move {
                                    let Some(content) = toast.ok(api::read_clipboard_text().await, "") else { return };
                                    preview_import(toast, content, import_toml_content, import_preview).await;
                                });
                            },
                            i { class: "fa-solid fa-paste" }
                            " Paste"
                        }
                        button {
                            class: "btn btn-sm",
                            onclick: move |_| {
                                spawn(async move {
                                    let Some(Some(content)) = toast.ok(api::read_import_file().await, "") else { return };
                                    preview_import(toast, content, import_toml_content, import_preview).await;
                                });
                            },
                            "Import"
                        }
                        if tab() == EffectList::Custom {
                            InlineNameCreator {
                                button_label: "+ New Effect",
                                placeholder: "Effect name...",
                                on_create: on_create,
                            }
                        }
                    }
                }

                if loading() || kit_loading {
                    div { class: "empty-state loading-late", "Loading effects…" }
                } else if shown_effects.is_empty() && shown_draft.is_none() {
                    if !found_in.is_empty() {
                        div { class: "empty-state",
                            p { "No effects match in {tab_label(tab())}" }
                            div { class: "effect-found-in",
                                for (list, n) in found_in {
                                    button { class: "btn btn-sm", onclick: move |_| switch_tab(list), "{n} in {tab_label(list)}" }
                                }
                            }
                        }
                    } else if !tab_effects.read().is_empty() {
                        div { class: "empty-state", "No effects match" }
                    } else if tab() == EffectList::Custom {
                        div { class: "empty-state-guidance",
                            div { class: "empty-state-icon",
                                i { class: "fa-solid fa-wand-magic-sparkles" }
                            }
                            p { "No effects defined yet" }
                            p { class: "hint", "Click \"+ New Effect\" above to create your first effect" }
                        }
                    } else {
                        div { class: "empty-state", "No effects in this list" }
                    }
                } else {
                    div { class: "def-table",
                        ListHead { cols, columns, sort }
                        div { class: "def-list",
                            if let Some(draft) = shown_draft {
                                {
                                    let is_open = expanded_effect().as_deref() == Some(DRAFT_EFFECT_ID);
                                    rsx! {
                                        EffectRow {
                                            key: "{DRAFT_EFFECT_ID}",
                                            effect: draft,
                                            tab: tab(),
                                            kit: row_kit.clone(),
                                            off: off_overlays(),
                                            is_open,
                                            is_draft: true,
                                            on_open: move |_| {
                                                guard.switch(expanded_effect, (!is_open).then(|| DRAFT_EFFECT_ID.to_string()));
                                            },
                                        }
                                    }
                                }
                            }
                            for effect in shown_effects {
                                {
                                    let id = effect.id.clone();
                                    let id_to_switch = effect.id.clone();
                                    let id_to_place = effect.id.clone();
                                    let id_to_hear = effect.id.clone();
                                    let is_open = expanded_effect().as_deref() == Some(id.as_str());
                                    rsx! {
                                        EffectRow {
                                            key: "{id}",
                                            effect,
                                            tab: tab(),
                                            kit: row_kit.clone(),
                                            off: off_overlays(),
                                            is_open,
                                            on_open: move |_| {
                                                guard.switch(expanded_effect, (!is_open).then(|| id.clone()));
                                            },
                                            on_switch: move |on| on_switch(id_to_switch.clone(), on),
                                            on_audio: move |on| on_audio(id_to_hear.clone(), on),
                                            on_overlays: move |at| overlay_menu.set(Some((id_to_place.clone(), at))),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // A loop over the one open effect: only a list item's key makes the next one a new form
                for effect in open_effect {
                    {
                        let is_draft = expanded_effect().as_deref() == Some(DRAFT_EFFECT_ID);
                        let key = if is_draft { format!("{DRAFT_EFFECT_ID}{}", effect.name) } else { effect.id.clone() };
                        let (for_delete, for_duplicate, for_export) = (effect.clone(), effect.clone(), effect.clone());
                        rsx! {
                            EffectEditForm {
                                key: "{key}",
                                effect,
                                is_draft,
                                kit: kit(),
                                on_save: move |e| if is_draft { on_save_draft(e) } else { on_save(e) },
                                on_delete: move |_| if is_draft { on_cancel_draft(()) } else { on_delete(for_delete.clone()) },
                                on_duplicate: move |_| on_duplicate(for_duplicate.clone()),
                                on_export: move |copy| on_export_effect(for_export.clone(), copy),
                                on_close: move |_| expanded_effect.set(None),
                            }
                        }
                    }
                }

                if let Some((effect, at)) = open_menu {
                    EffectOverlayMenu {
                        name: effect.name_for(kit.read().is_republic).to_string(),
                        targets: effect.display_targets.clone(),
                        at,
                        on_change: move |targets| on_overlays(effect.id.clone(), targets),
                        on_close: move |_| overlay_menu.set(None),
                    }
                }
                if let Some(pending) = pending_bulk() {
                    BulkDialog {
                        pending: pending.clone(),
                        on_confirm: move |edit| {
                            pending_bulk.set(None);
                            run_bulk(pending.ids.clone(), edit);
                        },
                        on_cancel: move |_| pending_bulk.set(None),
                    }
                }
                if picking() {
                    TalentPicker {
                        kit: kit(),
                        content: shown_content(),
                        effects: tab_effects(),
                        on_pick: save_picks,
                        on_close: move |_| picking.set(false),
                    }
                }
                if let Some(preview) = import_preview() {
                    EffectImportPreviewModal {
                        preview,
                        on_confirm: move |_| {
                            let content = import_toml_content().unwrap_or_default();
                            let previewed = import_preview.peek().clone().into_iter();
                            let ids: HashSet<String> = previewed
                                .flat_map(|p| p.effects_to_replace.into_iter().chain(p.effects_to_add))
                                .map(|e| e.id)
                                .collect();
                            import_preview.set(None);
                            import_toml_content.set(None);
                            spawn(async move {
                                if toast.ok(api::import_effects_toml(&content).await, "").is_none() {
                                    return;
                                }
                                reload().await;
                                let mut toast = toast;
                                toast.show(imported_text(&effects.peek(), &ids), ToastSeverity::Success);
                            });
                        },
                        on_cancel: move |_| {
                            import_preview.set(None);
                            import_toml_content.set(None);
                        },
                    }
                }
            }
        }
    }
}
