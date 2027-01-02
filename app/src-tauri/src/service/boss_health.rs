use baras_engine::effects::EffectView;
use baras_engine::{Engine, GameTime};
use baras_overlay::icons::{IconCache, IconData};
use baras_overlay::{BossEffectIcon, BossHealthData};
use baras_types::DisplayTarget;
use std::collections::HashMap;
use std::sync::Arc;

use super::effect_data::shown_time;

/// Out of combat empty data clears the overlay (if auto_hide enabled)
pub(super) fn boss_health_data(
    engine: &Engine,
    now: Option<GameTime>,
    icon_cache: Option<&Arc<IconCache>>,
    in_combat: bool,
) -> BossHealthData {
    if !in_combat {
        return BossHealthData::default();
    }

    let entries = engine.fight().map(|fight| fight.boss_health()).unwrap_or_default();

    // By target entity id, so two NPCs sharing a display name don't share icons
    let mut boss_icons: HashMap<i64, Vec<BossEffectIcon>> = HashMap::new();
    if let Some(now) = now {
        for effect in engine.effects_on(DisplayTarget::BossHealth) {
            if let Some(icon) = boss_effect_icon(&effect, now, icon_cache) {
                boss_icons.entry(effect.holder.id).or_default().push(icon);
            }
        }
    }

    let mut shield_icons: HashMap<u64, IconData> = HashMap::new();
    if let Some(cache) = icon_cache {
        for id in entries
            .iter()
            .flat_map(|e| e.active_shields.iter())
            .filter_map(|s| s.icon_ability_id)
        {
            if !shield_icons.contains_key(&id)
                && let Some(data) = cache.get_icon(id)
            {
                shield_icons.insert(id, data);
            }
        }
    }

    BossHealthData {
        entries,
        boss_icons,
        shield_icons,
        force_clear: false,
    }
}

/// Without the ready state, so an effect also on the cooldowns overlay disappears when its base duration ends
fn boss_effect_icon(effect: &EffectView, now: GameTime, icon_cache: Option<&Arc<IconCache>>) -> Option<BossEffectIcon> {
    if !effect.is_visible(now) {
        return None;
    }
    let (remaining_secs, total_secs) = shown_time(effect, now)?;
    Some(BossEffectIcon {
        effect_id: effect.game_id,
        icon_ability_id: effect.icon_ability_id,
        name: effect.name.to_string(),
        remaining_secs,
        total_secs,
        color: effect.color,
        show_icon: effect.show_icon,
        icon: icon_cache.and_then(|cache| cache.get_icon(effect.icon_ability_id)),
    })
}
