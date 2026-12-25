use crate::encounter::lifecycle::EndReason;
use crate::encounter::{CombatEncounter, PvpOutcome, mechanics};
use crate::game_data::{PvpAreaKind, Unknown};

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

    // A log without its area line: the kill targets decide, although the trigger is armed
    if encounter.ident.victory_trigger_applies(Unknown::Refused) {
        return victory_reached(encounter);
    }

    // A training dummy parse is a kill only once a dummy is down: leaving combat early (or dying to reset it) is
    // abandoned. The death line is logged after ExitCombat, so the dummy's HP decides it too.
    let mut dummies = encounter.roster.training_dummies().peekable();
    if dummies.peek().is_some() {
        return !encounter.roster.all_players_dead && dummies.any(|npc| npc.is_down());
    }

    !is_likely_wipe(encounter)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KillTargets {
    /// The boss has none, or none was seen
    None,
    Alive,
    Dead,
}

/// Runs per event, so it scans the definition directly instead of collecting a set
pub(super) fn kill_targets(enc: &CombatEncounter) -> KillTargets {
    let Some(boss) = enc.active_boss_definition() else {
        return KillTargets::None;
    };
    let mut seen = enc
        .roster
        .npcs
        .values()
        .filter(|npc| boss.kill_targets().any(|e| e.ids.contains(&npc.class_id)))
        .peekable();
    if seen.peek().is_none() {
        KillTargets::None
    } else if seen.all(|npc| npc.is_down()) {
        KillTargets::Dead
    } else {
        KillTargets::Alive
    }
}

/// Any kill target alive = wipe; without kill targets, falls back to all_players_dead.
pub fn is_likely_wipe(enc: &CombatEncounter) -> bool {
    enc.roster.all_players_dead || kill_targets(enc) == KillTargets::Alive
}

/// It has one, it applies to this difficulty (unknown counts), its `victory_conditions` hold, and a
/// `wipe_revokes_victory` boss hasn't wiped.
pub fn victory_trigger_armed(enc: &CombatEncounter) -> bool {
    let Some(boss) = enc.active_boss_definition() else {
        return false;
    };
    if !enc.ident.victory_trigger_applies(Unknown::Allowed) {
        return false;
    }
    // The effects this boss sheds while it resets must not read as a kill
    if boss.wipe_revokes_victory && enc.roster.all_players_dead {
        return false;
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
