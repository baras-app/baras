use super::raid_detection;
use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::DisplayTarget;
use baras_core::context::resolve;
use baras_core::effects::tracker::EffectView;
use baras_core::game_data::{Discipline, Role};
use baras_overlay::{PlayerRole, RaidEffect, RaidFrame, RaidFrameData};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tracing::{debug, info};

/// Registration would otherwise wait until combat, not when probing someone.
pub(super) async fn promote_provisional_slots(shared: &Arc<SharedState>) {
    let provisional = {
        let registry = shared.raid_registry.locked();
        registry.provisional_entries()
    };
    if provisional.is_empty() {
        return;
    }

    let waiting = provisional.len();
    let candidates = raid_detection::raid_detection_candidates(shared).await;
    if candidates.is_empty() {
        debug!("Provisional match skipped: {waiting} names waiting, no log roster yet");
        return;
    }

    // Name only, as health total and percentage are not reliable at this stage.
    let observations: Vec<baras_core::raid_detect::RowObservation> = provisional
        .into_iter()
        .map(|(slot, name)| baras_core::raid_detect::RowObservation {
            row: slot as usize,
            name_text: Some(name),
            ..Default::default()
        })
        .collect();

    let assignments = baras_core::raid_detect::assign_rows(
        &observations,
        &candidates,
        &baras_core::raid_detect::MatchConfig::default(),
    );
    // Event-driven now, so silence must differ from not running.
    if assignments.is_empty() {
        debug!(
            waiting,
            candidates = candidates.len(),
            "Provisional match ran, nothing promoted"
        );
        return;
    }

    for assignment in &assignments {
        info!(
            slot = assignment.row,
            name = %assignment.name,
            confidence = assignment.confidence,
            "Promoted provisional name to a log player"
        );
    }

    {
        let mut registry = shared.raid_registry.locked();
        registry.assign_slots(
            assignments
                .into_iter()
                .filter_map(|a| u8::try_from(a.row).ok().map(|row| (row, a.entity_id, a.name))),
        );
    }
}

fn provisional_raid_frame(slot: u8, name: &str, ambiguous: bool) -> RaidFrame {
    RaidFrame {
        slot,
        player_id: None,
        name: name.to_string(),
        hp_percent: 1.0,
        role: PlayerRole::Dps,
        class_icon: None,
        effects: Vec::new(),
        is_self: false,
        ambiguous,
    }
}

fn provisional_raid_frame_data(shared: &Arc<SharedState>) -> Option<RaidFrameData> {
    let registry = shared.raid_registry.locked();
    let frames: Vec<_> = (0..registry.max_slots())
        .filter_map(|slot| {
            registry
                .get_provisional(slot)
                .map(|name| provisional_raid_frame(slot, name, registry.is_ambiguous(slot)))
        })
        .collect();
    (!frames.is_empty()).then_some(RaidFrameData { frames })
}

