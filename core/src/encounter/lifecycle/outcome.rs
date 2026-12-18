use hashbrown::HashSet;

use crate::encounter::lifecycle::EndReason;
use crate::encounter::{CombatEncounter, PvpOutcome, mechanics};
use crate::game_data::PvpAreaKind;

/// Determine if an encounter was successful (not a wipe). Called once the
/// encounter has ended. Returns false (wipe) if all players died or kill
/// targets are still alive. A boss with a victory trigger succeeds only if it
/// fired, counting a `combat_end` branch whose conditions hold now (but only if
/// the victory trigger applies to the current difficulty).
pub fn determine_success(encounter: &CombatEncounter) -> bool {
    // How the pull ended can settle it before the encounter state is asked
    match encounter.lifecycle.ended {
        Some(EndReason::Pvp { success }) => return success,
        Some(EndReason::Reset | EndReason::PulledDuringTrash) => return false,
        _ if encounter.lifecycle.ended_as_wipe() => return false,
        _ => {}
    }

    // Arena rounds are decided by faction deaths: only a friendly-team wipe
    // is a failure; a win or an undetermined round both count as success.
    if encounter.pvp_kind() == Some(PvpAreaKind::Arena) {
        return encounter.pvp.arena_outcome != Some(PvpOutcome::Loss);
    }

    // Check if the ACTIVE boss requires a victory trigger
    // Only check the specific boss being fought, not all bosses in the area
    if let Some(idx) = encounter.active_boss_idx() {
        let def = &encounter.boss_definitions()[idx];
        if def.victory_trigger.is_some() {
            // Check if victory trigger applies to current difficulty
            // If victory_trigger_difficulties is empty, it applies to all
            // If specified, only require the trigger on matching difficulties
            let trigger_applies = if def.victory_trigger_difficulties.is_empty() {
                true
            } else {
                encounter
                    .ident
                    .difficulty
                    .as_ref()
                    .map(|d| {
                        def.victory_trigger_difficulties
                            .iter()
                            .any(|vd| d.matches_config_key(vd))
                    })
                    .unwrap_or(false) // If difficulty unknown, don't require trigger
            };

            if trigger_applies {
                // Hard requirement: victory trigger must have fired for success
                // If the trigger never fired, it's always a wipe
                return victory_reached(encounter);
            }
            // Victory trigger doesn't apply to this difficulty, fall through to normal logic
        }
    }

    // A training dummy parse is a kill only once a dummy is down: leaving
    // combat early (or dying to reset it) is an abandoned parse. The death
    // line is logged after ExitCombat, so the dummy's HP decides it too.
    let mut dummies = encounter.roster.training_dummies().peekable();
    if dummies.peek().is_some() {
        return !encounter.roster.all_players_dead && dummies.any(|npc| npc.is_dead || npc.current_hp <= 0);
    }

    // Standard encounters: use is_likely_wipe()
    !is_likely_wipe(encounter)
}

/// Check if this encounter is likely a wipe.
/// For boss encounters with kill targets: if any kill target is still alive, it's a wipe.
/// Falls back to all_players_dead for encounters without kill targets.
pub fn is_likely_wipe(enc: &CombatEncounter) -> bool {
    // If all_players_dead is set, it's definitely a wipe
    if enc.roster.all_players_dead {
        return true;
    }

    // For boss encounters with kill targets defined
    if let Some(def_idx) = enc.active_boss_idx() {
        let def = &enc.boss_definitions()[def_idx];
        let kill_target_ids: HashSet<i64> = def.kill_targets().flat_map(|e| e.ids.iter().copied()).collect();

        if !kill_target_ids.is_empty() {
            // Find all NPC instances that match kill target class IDs
            let kill_target_instances: Vec<_> = enc
                .roster
                .npcs
                .values()
                .filter(|npc| kill_target_ids.contains(&npc.class_id))
                .collect();

            // If we've seen kill targets and any are still alive, it's a wipe
            if !kill_target_instances.is_empty() {
                // Consider a kill target dead if either:
                // - is_dead flag is set (received death event), OR
                // - current_hp <= 0 (handles game race condition where death event is never logged)
                let all_kill_targets_dead = kill_target_instances
                    .iter()
                    .all(|npc| npc.is_dead || npc.current_hp <= 0);
                return !all_kill_targets_dead;
            }
        }
    }

    // Fall back to all_players_dead for non-boss encounters
    false
}

/// Whether the active boss's victory trigger may fire right now: it has
/// one, it applies to this difficulty (an unknown difficulty counts), its
/// `victory_conditions` hold, and a `wipe_revokes_victory` boss hasn't wiped.
pub fn victory_trigger_armed(enc: &CombatEncounter) -> bool {
    let Some(boss) = enc.active_boss_definition() else {
        return false;
    };
    if boss.victory_trigger.is_none() {
        return false;
    }
    // The effects this boss sheds while it resets must not read as a kill
    if boss.wipe_revokes_victory && enc.roster.all_players_dead {
        return false;
    }
    if !boss.victory_trigger_difficulties.is_empty() {
        let matches = enc
            .ident
            .difficulty
            .as_ref()
            .map(|d| {
                boss.victory_trigger_difficulties
                    .iter()
                    .any(|vd| d.matches_config_key(vd))
            })
            .unwrap_or(true);
        if !matches {
            return false;
        }
    }
    boss.victory_conditions.is_empty() || mechanics::evaluate_conditions(enc, &boss.victory_conditions)
}

/// Whether the victory trigger fired, counting a `combat_end` branch as
/// firing when the pull ends with the trigger armed (e.g. every attractor
/// dead). Only meaningful once the encounter has ended, which is the only
/// time success is decided.
pub fn victory_reached(enc: &CombatEncounter) -> bool {
    enc.lifecycle.victory_triggered
        || (enc
            .active_boss_definition()
            .and_then(|b| b.victory_trigger.as_ref())
            .is_some_and(|t| t.contains_combat_end())
            && victory_trigger_armed(enc))
}

/// A wipe after the victory trigger takes the victory back on bosses that opt in.
pub fn revoke_victory_on_wipe(enc: &mut CombatEncounter) {
    if enc.roster.all_players_dead && enc.lifecycle.victory_triggered && enc.ident.wipe_revokes_victory() {
        enc.lifecycle.victory_triggered = false;
        enc.lifecycle.victory_triggered_at = None;
    }
}
