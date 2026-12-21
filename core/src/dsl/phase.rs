//! Phase definitions for boss encounters
//!
//! Phases represent distinct stages of a boss fight with different mechanics.

use crate::game_data::Difficulty;

pub use baras_types::PhaseDefinition;

// Re-export Trigger as PhaseTrigger for backward compatibility during migration
pub use super::triggers::Trigger as PhaseTrigger;

pub(crate) trait PhaseDefinitionExt {
    /// Whether this phase should be evaluated at all for the given encounter
    /// difficulty: folds the `enabled` flag and the `difficulties` gate.
    fn is_active_for(&self, difficulty: Option<Difficulty>) -> bool;
}

impl PhaseDefinitionExt for PhaseDefinition {
    fn is_active_for(&self, difficulty: Option<Difficulty>) -> bool {
        self.enabled
            && (self.difficulties.is_empty()
                || difficulty.is_some_and(|d| self.difficulties.iter().any(|key| d.matches_config_key(key))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::{BossEncounterDefinitionExt, Trigger};

    fn phase(id: &str, enabled: bool, difficulties: &[&str], trigger: Trigger) -> PhaseDefinition {
        PhaseDefinition {
            id: id.to_string(),
            name: id.to_string(),
            enabled,
            display_text: None,
            note: None,
            start_trigger: trigger,
            end_trigger: None,
            preceded_by: None,
            conditions: vec![],
            counter_condition: None,
            resets_counters: vec![],
            difficulties: difficulties.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn is_active_for_folds_enabled_and_difficulty() {
        let any = phase("any", true, &[], Trigger::CombatStart);
        assert!(any.is_active_for(None));
        assert!(any.is_active_for(Some(Difficulty::Story8)));

        let master = phase("master", true, &["master"], Trigger::CombatStart);
        assert!(master.is_active_for(Some(Difficulty::Master8)));
        assert!(!master.is_active_for(Some(Difficulty::Story8)));
        assert!(!master.is_active_for(None), "scoped phase needs a known difficulty");

        let disabled = phase("off", false, &[], Trigger::CombatStart);
        assert!(!disabled.is_active_for(Some(Difficulty::Master8)));
    }

    #[test]
    fn initial_phase_respects_difficulty_and_enabled() {
        let def = crate::dsl::BossEncounterDefinition {
            phases: vec![
                phase("disabled_cs", false, &[], Trigger::CombatStart),
                phase("story_cs", true, &["story"], Trigger::CombatStart),
                phase("master_cs", true, &["master"], Trigger::CombatStart),
            ],
            ..Default::default()
        };

        assert_eq!(
            def.initial_phase(Some(Difficulty::Story8)).map(|p| p.id.as_str()),
            Some("story_cs")
        );
        assert_eq!(
            def.initial_phase(Some(Difficulty::Master16)).map(|p| p.id.as_str()),
            Some("master_cs")
        );
        assert_eq!(def.initial_phase(Some(Difficulty::Veteran8)), None);
        assert_eq!(def.initial_phase(None), None);
    }
}
