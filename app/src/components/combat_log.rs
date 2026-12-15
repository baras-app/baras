//! Combat Log panel with virtual scrolling for the data explorer.
//!
//! Displays a virtualized table of combat events with filtering capabilities.

use dioxus::prelude::*;
use wasm_bindgen::{JsCast, prelude::*};

use crate::api::{
    self, CombatLogFilters, CombatLogFindMatch, CombatLogRow, CombatLogSortColumn, GroupedEntityNames, NpcSpawn,
    SortDirection, TimeRange,
};
use crate::components::PlayerName;
use crate::components::ability_icon::AbilityIcon;
use crate::components::id_menu::CopyIdItem;
use crate::components::mirror_names::{display_id, display_name};
use crate::components::multi_select::{MultiSelect, plain_entries};
use crate::types::CombatLogSessionState;
use baras_types::{LogEventCategory, formatting};

/// Row height in pixels for virtual scrolling calculations.
const ROW_HEIGHT: f64 = 24.0;
/// Number of rows to render beyond the visible viewport (buffer).
const OVERSCAN: usize = 10;
/// Page size for data fetching.
const PAGE_SIZE: u64 = 200;

// Effect type IDs for mapping to readable names
const EFFECT_TYPE_APPLYEFFECT: i64 = 836045448945477;
const EFFECT_TYPE_REMOVEEFFECT: i64 = 836045448945478;
const EFFECT_TYPE_EVENT: i64 = 836045448945472;
const EFFECT_TYPE_SPEND: i64 = 836045448945473;
const EFFECT_TYPE_RESTORE: i64 = 836045448945476;
const EFFECT_TYPE_MODIFYCHARGES: i64 = 836045448953666;

// Effect IDs for mapping
const EFFECT_DAMAGE: i64 = 836045448945501;
const EFFECT_HEAL: i64 = 836045448945500;
const EFFECT_ABILITYACTIVATE: i64 = 836045448945479;
const EFFECT_ABILITYDEACTIVATE: i64 = 836045448945480;
const EFFECT_ABILITYINTERRUPT: i64 = 836045448945482;
const EFFECT_DEATH: i64 = 836045448945493;
const EFFECT_REVIVED: i64 = 836045448945494;

/// Rows whose effect is a real buff or debuff, not the event kind (damage and
/// heal lines are ApplyEffect too)
fn is_buff_effect(r: &CombatLogRow) -> bool {
    matches!(
        r.effect_type_id,
        EFFECT_TYPE_APPLYEFFECT | EFFECT_TYPE_REMOVEEFFECT | EFFECT_TYPE_MODIFYCHARGES
    ) && !matches!(r.effect_id, EFFECT_DAMAGE | EFFECT_HEAL)
}

// Defense type IDs
const DEFENSE_SHIELD: i64 = 836045448945509;
const DEFENSE_IMMUNE: i64 = 836045448945506;
const DEFENSE_DEFLECT: i64 = 836045448945508;
const DEFENSE_PARRY: i64 = 836045448945503;
const DEFENSE_DODGE: i64 = 836045448945505;
const DEFENSE_MISS: i64 = 836045448945502;
const DEFENSE_RESIST: i64 = 836045448945507;
const DEFENSE_COVER: i64 = 836045448945510;
const DEFENSE_ABSORBED: i64 = 836045448945511;
const DEFENSE_REFLECTED: i64 = 836045448953649;

#[derive(Props, Clone, PartialEq)]
pub struct CombatLogProps {
    pub encounter_idx: Option<u32>,
    pub time_range: TimeRange,
    /// Optional initial target filter (e.g., player name from death tracker)
    #[props(default)]
    pub initial_target: Option<String>,
    /// Persisted state signal (survives tab switches, includes show_ids!)
    pub state: Signal<CombatLogSessionState>,
    /// Optional callback to update the parent's time range (e.g. from context menu)
    #[props(default)]
    pub on_range_change: Option<EventHandler<TimeRange>>,
    /// Called each time a page load for the current filters has finished
    #[props(default)]
    pub on_ready: Option<EventHandler<()>>,
    /// European number format (swaps `.` and `,`)
    #[props(default)]
    pub european: bool,
}

/// Format time as M:SS.dd relative to combat start, negative before the pull
fn format_time_relative(secs: f32) -> String {
    let sign = if secs < 0.0 { "-" } else { "" };
    let secs = secs.abs();
    let mins = (secs / 60.0) as u32;
    let s = secs % 60.0;
    format!("{sign}{mins}:{s:05.2}")
}

/// Format raw timestamp as HH:MM:SS.mmm (from log file)
fn format_time_absolute(timestamp_ms: i64) -> String {
    // Convert milliseconds to time components
    let total_secs = timestamp_ms / 1000;
    let millis = (timestamp_ms % 1000) as u32;
    let secs = (total_secs % 60) as u32;
    let mins = ((total_secs / 60) % 60) as u32;
    let hours = ((total_secs / 3600) % 24) as u32;
    crate::display::clock(
        crate::display::clock_12h(),
        hours,
        mins,
        &format!(":{secs:02}.{millis:03}"),
    )
}

/// Get readable event type from effect_type_id and effect_id.
fn readable_event_type(row: &CombatLogRow) -> &str {
    match row.effect_type_id {
        EFFECT_TYPE_APPLYEFFECT => match row.effect_id {
            EFFECT_DAMAGE => "Damage",
            EFFECT_HEAL => "Healing",
            _ => "Effect Gained",
        },
        EFFECT_TYPE_REMOVEEFFECT => "Effect Lost",
        EFFECT_TYPE_EVENT => match row.effect_id {
            EFFECT_ABILITYACTIVATE => "Activation",
            EFFECT_ABILITYDEACTIVATE => "Deactivation",
            EFFECT_ABILITYINTERRUPT => "Interrupt",
            EFFECT_DEATH => "Death",
            EFFECT_REVIVED => "Revive",
            _ => "Event",
        },
        EFFECT_TYPE_SPEND => "Spend",
        EFFECT_TYPE_RESTORE => "Restore",
        EFFECT_TYPE_MODIFYCHARGES => "Modify Charges",
        _ => &row.effect_type,
    }
}

/// Name a Source/Target filter refers to: `id:N` resolves to its spawn's name so the
/// main dropdown keeps showing the NPC while the spawn picker narrows it.
fn filter_base_name(filter: &Option<String>, spawns: &[NpcSpawn]) -> Option<String> {
    let f = filter.as_deref()?;
    match f.strip_prefix("id:").and_then(|v| v.parse::<i64>().ok()) {
        Some(id) => spawns.iter().find(|s| s.id == id).map(|s| s.name.clone()),
        None => Some(f.to_string()),
    }
}

