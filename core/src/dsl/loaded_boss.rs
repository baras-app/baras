//! A boss definition as the runtime holds it: the shared definition plus what the loader derives

use std::ops::Deref;
use std::path::{Path, PathBuf};

use hashbrown::HashSet;

use super::{BossEncounterDefinition, Condition};
use crate::timers::reactive::model_path_for;

#[derive(Debug, Clone)]
pub struct LoadedBoss {
    pub def: BossEncounterDefinition,
    all_npc_ids: HashSet<i64>,
    /// Generated boss model beside the definition file, when one ships (set by the loader)
    pub model_path: Option<PathBuf>,
}

impl LoadedBoss {
    /// Index the definition's NPC ids and log triggers that can never fire
    pub fn new(def: BossEncounterDefinition) -> Self {
        validate_triggers(&def);
        Self {
            all_npc_ids: def.all_entity_ids().collect(),
            def,
            model_path: None,
        }
    }

    pub(crate) fn with_model_path(mut self, model_path: Option<PathBuf>) -> Self {
        self.model_path = model_path;
        self
    }

    /// The bosses of one encounter file, each with the boss model that ships beside it
    pub fn for_file(bosses: Vec<BossEncounterDefinition>, file_path: &Path) -> Vec<Self> {
        let model_path = Some(model_path_for(file_path)).filter(|p| p.exists());
        bosses
            .into_iter()
            .map(|def| Self::new(def).with_model_path(model_path.clone()))
            .collect()
    }

    /// Check if any entity in this encounter has the given NPC class ID
    pub(crate) fn matches_npc_id(&self, npc_id: i64) -> bool {
        self.all_npc_ids.contains(&npc_id)
    }
}

impl Deref for LoadedBoss {
    type Target = BossEncounterDefinition;

    fn deref(&self) -> &BossEncounterDefinition {
        &self.def
    }
}

impl From<BossEncounterDefinition> for LoadedBoss {
    fn from(def: BossEncounterDefinition) -> Self {
        Self::new(def)
    }
}

/// Validate that triggers are used in supported contexts.
/// Logs warnings for trigger/system combinations that will silently never fire.
fn validate_triggers(def: &BossEncounterDefinition) {
    // Validate counter triggers
    for counter in &def.counters {
        let triggers: &[(&str, &crate::dsl::Trigger)] =
            &[("increment_on", &counter.increment_on), ("reset_on", &counter.reset_on)];
        for (field, trigger) in triggers {
            if let Some(kind) = trigger.contains_unsupported_for_counters_phases() {
                tracing::warn!(
                    boss = %def.id,
                    counter = %counter.id,
                    field = %field,
                    trigger_type = %kind,
                    "Counter trigger type is not supported (only works for timers) and will never fire"
                );
            }
        }
        if let Some(ref dec_trigger) = counter.decrement_on
            && let Some(kind) = dec_trigger.contains_unsupported_for_counters_phases()
        {
            tracing::warn!(
                boss = %def.id,
                counter = %counter.id,
                field = "decrement_on",
                trigger_type = %kind,
                "Counter trigger type is not supported (only works for timers) and will never fire"
            );
        }
    }

    // Validate phase triggers
    for phase in &def.phases {
        if let Some(kind) = phase.start_trigger.contains_unsupported_for_counters_phases() {
            tracing::warn!(
                boss = %def.id,
                phase = %phase.id,
                field = "start_trigger",
                trigger_type = %kind,
                "Phase trigger type is not supported (only works for timers) and will never fire"
            );
        }
        if let Some(ref end_trigger) = phase.end_trigger
            && let Some(kind) = end_trigger.contains_unsupported_for_counters_phases()
        {
            tracing::warn!(
                boss = %def.id,
                phase = %phase.id,
                field = "end_trigger",
                trigger_type = %kind,
                "Phase trigger type is not supported (only works for timers) and will never fire"
            );
        }
    }

    // Validate victory trigger
    if let Some(ref trigger) = def.victory_trigger
        && let Some(kind) = trigger.contains_unsupported_for_victory()
    {
        tracing::warn!(
            boss = %def.id,
            field = "victory_trigger",
            trigger_type = %kind,
            "Victory trigger type is not supported and will never fire"
        );
    }

    if def.hold_combat_until_victory && def.victory_trigger.is_none() {
        tracing::warn!(
            boss = %def.id,
            "hold_combat_until_victory without a victory_trigger never releases the pull"
        );
    }

    for name in def.victory_conditions.iter().flat_map(Condition::entity_names) {
        if !def.entities.iter().any(|e| e.name == name) {
            tracing::warn!(
                boss = %def.id,
                field = "victory_conditions",
                entity = %name,
                "names no entity of this boss"
            );
        }
    }

    // Validate shield triggers
    for entity in &def.entities {
        for shield in &entity.shields {
            for (field, trigger) in [
                ("start_trigger", &shield.start_trigger),
                ("end_trigger", &shield.end_trigger),
            ] {
                if let Some(kind) = trigger.contains_unsupported_for_shields() {
                    tracing::warn!(
                        boss = %def.id,
                        entity = %entity.name,
                        shield = %shield.label,
                        field = %field,
                        trigger_type = %kind,
                        "Shield trigger type will never fire (CombatStart/TimeElapsed are not evaluated for shields)"
                    );
                }
            }
        }
    }
}
