use baras_engine::effects::{EffectState, EffectView};
use baras_engine::{Engine, GameTime};
use baras_overlay::{CooldownData, CooldownEntry, DotEntry, DotTarget, DotTrackerData, EffectEntry, EffectsData};
use baras_types::DisplayTarget;
use std::collections::BTreeMap;
use std::sync::Arc;

fn load_ab_icon(
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    ability_id: u64,
) -> Option<baras_overlay::icons::IconData> {
    icon_cache.and_then(|cache| cache.get_icon(ability_id))
}

/// `pinned` (uptime) entries ignore the show_at_secs threshold and allow
/// indefinite durations (rendered without a countdown).
fn active_to_ab_entry(
    effect: &EffectView,
    now: GameTime,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    pinned: bool,
) -> Option<EffectEntry> {
    let remaining = effect.remaining(now).filter(|left| *left > 0.0);
    let (total_secs, remaining_secs) = if pinned {
        (effect.total_secs.unwrap_or(0.0), remaining.unwrap_or(0.0))
    } else if effect.is_visible(now) {
        (effect.total_secs?, remaining?)
    } else {
        return None;
    };

    Some(EffectEntry {
        effect_id: effect.game_id,
        icon_ability_id: effect.icon_ability_id,
        name: effect.name.to_string(),
        display_text: effect.display_text.to_string(),
        remaining_secs,
        total_secs,
        color: effect.color,
        stacks: effect.shown_stacks(),
        stack_in_text: effect.stack_in_text,
        source_name: effect.source.name.as_str().to_string(),
        target_name: effect.target.name.as_str().to_string(),
        icon: load_ab_icon(icon_cache, effect.icon_ability_id),
        show_icon: effect.show_icon,
        display_source: effect.show_source,
        show_target: effect.show_target,
        max_total_secs: effect.max_ends_at.map(|end| end.secs_since(effect.started_at)),
        max_remaining_secs: effect.max_ends_at.map(|end| end.secs_since(now)),
        inactive: false,
        stack_priority: effect.stack_priority,
        show_countdown: effect.show_countdown,
    })
}

/// Uptime entries pinned first (gray placeholders while inactive), then active effects by apply time.
pub(super) fn effects_data(
    engine: &Engine,
    now: Option<GameTime>,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    target: DisplayTarget,
) -> Option<EffectsData> {
    let uptime_defs = engine.uptime_effects(target);
    let is_republic = engine.is_republic();
    if !engine.has_active_effects() && uptime_defs.is_empty() {
        return None;
    }

    let mut effects: Vec<EffectView> = engine.effects_on(target).collect();
    effects.sort_by_key(|e| e.started_at);

    let mut entries: Vec<EffectEntry> = Vec::with_capacity(uptime_defs.len() + effects.len());

    for &(def, icon_id) in &uptime_defs {
        let entry = effects
            .iter()
            .find(|e| e.id == def.id)
            .and_then(|e| active_to_ab_entry(e, now?, icon_cache, true))
            .unwrap_or_else(|| EffectEntry {
                effect_id: icon_id,
                icon_ability_id: icon_id,
                name: def.name_for(is_republic).to_string(),
                display_text: def.display_text_for(is_republic).to_string(),
                remaining_secs: 0.0,
                total_secs: 0.0,
                color: def.effective_color(),
                stacks: 0,
                stack_in_text: false,
                source_name: String::new(),
                target_name: String::new(),
                icon: load_ab_icon(icon_cache, icon_id),
                show_icon: def.show_icon,
                display_source: false,
                show_target: false,
                max_total_secs: None,
                max_remaining_secs: None,
                inactive: true,
                stack_priority: def.stack_priority,
                show_countdown: def.show_countdown,
            });
        entries.push(entry);
    }

    let uptime_ids: std::collections::HashSet<&str> = uptime_defs.iter().map(|(def, _)| def.id.as_str()).collect();
    entries.extend(
        effects
            .iter()
            .filter(|e| !uptime_ids.contains(e.id))
            .filter_map(|e| active_to_ab_entry(e, now?, icon_cache, false)),
    );

    Some(EffectsData { effects: entries })
}

pub(super) fn cooldowns_data(
    engine: &Engine,
    now: Option<GameTime>,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    target: DisplayTarget,
) -> Option<CooldownData> {
    if !engine.has_active_effects() {
        return None;
    }

    let now = now?;

    let mut effects: Vec<EffectView> = engine.effects_on(target).collect();
    // Ready ones first; one at its very end goes last
    effects.sort_by_key(|e| {
        let ready_until = e.ready_until.filter(|at| *at > now);
        (ready_until.is_none(), ready_until)
    });

    let entries: Vec<CooldownEntry> = effects
        .into_iter()
        .filter(|effect| effect.is_visible(now))
        .filter_map(|effect| {
            Some(CooldownEntry {
                ability_id: effect.game_id,
                icon_ability_id: effect.icon_ability_id,
                name: effect.display_text.to_string(),
                // Entries at 0 stay, as "Ready", until the tracker's next tick removes them: the interpolated
                // clock passes their end before it runs
                remaining_secs: effect.remaining(now).unwrap_or(0.0),
                total_secs: effect.total_secs?,
                color: effect.color,
                charges: effect.stacks,
                max_charges: effect.stacks, // No max info available
                source_name: effect.source.name.as_str().to_string(),
                target_name: effect.target.name.as_str().to_string(),
                icon: load_ab_icon(icon_cache, effect.icon_ability_id),
                show_icon: effect.show_icon,
                display_source: effect.show_source,
                show_target: effect.show_target,
                is_in_ready_state: effect.state == EffectState::Ready,
            })
        })
        .collect();

    Some(CooldownData { entries })
}

pub(super) fn dot_tracker_data(
    engine: &Engine,
    now: Option<GameTime>,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
) -> Option<DotTrackerData> {
    if !engine.has_active_effects() {
        return None;
    }

    let now = now?;

    let mut by_target: BTreeMap<i64, Vec<EffectView>> = BTreeMap::new();
    for effect in engine.effects_on(DisplayTarget::DotTracker) {
        by_target.entry(effect.holder.id).or_default().push(effect);
    }
    if by_target.is_empty() {
        return None;
    }

    let targets: Vec<DotTarget> = by_target
        .into_iter()
        .filter_map(|(entity_id, effects)| {
            let name = effects.first()?.holder.name.as_str().to_string();
            let dots: Vec<DotEntry> = effects.iter().filter_map(|e| dot_entry(e, now, icon_cache)).collect();
            (!dots.is_empty()).then_some(DotTarget { entity_id, name, dots })
        })
        .collect();

    Some(DotTrackerData { targets })
}

fn dot_entry(
    effect: &EffectView,
    now: GameTime,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
) -> Option<DotEntry> {
    if !effect.is_visible(now) {
        return None;
    }
    let text = if effect.display_text.is_empty() {
        effect.name
    } else {
        effect.display_text
    };
    Some(DotEntry {
        effect_id: effect.game_id,
        icon_ability_id: effect.icon_ability_id,
        name: text.to_string(),
        remaining_secs: effect.remaining(now).filter(|left| *left > 0.0)?,
        total_secs: effect.total_secs?,
        color: effect.color,
        source_name: effect.source.name.as_str().to_string(),
        target_name: effect.target.name.as_str().to_string(),
        icon: load_ab_icon(icon_cache, effect.icon_ability_id),
        show_icon: effect.show_icon,
    })
}