pub(crate) async fn build_raid_frame_data(
    shared: &Arc<SharedState>,
    rearranging: bool,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
) -> Option<RaidFrameData> {
    let session_guard = shared.session.read().await;
    let Some(session) = session_guard.as_ref() else {
        return provisional_raid_frame_data(shared);
    };
    let session = session.read().await;

    let Some(effect_tracker) = session.effect_tracker() else {
        return provisional_raid_frame_data(shared);
    };
    let mut tracker = effect_tracker.lock().unwrap_or_else(|poisoned| {
        tracing::warn!("Effect tracker mutex was poisoned, recovering");
        poisoned.into_inner()
    });

    let mut registry = shared.raid_registry.lock().unwrap_or_else(|poisoned| {
        tracing::warn!("Raid registry mutex was poisoned, recovering");
        poisoned.into_inner()
    });

    // Keep sending while effects exist OR players are registered so removals/clears are reflected;
    // rearrange mode always shows frames.
    if !rearranging && !tracker.has_active_effects() && registry.is_empty() {
        return None;
    }

    let local_player_id = session.session_cache.as_ref().map(|c| c.player.id).unwrap_or(0);

    // These just received an effect from the local player; try_register rejects duplicates
    let new_targets = tracker.take_new_targets();
    if !new_targets.is_empty() {
        // Remember these players past a frame clear: a re-run OCR pass can
        // only rebind names it still has candidates for, and out-of-combat
        // targets never reach the discipline roster.
        let mut roster = shared.ability_roster.locked();
        for target in new_targets {
            let name = resolve(target.name).to_string();
            if let Some(at) = session.last_event_time {
                roster.observe_raw(target.entity_id, &name, (0, 0), at);
            }
            // A new player is the only thing that can settle a provisional slot, so
            // it is what schedules the match rather than a timer.
            if registry.try_register(target.entity_id, name).is_some() {
                shared.roster_changed.store(true, Ordering::Relaxed);
            }
        }
    }

    let mut effects_by_target: std::collections::HashMap<i64, Vec<RaidEffect>> = std::collections::HashMap::new();

    if let Some(now) = tracker.interpolated_game_time() {
        for effect in tracker.views_on(DisplayTarget::RaidFrames, now) {
            if registry.is_registered(effect.holder.id) {
                effects_by_target
                    .entry(effect.holder.id)
                    .or_default()
                    .push(convert_to_raid_effect(&effect, icon_cache, now));
            }
        }
    }

    let max_slots = registry.max_slots();
    let mut frames = Vec::with_capacity(max_slots as usize);

    for slot in 0..max_slots {
        if let Some(player) = registry.get_player(slot) {
            let mut effects = effects_by_target.remove(&player.entity_id).unwrap_or_default();

            effects.sort_by_key(|e| e.effect_id);

            // Defaults to DPS if unknown
            let discipline = player.discipline_id.and_then(Discipline::from_guid);

            let role = discipline
                .map(|d| match d.role() {
                    Role::Tank => PlayerRole::Tank,
                    Role::Healer => PlayerRole::Healer,
                    Role::Dps => PlayerRole::Dps,
                })
                .unwrap_or(PlayerRole::Dps);

            let class_icon = discipline.map(|d| d.icon_name().to_string());

            frames.push(RaidFrame {
                slot,
                player_id: Some(player.entity_id),
                name: player.name.clone(),
                hp_percent: 1.0,
                role,
                class_icon,
                effects,
                is_self: player.entity_id == local_player_id,
                ambiguous: registry.is_ambiguous(slot),
            });
        } else if let Some(name) = registry.get_provisional(slot) {
            frames.push(provisional_raid_frame(slot, name, registry.is_ambiguous(slot)));
        }
    }

    Some(RaidFrameData { frames })
}

/// Remaining seconds from interpolated game time, then a monotonic `Instant` expiry for the
/// overlay's own countdown rendering.
fn convert_to_raid_effect(
    effect: &EffectView,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
    now: chrono::NaiveDateTime,
) -> RaidEffect {
    let charges = if effect.show_single_stack {
        effect.stacks.max(1)
    } else {
        effect.stacks
    };
    let mut raid_effect = RaidEffect::new(effect.game_id, effect.name)
        .with_charges(charges)
        .with_show_single_stack(effect.show_single_stack)
        .with_color_rgba(effect.color)
        .with_show_icon(effect.show_icon);

    // Without the ready state, a cooldowns-overlay concept
    if let (Some(total), Some(remaining)) = (effect.total_secs, effect.remaining(now))
        && remaining > 0.0
    {
        raid_effect = raid_effect
            .with_duration(std::time::Duration::from_secs_f32(total))
            .with_expiry(std::time::Instant::now() + std::time::Duration::from_secs_f32(remaining));
    }

    if let Some(cache) = icon_cache
        && let Some(data) = cache.get_icon(effect.icon_ability_id)
    {
        raid_effect = raid_effect.with_icon(effect.icon_ability_id, data);
    }

    raid_effect
}