fn format_mmss(secs: f32) -> String {
    format!("@{}:{:02}", (secs as i32) / 60, (secs as i32) % 60)
}

/// Second-level dropdown that appears only when the filter names an NPC with several
/// spawns: "All spawns" (the name) or one instance (`id:N`).
#[component]
fn SpawnPicker(filter: Signal<Option<String>>, spawns: Vec<NpcSpawn>) -> Element {
    let Some(name) = filter_base_name(&filter.read(), &spawns) else {
        return rsx! {};
    };
    let mine: Vec<&NpcSpawn> = spawns.iter().filter(|s| s.name == name).collect();
    if mine.is_empty() {
        return rsx! {};
    }
    let current = filter.read().clone().unwrap_or_default();
    rsx! {
        select {
            class: "log-filter-select spawn-picker",
            title: "Spawn of {name}",
            value: "{current}",
            onchange: move |e| filter.set(Some(e.value())),
            option { value: "{name}", "All Spawns ({mine.len()})" }
            for sp in mine.iter() {
                option { value: "id:{sp.id}", "{format_mmss(sp.first_hit_secs)}" }
            }
        }
    }
}

/// Dropdown value that pins an entity: `id:N` when that NPC has several spawns
/// (so the dropdown has a matching option), otherwise its name.
fn entity_filter_value(name: &str, id: i64, spawns: &[NpcSpawn]) -> String {
    if spawns.iter().any(|s| s.id == id) {
        format!("id:{id}")
    } else {
        name.to_string()
    }
}

/// Format entity HP + coordinates for the hover tooltip; empty when unavailable.
fn entity_tooltip(
    hp: i32,
    max_hp: i32,
    x: Option<f32>,
    y: Option<f32>,
    z: Option<f32>,
    facing: Option<f32>,
    instance_id: i64,
) -> String {
    let mut parts = Vec::with_capacity(3);
    if instance_id != 0 {
        parts.push(format!("id: {instance_id}"));
    }
    if max_hp > 0 {
        let pct = hp as f32 / max_hp as f32 * 100.0;
        parts.push(format!("hp: {hp} / {max_hp} ({pct:.1}%)"));
    }
    if let (Some(x), Some(y), Some(z), Some(f)) = (x, y, z, facing) {
        parts.push(format!("x: {x:.2}, y: {y:.2}, z: {z:.2}, facing: {f:.2}"));
    }
    parts.join("\n")
}

/// Get readable defense/mitigation type.
fn readable_defense_type(id: i64) -> &'static str {
    match id {
        DEFENSE_SHIELD => "shield",
        DEFENSE_IMMUNE => "immune",
        DEFENSE_DEFLECT => "deflect",
        DEFENSE_PARRY => "parry",
        DEFENSE_DODGE => "dodge",
        DEFENSE_MISS => "miss",
        DEFENSE_RESIST => "resist",
        DEFENSE_COVER => "cover",
        DEFENSE_ABSORBED => "absorbed",
        DEFENSE_REFLECTED => "reflected",
        _ => "",
    }
}

/// Get CSS class for row based on content.
fn row_class(row: &CombatLogRow, highlighted_row_idx: Option<u64>) -> String {
    let mut classes = vec!["log-row"];

    // Row background tint based on effect type
    if row.effect_id == EFFECT_DAMAGE {
        classes.push("log-damage-row");
    } else if row.effect_id == EFFECT_HEAL {
        classes.push("log-heal-row");
    }

    // Value color classes
    if row.value > 0 {
        if row.effect_id == EFFECT_DAMAGE {
            classes.push("log-damage");
        } else if row.effect_id == EFFECT_HEAL {
            classes.push("log-heal");
        }
    }

    // Critical hit
    if row.is_crit {
        classes.push("log-crit");
    }

    // Highlighted row (Find feature)
    if highlighted_row_idx == Some(row.row_idx) {
        classes.push("log-row-highlighted");
    }

    classes.join(" ")
}

/// Get CSS class for event type text.
fn event_type_class(row: &CombatLogRow) -> &'static str {
    match row.effect_type_id {
        EFFECT_TYPE_APPLYEFFECT => {
            if row.effect_id == EFFECT_DAMAGE {
                "log-type-damage"
            } else {
                "log-apply"
            }
        }
        EFFECT_TYPE_REMOVEEFFECT => "log-remove",
        EFFECT_TYPE_EVENT => "log-event",
        _ => "",
    }
}

