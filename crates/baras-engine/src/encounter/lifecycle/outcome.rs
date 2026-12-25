use hashbrown::HashSet;

use crate::encounter::lifecycle::EndReason;
use crate::encounter::{CombatEncounter, PvpOutcome, mechanics};
use crate::game_data::PvpAreaKind;

/// Called once the encounter has ended. A boss with a victory trigger succeeds only if it fired (a `combat_end`
/// branch counts when its conditions hold now), when the trigger applies to this difficulty.
pub fn determine_success(encounter: &CombatEncounter) -> bool {
    // How the pull ended can settle it before the encounter state is asked
    match encounter.lifecycle.ended {
        Some(EndReason::Pvp { success }) => return success,
        Some(EndReason::Reset) => return false,
        _ if encounter.lifecycle.ended_as_wipe() => return false,
        _ => {}
    }

    // Arena rounds: only a friendly-team wipe fails; a win or an undetermined round count as success.
    if encounter.pvp_kind() == Some(PvpAreaKind::Arena) {
        return encounter.pvp.arena_outcome != Some(PvpOutcome::Loss);
    }

    if let Some(idx) = encounter.active_boss_idx() {
        let def = &encounter.boss_definitions()[idx];
        if def.victory_trigger.is_some() {
            // Empty victory_trigger_difficulties applies to all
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
                    .unwrap_or(false)
            };

            if trigger_applies {
                return victory_reached(encounter);
            }
        }
    }

    // A training dummy parse is a kill only once a dummy is down: leaving combat early (or dying to reset it) is
    // abandoned. The death line is logged after ExitCombat, so the dummy's HP decides it too.
    let mut dummies = encounter.roster.training_dummies().peekable();
    if dummies.peek().is_some() {
        return !encounter.roster.all_players_dead && dummies.any(|npc| npc.is_dead || npc.current_hp <= 0);
    }

    !is_likely_wipe(encounter)
}

/// Any kill target alive = wipe; without kill targets, falls back to all_players_dead.
pub fn is_likely_wipe(enc: &CombatEncounter) -> bool {
    if enc.roster.all_players_dead {
        return true;
    }

    if let Some(def_idx) = enc.active_boss_idx() {
        let def = &enc.boss_definitions()[def_idx];
        let kill_target_ids: HashSet<i64> = def.kill_targets().flat_map(|e| e.ids.iter().copied()).collect();

        if !kill_target_ids.is_empty() {
            let kill_target_instances: Vec<_> = enc
                .roster
                .npcs
                .values()
                .filter(|npc| kill_target_ids.contains(&npc.class_id))
                .collect();

            if !kill_target_instances.is_empty() {
                // current_hp <= 0 counts as dead: the game sometimes never logs the death event
                let all_kill_targets_dead = kill_target_instances
                    .iter()
                    .all(|npc| npc.is_dead || npc.current_hp <= 0);
                return !all_kill_targets_dead;
            }
        }
    }

    false
}

/// It has one, it applies to this difficulty (unknown counts), its `victory_conditions` hold, and a
/// `wipe_revokes_victory` boss hasn't wiped.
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

/// A `combat_end` branch counts as firing when the pull ends with the trigger armed (e.g. every attractor dead). Only
/// meaningful once the encounter has ended.
pub fn victory_reached(enc: &CombatEncounter) -> bool {
    enc.lifecycle.victory_triggered
        || (enc
            .active_boss_definition()
            .and_then(|b| b.victory_trigger.as_ref())
            .is_some_and(|t| t.contains_combat_end())
            && victory_trigger_armed(enc))
}

pub fn revoke_victory_on_wipe(enc: &mut CombatEncounter) {
    if enc.roster.all_players_dead && enc.lifecycle.victory_triggered && enc.ident.wipe_revokes_victory() {
        enc.lifecycle.victory_triggered = false;
        enc.lifecycle.victory_triggered_at = None;
    }
}
