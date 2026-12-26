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

/// (left, total) to draw: both 0 for one without an end, which gets no countdown. None once it is over
pub(super) fn shown_time(effect: &EffectView, now: GameTime) -> Option<(f32, f32)> {
    match effect.remaining(now) {
        Some(left) if left > 0.0 => Some((left, effect.total_secs?)),
        Some(_) => None,
        None => Some((0.0, 0.0)),
    }
}

/// `pinned` (uptime) entries ignore the show_at_secs threshold
fn active_to_ab_entry(
    effect: &EffectView,
    now: GameTime,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    pinned: bool,
) -> Option<EffectEntry> {
    let time = shown_time(effect, now);
    let (remaining_secs, total_secs) = if pinned {
        time.unwrap_or((0.0, effect.total_secs.unwrap_or(0.0)))
    } else {
        time.filter(|_| effect.is_visible(now))?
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
        .map(|effect| CooldownEntry {
            ability_id: effect.game_id,
            icon_ability_id: effect.icon_ability_id,
            name: effect.display_text.to_string(),
            // Entries at 0 stay, as "Ready", until the tracker's next tick removes them: the interpolated
            // clock passes their end before it runs
            remaining_secs: effect.remaining(now).unwrap_or(0.0),
            total_secs: effect.total_secs.unwrap_or(0.0),
            color: effect.color,
            charges: effect.stacks,
            max_charges: effect.max_charges.max(effect.stacks),
            source_name: effect.source.name.as_str().to_string(),
            target_name: effect.target.name.as_str().to_string(),
            icon: load_ab_icon(icon_cache, effect.icon_ability_id),
            show_icon: effect.show_icon,
            display_source: effect.show_source,
            show_target: effect.show_target,
            is_in_ready_state: effect.state == EffectState::Ready,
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
    let (remaining_secs, total_secs) = shown_time(effect, now)?;
    Some(DotEntry {
        effect_id: effect.game_id,
        icon_ability_id: effect.icon_ability_id,
        name: text.to_string(),
        remaining_secs,
        total_secs,
        color: effect.color,
        source_name: effect.source.name.as_str().to_string(),
        target_name: effect.target.name.as_str().to_string(),
        icon: load_ab_icon(icon_cache, effect.icon_ability_id),
        show_icon: effect.show_icon,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_engine::Effects;
    use baras_engine::log::LogParser;

    #[test]
    fn an_effect_without_an_end_is_drawn_without_a_countdown() {
        let effects = Effects::from_toml(
            r#"
            version = 3
            [[effect]]
            id = "low"
            name = "Low"
            display_targets = ["effects_a", "cooldowns", "dot_tracker"]
            track_outside_combat = true
            trigger = { type = "health_below", percent = 50.0 }
            "#,
        );
        let mut engine = Engine::new().with_effects(effects.unwrap());
        let parser = LogParser::new(GameTime::from_iso("2026-12-18T20:00:00").unwrap());
        let area = "AreaEntered {836045448953664}: Dxun {833571547775792}] (he3000) <v7.0.0b>";
        let discipline =
            "DisciplineChanged {836045448953665}: Assassin {16141163438392504574}/Darkness {2031339142381582}]";
        let cast = "Event {836045448945472}: AbilityActivate {836045448945479}]";
        let mut read = |number, health, event| {
            let line = format!(
                "[20:00:0{number}.000] [@Tester#689000000000001|(1.00,2.00,3.00,4.00)|({health}/1000)] [] [] [{event}"
            );
            engine.push(parser.parse_line(number, &line).unwrap());
            let now = engine.now();
            let shown = effects_data(&engine, now, None, DisplayTarget::EffectsA).map_or(0, |d| d.effects.len());
            let cooldowns = cooldowns_data(&engine, now, None, DisplayTarget::Cooldowns).map_or(0, |d| d.entries.len());
            let dots = dot_tracker_data(&engine, now, None).map_or(0, |d| d.targets.len());
            (shown, cooldowns, dots)
        };
        read(1, 900, area);
        assert_eq!(read(2, 900, discipline), (0, 0, 0));
        assert_eq!(read(3, 400, cast), (1, 1, 1));
        assert_eq!(read(4, 900, cast), (0, 0, 0));
    }
}