#[component]
pub fn CombatLog(props: CombatLogProps) -> Element {
    let eu = props.european;
    let format_number = move |n: i32| formatting::format_thousands_eu(&formatting::format_thousands(n), eu);

    // Mirror props into signals for reactivity
    let mut time_range_signal = use_signal(|| props.time_range);
    let mut encounter_idx_signal = use_signal(|| props.encounter_idx);

    // Update signals when props change (runs on every render with new props)
    if *time_range_signal.read() != props.time_range {
        time_range_signal.set(props.time_range);
    }
    if *encounter_idx_signal.read() != props.encounter_idx {
        encounter_idx_signal.set(props.encounter_idx);
    }

    // Determine whether to restore saved state:
    // - Filters (source/target, event toggles) persist across encounters
    // - Scroll position, search text only restore on same-encounter revisit (e.g. tab switch)
    // - Skip all restore if initial_target override is set (death tracker click)
    let mut state = props.state;
    let should_restore_filters = props.initial_target.is_none();
    let should_restore_position = props.initial_target.is_none() && state.peek().encounter_idx == props.encounter_idx;

    // Filter state - restore from saved state (persists across encounters)
    let mut source_filter = use_signal(|| {
        if should_restore_filters {
            state.peek().source_filter.clone()
        } else {
            None
        }
    });
    let mut target_filter = use_signal(|| {
        if let Some(ref target) = props.initial_target {
            Some(target.clone())
        } else if should_restore_filters {
            state.peek().target_filter.clone()
        } else {
            None
        }
    });
    // Search text persists across encounters (like source/target filters)
    let mut search_text = use_signal(|| {
        if should_restore_filters {
            state.peek().search_text.clone()
        } else {
            String::new()
        }
    });

    // Event type filter checkboxes (persist across encounters)
    // Event categories shown; empty = all
    let mut event_categories = use_signal(|| {
        if should_restore_filters {
            state.peek().event_categories.clone()
        } else {
            Vec::new()
        }
    });

    // Show IDs toggle - NOW PERSISTED!
    let mut show_ids = use_signal(|| {
        if should_restore_filters {
            state.peek().show_ids
        } else {
            true
        }
    });

    // Time format toggle: false = M:SS.dd (relative), true = total seconds
    let mut show_absolute_time = use_signal(|| false);

    // Sort state (persisted across tab switches)
    let mut log_sort_column = use_signal(|| state.peek().sort_column);
    let mut log_sort_direction = use_signal(|| state.peek().sort_direction);

    // Find feature - searches all data via backend query
    let mut find_text = use_signal(String::new);
    let mut find_debounce = use_signal(String::new);
    // Stores find match results with position and row_idx
    let mut find_matches = use_signal(Vec::<CombatLogFindMatch>::new);
    let mut find_current_idx = use_signal(|| 0usize);
    let mut highlighted_row = use_signal(|| None::<u64>);

    // Context menu state for right-click "Set as range start/end"
    let mut context_menu_pos = use_signal(|| None::<(f64, f64)>);
    let mut context_menu_time = use_signal(|| 0.0f32);
    // Row under the cursor when the menu opened (for the entity filter items)
    let mut context_menu_row = use_signal(|| None::<CombatLogRow>);
    // Capture selection text at right-click time (before menu click clears it)
    let mut context_menu_selection = use_signal(String::new);

    // Data state
    let mut rows = use_signal(Vec::<CombatLogRow>::new);
    let mut total_count = use_signal(|| 0u64);
    let mut count_loaded = use_signal(|| false);
    let mut source_names = use_signal(GroupedEntityNames::default);
    let mut target_names = use_signal(GroupedEntityNames::default);

    // Virtual scroll state - only restore on same-encounter revisit
    let mut scroll_top = use_signal(|| {
        if should_restore_position {
            state.peek().scroll_offset
        } else {
            0.0
        }
    });

    // Track whether we need to restore DOM scroll position after first data load
    let mut needs_scroll_restore = use_signal(|| should_restore_position && state.peek().scroll_offset > 0.0);

    // Column widths for resizable columns (in pixels); defaults are sized for
    // 16px text and scale with the root font size
    let scale = use_hook(|| crate::utils::rem_px() / 16.0);
    let mut col_time = use_signal(|| 70.0 * scale);
    let mut col_source = use_signal(|| 110.0 * scale);
    let mut col_type = use_signal(|| 90.0 * scale);
    let mut col_target = use_signal(|| 110.0 * scale);
    let mut col_ability = use_signal(|| 200.0 * scale);
    let mut col_effect = use_signal(|| 200.0 * scale);
    let mut col_value = use_signal(|| 70.0 * scale);
    let mut col_abs = use_signal(|| 70.0 * scale);
    let mut col_over = use_signal(|| 70.0 * scale);
    let mut col_mit = use_signal(|| 60.0 * scale);
    let mut col_dmg_type = use_signal(|| 65.0 * scale);
    let mut col_threat = use_signal(|| 70.0 * scale);

    // Column resize dragging state
    let mut resizing_col = use_signal(|| None::<usize>);
    let mut resize_start_x = use_signal(|| 0.0f64);
    let mut resize_start_width = use_signal(|| 0.0f64);
    // JS function refs held for cleanup on unmount
    let mut resize_move_fn = use_signal(|| None::<js_sys::Function>);
    let mut resize_up_fn = use_signal(|| None::<js_sys::Function>);
    let mut container_height = use_signal(|| 500.0f64);
    let mut loaded_offset = use_signal(|| 0u64);

    // Debounced search
    let mut search_debounce = use_signal(String::new);

    // Track previous encounter to detect changes (for resetting state on encounter switch)
    let mut prev_encounter_idx = use_signal(|| props.encounter_idx);

    // Reset transient UI state when encounter changes (not on initial mount)
    // Preserves source/target filters and event type toggles across encounters
    use_effect(move || {
        let current = *encounter_idx_signal.read();
        let prev = *prev_encounter_idx.peek();

        if current != prev {
            prev_encounter_idx.set(current);

            // Reset scroll position (search text persists across encounters)
            scroll_top.set(0.0);
            loaded_offset.set(0);

            // Preserve source/target filters and event type toggles across encounters
            // so users can track the same entities across pulls

            // Clear data to trigger fresh load
            rows.set(vec![]);

            // Reset find feature state
            find_text.set(String::new());
            find_debounce.set(String::new());
            find_matches.set(vec![]);
            find_current_idx.set(0);
            highlighted_row.set(None);

            // Reset DOM scroll position
            if let Some(window) = web_sys::window()
                && let Some(doc) = window.document()
                && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
            {
                elem.set_scroll_top(0);
            }
        }
    });

    // Load source/target names when encounter changes
    use_effect(move || {
        let idx = *encounter_idx_signal.read();
        spawn(async move {
            let (sources, targets) =
                futures_util::future::join(api::query_source_names(idx), api::query_target_names(idx)).await;
            if let Some(sources) = sources {
                source_names.set(sources);
            }
            if let Some(targets) = targets {
                target_names.set(targets);
            }
        });
    });

    // Event filter for queries: None = every category
    let build_event_filters = move || -> Option<CombatLogFilters> {
        let categories = event_categories.read().clone();
        (!categories.is_empty()).then_some(CombatLogFilters { categories })
    };

    // Load data when filters, time range, sort, or encounter change
    let on_ready = props.on_ready;
    // Encounter the painted rows belong to; keys them so a new fight's fade in
    let mut rows_encounter = use_signal(|| props.encounter_idx);
    use_effect(move || {
        let idx = *encounter_idx_signal.read();
        let tr = *time_range_signal.read();
        let source = source_filter.read().clone();
        let target = target_filter.read().clone();
        let search = search_debounce.read().clone();
        let search_opt = if search.is_empty() { None } else { Some(search) };
        let event_filters = build_event_filters();
        let sort_col = *log_sort_column.read();
        let sort_dir = *log_sort_direction.read();

        // Calculate load offset based on current scroll position
        let current_scroll = *scroll_top.peek();
        let load_offset = ((current_scroll / ROW_HEIGHT) as u64).saturating_sub(OVERSCAN as u64);
        loaded_offset.set(load_offset);

        spawn(async move {
            let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                None
            } else {
                Some(&tr)
            };

            // Count and first page are independent, so they are requested together
            let (count, data) = futures_util::future::join(
                api::query_combat_log_count(
                    idx,
                    source.as_deref(),
                    target.as_deref(),
                    search_opt.as_deref(),
                    tr_opt,
                    event_filters.as_ref(),
                ),
                api::query_combat_log(
                    idx,
                    load_offset,
                    PAGE_SIZE,
                    source.as_deref(),
                    target.as_deref(),
                    search_opt.as_deref(),
                    tr_opt,
                    event_filters.as_ref(),
                    sort_col,
                    sort_dir,
                ),
            )
            .await;
            if let Some(count) = count {
                total_count.set(count);
                count_loaded.set(true);
            }
            if let Some(data) = data {
                rows.set(data);
                rows_encounter.set(idx);
            }
            if let Some(on_ready) = on_ready {
                on_ready.call(());
            }
        });
    });

    // Restore DOM scroll position after initial data load (when navigating back to same encounter)
    use_effect(move || {
        let rows_loaded = !rows.read().is_empty();
        let needs_restore = *needs_scroll_restore.peek();

        if rows_loaded && needs_restore {
            needs_scroll_restore.set(false);
            let saved_scroll = *scroll_top.peek();

            if let Some(window) = web_sys::window()
                && let Some(doc) = window.document()
                && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
            {
                elem.set_scroll_top(saved_scroll as i32);
            }
        }
    });

    // Debounce search input
    use_effect({
        move || {
            let text = search_text.read().clone();
            spawn(async move {
                gloo_timers::future::TimeoutFuture::new(300).await;
                if *search_text.read() == text {
                    search_debounce.set(text);
                }
            });
        }
    });

    // Debounce find input
    use_effect({
        move || {
            let text = find_text.read().clone();
            spawn(async move {
                gloo_timers::future::TimeoutFuture::new(300).await;
                if *find_text.read() == text {
                    find_debounce.set(text);
                }
            });
        }
    });

    // Find feature: query backend for all matches when find text changes
    use_effect(move || {
        let find = find_debounce.read().clone();
        let idx = *encounter_idx_signal.read();
        let tr = *time_range_signal.read();
        let source = source_filter.read().clone();
        let target = target_filter.read().clone();
        let search = search_debounce.read().clone();
        let search_opt = if search.is_empty() { None } else { Some(search) };
        let event_filters = build_event_filters();
        let sort_col = *log_sort_column.read();
        let sort_dir = *log_sort_direction.read();

        if find.is_empty() {
            find_matches.set(vec![]);
            find_current_idx.set(0);
            highlighted_row.set(None);
            return;
        }

        spawn(async move {
            let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                None
            } else {
                Some(&tr)
            };

            if let Some(matches) = api::query_combat_log_find(
                idx,
                &find,
                source.as_deref(),
                target.as_deref(),
                search_opt.as_deref(),
                tr_opt,
                event_filters.as_ref(),
                sort_col,
                sort_dir,
            )
            .await
            {
                find_current_idx.set(0);
                if let Some(first_match) = matches.first() {
                    highlighted_row.set(Some(first_match.row_idx));
                    // Scroll to center the first match in viewport
                    if let Some(window) = web_sys::window()
                        && let Some(doc) = window.document()
                        && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
                        && let Some(html_elem) = elem.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let container_h = html_elem.client_height() as f64;
                        let scroll_y = (first_match.pos as f64 * ROW_HEIGHT) - (container_h / 2.0) + (ROW_HEIGHT / 2.0);
                        elem.set_scroll_top(scroll_y.max(0.0) as i32);
                    }
                } else {
                    highlighted_row.set(None);
                }
                find_matches.set(matches);
            }
        });
    });

    // Continuously sync state back to parent - this ensures all state persists
    // Using .read() on all values creates subscriptions so this runs on ANY change
    use_effect(move || {
        let scroll = *scroll_top.read();
        let source = source_filter.read().clone();
        let target = target_filter.read().clone();
        let search = search_text.read().clone();
        let categories = event_categories.read().clone();
        let ids = *show_ids.read();
        let sort_col = *log_sort_column.read();
        let sort_dir = *log_sort_direction.read();

        if let Ok(mut s) = state.try_write() {
            *s = CombatLogSessionState {
                encounter_idx: *encounter_idx_signal.peek(),
                source_filter: source,
                target_filter: target,
                search_text: search,
                event_categories: categories,
                show_ids: ids,
                scroll_offset: scroll,
                sort_column: sort_col,
                sort_direction: sort_dir,
            };
        }
    });

    // Calculate virtual scroll window (for rendering)
    let total = *total_count.read() as usize;
    let scroll = *scroll_top.read();
    let height = *container_height.read();

    let total_height = total as f64 * ROW_HEIGHT;
    let start_idx = ((scroll / ROW_HEIGHT) as usize).saturating_sub(OVERSCAN);
    let visible_count = ((height / ROW_HEIGHT) as usize) + OVERSCAN * 2;
    let end_idx = (start_idx + visible_count).min(total);

    // Load more data when scrolling beyond current buffer
    use_effect(move || {
        let idx = *encounter_idx_signal.read();
        let total = *total_count.read() as usize;
        let scroll = *scroll_top.read();
        let height = *container_height.read();

        let start_idx = ((scroll / ROW_HEIGHT) as usize).saturating_sub(OVERSCAN);
        let visible_count = ((height / ROW_HEIGHT) as usize) + OVERSCAN * 2;
        let end_idx = (start_idx + visible_count).min(total);

        let offset = *loaded_offset.read() as usize;
        let rows_len = rows.read().len();
        let need_load = start_idx < offset || end_idx > offset + rows_len;

        if need_load && rows_len > 0 {
            let tr = *time_range_signal.read();
            let source = source_filter.read().clone();
            let target = target_filter.read().clone();
            let search = search_debounce.read().clone();
            let new_offset = start_idx.saturating_sub(OVERSCAN) as u64;
            let event_filters = build_event_filters();
            let sort_col = *log_sort_column.peek();
            let sort_dir = *log_sort_direction.peek();

            spawn(async move {
                let search_opt = if search.is_empty() { None } else { Some(search) };
                let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                    None
                } else {
                    Some(&tr)
                };

                if let Some(data) = api::query_combat_log(
                    idx,
                    new_offset,
                    PAGE_SIZE,
                    source.as_deref(),
                    target.as_deref(),
                    search_opt.as_deref(),
                    tr_opt,
                    event_filters.as_ref(),
                    sort_col,
                    sort_dir,
                )
                .await
                {
                    loaded_offset.set(new_offset);
                    rows.set(data);
                }
            });
        }
    });

    // Slice visible rows from loaded data (with bounds safety)
    let current_rows = rows.read();
    let offset = *loaded_offset.read() as usize;
    let visible_rows: Vec<CombatLogRow> = if !current_rows.is_empty() {
        let rel_start = start_idx.saturating_sub(offset).min(current_rows.len());
        let rel_end = end_idx.saturating_sub(offset).min(current_rows.len());
        if rel_start < rel_end {
            current_rows[rel_start..rel_end].to_vec()
        } else {
            vec![]
        }
    } else {
        vec![]
    };

    let sources_grouped = source_names.read().clone();
    let targets_grouped = target_names.read().clone();
    let filters_active = source_filter.read().is_some()
        || target_filter.read().is_some()
        || !search_text.read().is_empty()
        || !event_categories.read().is_empty();
    let show_ids_val = *show_ids.read();
    let absolute_time = *show_absolute_time.read();
    let highlighted_row_idx = *highlighted_row.read();
    // Step to the next/previous Find match, wrapping, and center it in the viewport
    let mut find_step = move |forward: bool| {
        let matches_vec = find_matches.read().clone();
        if matches_vec.is_empty() {
            return;
        }
        let current = *find_current_idx.read();
        let idx = if forward {
            (current + 1) % matches_vec.len()
        } else {
            current.checked_sub(1).unwrap_or(matches_vec.len() - 1)
        };
        let m = &matches_vec[idx];
        find_current_idx.set(idx);
        highlighted_row.set(Some(m.row_idx));

        if let Some(window) = web_sys::window()
            && let Some(doc) = window.document()
            && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
            && let Some(html_elem) = elem.dyn_ref::<web_sys::HtmlElement>()
        {
            let container_h = html_elem.client_height() as f64;
            let scroll_y = (m.pos as f64 * ROW_HEIGHT) - (container_h / 2.0) + (ROW_HEIGHT / 2.0);
            elem.set_scroll_top(scroll_y.max(0.0) as i32);
        }
    };

    let find_match_count = find_matches.read().len();
    let active_sort_col = *log_sort_column.read();
    let active_sort_dir = *log_sort_direction.read();

    // Sort indicator for column headers
    let sort_indicator = |col: CombatLogSortColumn| -> &'static str {
        if active_sort_col == col {
            match active_sort_dir {
                SortDirection::Asc => " \u{25B2}",
                SortDirection::Desc => " \u{25BC}",
            }
        } else {
            ""
        }
    };
    let sort_ind_time = sort_indicator(CombatLogSortColumn::Time);
    let sort_ind_source = sort_indicator(CombatLogSortColumn::Source);
    let sort_ind_type = sort_indicator(CombatLogSortColumn::Type);
    let sort_ind_target = sort_indicator(CombatLogSortColumn::Target);
    let sort_ind_ability = sort_indicator(CombatLogSortColumn::Ability);
    let sort_ind_effect = sort_indicator(CombatLogSortColumn::Effect);
    let sort_ind_value = sort_indicator(CombatLogSortColumn::Value);
    let sort_ind_abs = sort_indicator(CombatLogSortColumn::Absorbed);
    let sort_ind_over = sort_indicator(CombatLogSortColumn::Overheal);
    let sort_ind_threat = sort_indicator(CombatLogSortColumn::Threat);

    // Click handler for sortable column headers
    let mut on_sort_click = move |col: CombatLogSortColumn| {
        if *log_sort_column.peek() == col {
            let toggled = log_sort_direction.peek().toggle();
            log_sort_direction.set(toggled);
        } else {
            log_sort_column.set(col);
            log_sort_direction.set(SortDirection::Desc);
        }
        // Reset scroll and find state on sort change
        scroll_top.set(0.0);
        loaded_offset.set(0);
        find_matches.set(vec![]);
        find_current_idx.set(0);
        highlighted_row.set(None);
        if let Some(window) = web_sys::window()
            && let Some(doc) = window.document()
            && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
        {
            elem.set_scroll_top(0);
        }
    };
    let find_idx = *find_current_idx.read();

    // Document-level mouse listeners for column resizing — prevents the resize
    // from stopping when the cursor leaves the header area during fast drags.
    use_effect(move || {
        let Some(window) = web_sys::window() else { return };
        let Some(document) = window.document() else { return };

        let on_mousemove = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            let Ok(col_guard) = resizing_col.try_read() else { return };
            let Some(col_idx) = *col_guard else { return };
            drop(col_guard);

            let start_x = *resize_start_x.peek();
            let start_w = *resize_start_width.peek();
            let new_width = (start_w + e.client_x() as f64 - start_x).max(40.0);
            match col_idx {
                0 => col_time.set(new_width),
                1 => col_source.set(new_width),
                2 => col_type.set(new_width),
                3 => col_target.set(new_width),
                4 => col_ability.set(new_width),
                5 => col_effect.set(new_width),
                6 => col_value.set(new_width),
                7 => col_abs.set(new_width),
                8 => col_over.set(new_width),
                9 => col_mit.set(new_width),
                10 => col_dmg_type.set(new_width),
                11 => col_threat.set(new_width),
                _ => {}
            }
        });

        let on_mouseup = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |_e: web_sys::MouseEvent| {
            let Ok(col_guard) = resizing_col.try_read() else { return };
            if col_guard.is_none() {
                return;
            };
            drop(col_guard);
            let _ = resizing_col.try_write().map(|mut w| *w = None);
            let _ = js_sys::eval("document.body.style.cursor=''");
        });

        let move_func = on_mousemove.as_ref().unchecked_ref::<js_sys::Function>().clone();
        let up_func = on_mouseup.as_ref().unchecked_ref::<js_sys::Function>().clone();
        let _ = document.add_event_listener_with_callback("mousemove", &move_func);
        let _ = document.add_event_listener_with_callback("mouseup", &up_func);
        resize_move_fn.set(Some(move_func));
        resize_up_fn.set(Some(up_func));

        on_mousemove.forget();
        on_mouseup.forget();
    });

    use_drop(move || {
        if let Some(window) = web_sys::window()
            && let Some(document) = window.document()
        {
            if let Some(f) = resize_move_fn.peek().as_ref() {
                let _ = document.remove_event_listener_with_callback("mousemove", f);
            }
            if let Some(f) = resize_up_fn.peek().as_ref() {
                let _ = document.remove_event_listener_with_callback("mouseup", f);
            }
        }
    });

    rsx! {
        div { class: "combat-log-panel",
            // Filter bar
            div { class: "log-filters",
                // Filters: wrap to their own line before squeezing
                div { class: "log-filter-group",
                    // Source filter
                    select {
                        class: "log-filter-select",
                        value: filter_base_name(&source_filter.read(), &sources_grouped.npc_spawns).unwrap_or_default(),
                        onchange: move |e| {
                            let val = e.value();
                            source_filter.set(if val.is_empty() { None } else { Some(val) });
                        },
                        option { value: "", "All Sources" }
                        if !sources_grouped.friendly.is_empty() {
                            optgroup { label: "Friendly",
                                option { value: "__ALL_FRIENDLY__", "All Friendly" }
                                for name in sources_grouped.friendly.iter().filter(|n| !n.is_empty()) {
                                    option { value: "{name}", "{name}" }
                                }
                            }
                        }
                        if !sources_grouped.npcs.is_empty() {
                            optgroup { label: "NPCs",
                                option { value: "__ALL_NPCS__", "All NPCs" }
                                for name in sources_grouped.npcs.iter().filter(|n| !n.is_empty()) {
                                    option { value: "{name}", "{name}" }
                                }
                            }
                        }
                    }
                    SpawnPicker { filter: source_filter, spawns: sources_grouped.npc_spawns.clone() }

                    // Target filter
                    select {
                        class: "log-filter-select",
                        value: filter_base_name(&target_filter.read(), &targets_grouped.npc_spawns).unwrap_or_default(),
                        onchange: move |e| {
                            let val = e.value();
                            target_filter.set(if val.is_empty() { None } else { Some(val) });
                        },
                        option { value: "", "All Targets" }
                        if !targets_grouped.friendly.is_empty() {
                            optgroup { label: "Friendly",
                                option { value: "__ALL_FRIENDLY__", "All Friendly" }
                                for name in targets_grouped.friendly.iter().filter(|n| !n.is_empty()) {
                                    option { value: "{name}", "{name}" }
                                }
                            }
                        }
                        if !targets_grouped.npcs.is_empty() {
                            optgroup { label: "NPCs",
                                option { value: "__ALL_NPCS__", "All NPCs" }
                                for name in targets_grouped.npcs.iter().filter(|n| !n.is_empty()) {
                                    option { value: "{name}", "{name}" }
                                }
                            }
                        }
                    }
                    SpawnPicker { filter: target_filter, spawns: targets_grouped.npc_spawns.clone() }

                    // Event type filter: nothing picked = every type
                    MultiSelect {
                        any_label: "All Events",
                        noun: "event types",
                        entries: plain_entries(&LogEventCategory::ALL.map(|c| c.label().to_string())),
                        picked: event_categories.read().iter().map(|c| c.label().to_string()).collect::<Vec<_>>(),
                        on_change: move |picked: Vec<String>| {
                            event_categories.set(
                                LogEventCategory::ALL.into_iter().filter(|c| picked.iter().any(|p| p == c.label())).collect(),
                            );
                        },
                    }

                    // Search input (filter)
                    input {
                        class: "log-search",
                        "data-tip": "combat-log-filter",
                        r#type: "text",
                        placeholder: "Filter by name, ability, or effect...",
                        title: "Matches source/target names, abilities, effects, and IDs.\nCombine with AND, OR, NOT and (parentheses).\nid:N pins an exact instance ID; src_id:N / tgt_id:N limit it to source or target.",
                        value: "{search_text}",
                        oninput: move |e| search_text.set(e.value()),
                    }

                    // Clear all filters button: muted until something diverges from the defaults
                    button {
                        class: if filters_active { "log-clear-filters active" } else { "log-clear-filters" },
                        r#type: "button",
                        title: "Reset all filters to defaults (X)",
                        "data-shortcut": "x",
                        onclick: move |_| {
                            source_filter.set(None);
                            target_filter.set(None);
                            search_text.set(String::new());
                            event_categories.set(Vec::new());
                        },
                        i { class: "fa-solid fa-filter-circle-xmark" }
                        "Clear Filters"
                    }
                }

                // Tools: find, display toggles, row count
                div { class: "log-tools-group",
                    // Find group (searches all data via backend)
                    div { class: "log-find-group",
                        input {
                            class: "log-find-input",
                            r#type: "text",
                            placeholder: "Find...",
                            value: "{find_text}",
                            oninput: move |e| find_text.set(e.value()),
                            onkeydown: move |e| if e.key() == Key::Enter { find_step(!e.modifiers().shift()) },
                        }
                        button {
                            class: "find-nav-btn",
                            r#type: "button",
                            disabled: find_match_count == 0,
                            title: "Previous match (Shift+Enter)",
                            onclick: move |_| find_step(false),
                            "▲"
                        }
                        button {
                            class: "find-nav-btn",
                            r#type: "button",
                            disabled: find_match_count == 0,
                            title: "Next match (Enter)",
                            onclick: move |_| find_step(true),
                            "▼"
                        }
                        if find_match_count > 0 {
                            span { class: "find-count", "{find_idx + 1}/{find_match_count}" }
                        } else if !find_debounce.read().is_empty() && *find_debounce.read() == *find_text.read() {
                            span { class: "find-count", "No matches" }
                        }
                    }

                    // Show IDs toggle
                    label { class: "log-show-ids",
                        input {
                            r#type: "checkbox",
                            checked: show_ids_val,
                            onchange: move |e| {
                                let checked = e.checked();
                                show_ids.set(checked);
                                // Persist to config
                                spawn(async move {
                                    if let Some(mut cfg) = api::get_config().await {
                                        cfg.show_log_ids = checked;
                                        let _ = api::update_config(&cfg).await;
                                    }
                                });
                            },
                        }
                        "Show IDs"
                    }

                    // Time format toggle
                    label { class: "log-show-ids",
                        title: "Show raw log timestamp (HH:MM:SS) instead of combat time",
                        input {
                            r#type: "checkbox",
                            checked: absolute_time,
                            onchange: move |e| show_absolute_time.set(e.checked()),
                        }
                        "Raw Time"
                    }

                    // Row count
                    span { class: "log-count", "{total} events" }
                }
            }

            // Table container with virtual scrolling
            div {
                class: "log-table-container",
                id: "combat-log-scroll",
                tabindex: 0,
                onscroll: move |_| {
                    if let Some(window) = web_sys::window()
                        && let Some(doc) = window.document()
                        && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
                        && let Some(html_elem) = elem.dyn_ref::<web_sys::HtmlElement>()
                    {
                        scroll_top.set(html_elem.scroll_top() as f64);
                        container_height.set(html_elem.client_height() as f64);
                    }
                },
                onkeydown: move |e| {
                    let key = e.key();
                    match key {
                        Key::PageDown | Key::PageUp => {
                            e.prevent_default();
                            if let Some(window) = web_sys::window()
                                && let Some(doc) = window.document()
                                && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
                                && let Some(html_elem) = elem.dyn_ref::<web_sys::HtmlElement>()
                            {
                                let container_h = html_elem.client_height() as f64;
                                let current_scroll = html_elem.scroll_top() as f64;
                                let page_amount = container_h - ROW_HEIGHT; // Leave one row overlap
                                let new_scroll = if key == Key::PageDown {
                                    current_scroll + page_amount
                                } else {
                                    (current_scroll - page_amount).max(0.0)
                                };
                                elem.set_scroll_top(new_scroll as i32);
                            }
                        }
                        Key::Home => {
                            e.prevent_default();
                            if let Some(window) = web_sys::window()
                                && let Some(doc) = window.document()
                                && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
                            {
                                elem.set_scroll_top(0);
                            }
                        }
                        Key::End => {
                            e.prevent_default();
                            if let Some(window) = web_sys::window()
                                && let Some(doc) = window.document()
                                && let Some(elem) = doc.get_element_by_id("combat-log-scroll")
                                && let Some(html_elem) = elem.dyn_ref::<web_sys::HtmlElement>()
                            {
                                let scroll_height = html_elem.scroll_height();
                                elem.set_scroll_top(scroll_height);
                            }
                        }
                        _ => {}
                    }
                },

                // Sticky header row
                div {
                    class: "log-header",

                    div { class: "log-cell log-time sortable", style: "width: {col_time}px; min-width: {col_time}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Time),
                        "Time{sort_ind_time}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(0)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_time.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-source sortable", style: "width: {col_source}px; min-width: {col_source}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Source),
                        "Source{sort_ind_source}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(1)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_source.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-type sortable", style: "width: {col_type}px; min-width: {col_type}px;", title: "Event type", onclick: move |_| on_sort_click(CombatLogSortColumn::Type),
                        "Type{sort_ind_type}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(2)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_type.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-target sortable", style: "width: {col_target}px; min-width: {col_target}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Target),
                        "Target{sort_ind_target}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(3)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_target.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-ability sortable", style: "width: {col_ability}px; min-width: {col_ability}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Ability),
                        "Ability{sort_ind_ability}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(4)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_ability.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-effect sortable", style: "width: {col_effect}px; min-width: {col_effect}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Effect),
                        "Effect{sort_ind_effect}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(5)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_effect.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-value sortable", style: "width: {col_value}px; min-width: {col_value}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Value),
                        "Value{sort_ind_value}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(6)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_value.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-absorbed sortable", style: "width: {col_abs}px; min-width: {col_abs}px;", title: "Absorbed by shields", onclick: move |_| on_sort_click(CombatLogSortColumn::Absorbed),
                        "Abs{sort_ind_abs}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(7)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_abs.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-overheal log-overheal-header sortable", style: "width: {col_over}px; min-width: {col_over}px;", title: "Overheal", onclick: move |_| on_sort_click(CombatLogSortColumn::Overheal),
                        "Over{sort_ind_over}"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(8)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_over.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-mitigation", style: "width: {col_mit}px; min-width: {col_mit}px;", title: "Mitigation: miss, dodge, parry, shield, resist, immune",
                        "Mit"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(9)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_mit.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-dmg-type", style: "width: {col_dmg_type}px; min-width: {col_dmg_type}px;", title: "Damage type",
                        "Dmg"
                        div { class: "log-resize-handle", onmousedown: move |e| { e.prevent_default(); resizing_col.set(Some(10)); resize_start_x.set(e.client_coordinates().x); resize_start_width.set(*col_dmg_type.read()); let _ = js_sys::eval("document.body.style.cursor='col-resize'"); } }
                    }
                    div { class: "log-cell log-threat sortable", style: "width: {col_threat}px; min-width: {col_threat}px;", onclick: move |_| on_sort_click(CombatLogSortColumn::Threat), "Threat{sort_ind_threat}" }
                }

                if count_loaded() && total == 0 {
                    div { class: "uptime-empty", "No events match these filters" }
                }

                // Virtual scroll container
                div {
                    class: "log-virtual-container",
                    style: "height: {total_height}px; position: relative;",

                    // Rendered rows
                    for nav in [rows_encounter()] {
                    div {
                        key: "{nav:?}",
                        class: "fade-in",
                        style: "position: absolute; top: {start_idx as f64 * ROW_HEIGHT}px; width: 100%;",
                        for row in visible_rows.iter() {
                            {
                            let row_time = row.time_secs;
                            let row_for_menu = row.clone();
                            rsx! {
                            div {
                                key: "{row.row_idx}",
                                class: "{row_class(&row, highlighted_row_idx)}",
                                oncontextmenu: move |e: MouseEvent| {
                                    e.prevent_default();
                                    context_menu_row.set(Some(row_for_menu.clone()));
                                    // Capture selection now before menu interaction clears it
                                    let sel = js_sys::eval("window.getSelection()?.toString() || ''")
                                        .ok()
                                        .and_then(|v| v.as_string())
                                        .unwrap_or_default();
                                    context_menu_selection.set(sel);
                                    context_menu_pos.set(Some((e.client_coordinates().x, e.client_coordinates().y)));
                                    context_menu_time.set(row_time);
                                },
                                div { class: "log-cell log-time", style: "width: {col_time}px; min-width: {col_time}px;",
                                    if absolute_time {
                                        "{format_time_absolute(row.timestamp_ms)}"
                                    } else {
                                        "{format_time_relative(row.time_secs)}"
                                    }
                                }
                                div { class: "log-cell log-source", style: "width: {col_source}px; min-width: {col_source}px;",
                                    title: "{entity_tooltip(row.source_hp, row.source_max_hp, row.source_x, row.source_y, row.source_z, row.source_facing, row.source_id)}",
                                    if show_ids_val && row.source_class_id != 0 {
                                        span { class: "log-id-prefix", "[{row.source_class_id}] " }
                                    }
                                    PlayerName { name: row.source_name.clone() }
                                }
                                div { class: "log-cell log-type {event_type_class(&row)}", style: "width: {col_type}px; min-width: {col_type}px;",
                                    "{readable_event_type(&row)}"
                                }
                                div { class: "log-cell log-target", style: "width: {col_target}px; min-width: {col_target}px;",
                                    title: "{entity_tooltip(row.target_hp, row.target_max_hp, row.target_x, row.target_y, row.target_z, row.target_facing, row.target_id)}",
                                    if show_ids_val && row.target_class_id != 0 {
                                        span { class: "log-id-prefix", "[{row.target_class_id}] " }
                                    }
                                    PlayerName { name: row.target_name.clone() }
                                }
                                div { class: "log-cell log-ability", style: "width: {col_ability}px; min-width: {col_ability}px;",
                                    if row.ability_id != 0 {
                                        AbilityIcon { key: "{row.ability_id}", ability_id: display_id(row.ability_id), size: 16 }
                                    }
                                    if show_ids_val && row.ability_id != 0 {
                                        span { class: "log-id-prefix", "[{row.ability_id}] " }
                                    }
                                    if !row.ability_name.is_empty() {
                                        "{display_name(row.ability_id, &row.ability_name)}"
                                    }
                                }
                                div { class: "log-cell log-effect", style: "width: {col_effect}px; min-width: {col_effect}px;",
                                    if row.effect_id != 0 {
                                        AbilityIcon { key: "{row.effect_id}", ability_id: display_id(row.effect_id), size: 16 }
                                    }
                                    if show_ids_val && row.effect_id != 0 {
                                        span { class: "log-id-prefix", "[{row.effect_id}] " }
                                    }
                                    if !row.effect_name.is_empty() {
                                        "{display_name(row.effect_id, &row.effect_name)}"
                                    }
                                }
                                div { class: "log-cell log-value", style: "width: {col_value}px; min-width: {col_value}px;",
                                    if row.is_crit { "*" } else { "" }
                                    "{format_number(row.value)}"
                                }
                                div { class: "log-cell log-absorbed", style: "width: {col_abs}px; min-width: {col_abs}px;", "{format_number(row.absorbed)}" }
                                div { class: "log-cell log-overheal", style: "width: {col_over}px; min-width: {col_over}px;", "{format_number(row.overheal)}" }
                                div { class: "log-cell log-mitigation", style: "width: {col_mit}px; min-width: {col_mit}px;", "{readable_defense_type(row.defense_type_id)}" }
                                div { class: "log-cell log-dmg-type", style: "width: {col_dmg_type}px; min-width: {col_dmg_type}px;", "{row.damage_type}" }
                                div { class: "log-cell log-threat", style: "width: {col_threat}px; min-width: {col_threat}px;",
                                    {
                                        let threat_str = if row.threat != 0.0 {
                                            format!("{:.0}", row.threat)
                                        } else {
                                            String::new()
                                        };
                                        rsx! { "{threat_str}" }
                                    }
                                }
                            }
                            } // rsx!
                            } // let row_time block
                        }
                    }
                    }
                }
            }

            // Context menu
            if let Some((x, y)) = *context_menu_pos.read() {
                // Transparent backdrop for click-outside dismissal
                div {
                    class: "context-menu-backdrop",
                    onclick: move |_| context_menu_pos.set(None),
                }
                div {
                    class: "log-context-menu",
                    // Kept inside the window when opened near its right or bottom edge
                    style: "position: fixed; left: min({x}px, calc(100vw - 17em)); top: min({y}px, calc(100vh - 20em)); z-index: 1000;",
                    div {
                        class: "context-menu-item",
                        onclick: move |_| {
                            let sel = context_menu_selection.read().clone();
                            if !sel.is_empty() {
                                crate::utils::copy_to_clipboard(&sel);
                            }
                            context_menu_pos.set(None);
                        },
                        "Copy Selection"
                    }
                    if let Some(r) = context_menu_row.read().as_ref() {
                        {
                            let src_val = entity_filter_value(&r.source_name, r.source_id, &sources_grouped.npc_spawns);
                            let tgt_val = entity_filter_value(&r.target_name, r.target_id, &targets_grouped.npc_spawns);
                            let src_label = if src_val.starts_with("id:") { "this instance".to_string() } else { r.source_name.clone() };
                            let tgt_label = if tgt_val.starts_with("id:") { "this instance".to_string() } else { r.target_name.clone() };
                            // NPCs by their template id (what definitions match on), players by instance
                            let entity_id = |class_id: i64, id: i64| if class_id != 0 { class_id } else { id };
                            let copy_ids: Vec<(&str, i64)> = [
                                ("Copy Source ID", if r.source_name.is_empty() { 0 } else { entity_id(r.source_class_id, r.source_id) }),
                                ("Copy Target ID", if r.target_name.is_empty() { 0 } else { entity_id(r.target_class_id, r.target_id) }),
                                ("Copy Ability ID", r.ability_id),
                                // Only buffs and debuffs: other rows carry the generic event's id (Damage, AbilityActivate, …)
                                ("Copy Effect ID", if is_buff_effect(r) { r.effect_id } else { 0 }),
                            ].into_iter().filter(|(_, id)| *id != 0).collect();
                            rsx! {
                                if !r.source_name.is_empty() {
                                    div {
                                        class: "context-menu-item",
                                        onclick: move |_| {
                                            source_filter.set(Some(src_val.clone()));
                                            context_menu_pos.set(None);
                                        },
                                        "Filter source: {src_label}"
                                    }
                                }
                                if !r.target_name.is_empty() {
                                    div {
                                        class: "context-menu-item",
                                        onclick: move |_| {
                                            target_filter.set(Some(tgt_val.clone()));
                                            context_menu_pos.set(None);
                                        },
                                        "Filter target: {tgt_label}"
                                    }
                                }
                                if !copy_ids.is_empty() {
                                    div { class: "context-menu-divider" }
                                    for (label, id) in copy_ids {
                                        CopyIdItem { label, id, on_done: move |_| context_menu_pos.set(None) }
                                    }
                                }
                            }
                        }
                    }
                    if props.on_range_change.is_some() {
                        div {
                            class: "context-menu-item",
                            onclick: move |_| {
                                let t = *context_menu_time.read();
                                if let Some(ref handler) = props.on_range_change {
                                    handler.call(TimeRange::new(t.max(0.0), props.time_range.end));
                                }
                                context_menu_pos.set(None);
                            },
                            "Set as Range Start"
                        }
                        div {
                            class: "context-menu-item",
                            onclick: move |_| {
                                let t = *context_menu_time.read();
                                if let Some(ref handler) = props.on_range_change {
                                    handler.call(TimeRange::new(props.time_range.start, t));
                                }
                                context_menu_pos.set(None);
                            },
                            "Set as Range End"
                        }
                    }
                }
            }
        }
    }
}
