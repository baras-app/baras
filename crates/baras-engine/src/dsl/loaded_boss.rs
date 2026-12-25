use std::ops::Deref;
use std::path::{Path, PathBuf};

use hashbrown::HashSet;

use super::loader::{definition_exists, model_path_for};
use super::{BossEncounterDefinition, Condition, CounterCondition, Level, Problem};
use crate::dsl::rules::validate_boss;

#[derive(Debug, Clone)]
pub struct LoadedBoss {
    pub def: BossEncounterDefinition,
    all_npc_ids: HashSet<i64>,
    /// Generated boss model beside the definition file, when one ships (set by the loader)
    pub model_path: Option<PathBuf>,
}

impl LoadedBoss {
    pub fn new(def: BossEncounterDefinition) -> Self {
        Self::from_file(def, Path::new(""))
    }

    fn from_file(mut def: BossEncounterDefinition, file: &Path) -> Self {
        validate_boss(&def, file)
            .iter()
            .filter(|p| p.level == Level::Error || p.code == "never-fires")
            .for_each(Problem::log);
        fold_old_conditions(&mut def);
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

    pub fn for_file(bosses: Vec<BossEncounterDefinition>, file_path: &Path) -> Vec<Self> {
        let model_path = Some(model_path_for(file_path)).filter(|p| definition_exists(p));
        bosses
            .into_iter()
            .map(|def| Self::from_file(def, file_path).with_model_path(model_path.clone()))
            .collect()
    }

    pub(crate) fn matches_npc_id(&self, npc_id: i64) -> bool {
        self.all_npc_ids.contains(&npc_id)
    }
}

/// `phases` and `counter_condition` of older files become conditions here, never in the file the editor saves
fn fold_old_conditions(boss: &mut BossEncounterDefinition) {
    let counter = |old: CounterCondition| Condition::CounterCompare {
        counter_id: old.counter_id,
        operator: old.operator,
        value: old.value,
    };
    for timer in &mut boss.timers {
        let phase_ids = std::mem::take(&mut timer.phases);
        if !phase_ids.is_empty() {
            timer.conditions.push(Condition::PhaseActive { phase_ids });
        }
        timer.conditions.extend(timer.counter_condition.take().map(counter));
    }
    for phase in &mut boss.phases {
        phase.conditions.extend(phase.counter_condition.take().map(counter));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_condition_fields_become_conditions() {
        let boss = LoadedBoss::new(
            toml::from_str(
                r#"
                id = "b"
                name = "B"
                [[timer]]
                id = "t"
                name = "T"
                trigger = { type = "combat_start" }
                phases = ["p2"]
                counter_condition = { counter_id = "adds", operator = "gte", value = 3 }
                conditions = [{ type = "phase_active", phase_ids = ["p1"] }]
                "#,
            )
            .unwrap(),
        );
        let phase = |id: &str| Condition::PhaseActive {
            phase_ids: vec![id.to_string()],
        };
        let adds = Condition::CounterCompare {
            counter_id: "adds".to_string(),
            operator: crate::dsl::ComparisonOp::Gte,
            value: 3,
        };
        assert_eq!(boss.timers[0].conditions, [phase("p1"), phase("p2"), adds]);
        assert!(boss.timers[0].phases.is_empty());
        assert!(boss.timers[0].counter_condition.is_none());
    }
}
