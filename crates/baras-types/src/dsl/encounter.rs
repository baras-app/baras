use serde::{Deserialize, Serialize};

use crate::{
    BossTimerDefinition, ChallengeDefinition, Condition, CounterDefinition, EntityDefinition, MapDefinition,
    PhaseDefinition, Trigger,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AreaType {
    #[default]
    Operation,
    // Until 2026.12 the app wrote the aliases into the area files it created
    #[serde(alias = "flahpoint")]
    Flashpoint,
    /// Shorter than a flashpoint
    #[serde(alias = "upriing")]
    Uprising,
    #[serde(alias = "lair_bo")]
    LairBoss,
    TrainingDummy,
    OpenWorld,
}

impl AreaType {
    pub fn to_category(&self) -> &'static str {
        match self {
            AreaType::Operation => "operations",
            AreaType::Flashpoint => "flashpoints",
            AreaType::Uprising => "uprisings",
            AreaType::LairBoss => "lair_bosses",
            AreaType::TrainingDummy => "other",
            AreaType::OpenWorld => "open_world",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Boss Encounter Definition
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BossEncounterDefinition {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,

    /// Disabled bosses are skipped for detection and timer loading
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,

    /// Populated from the [area] header in consolidated format
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area_name: String,

    /// Primary matching key. Populated from the [area] header in consolidated format
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_i64")]
    pub area_id: i64,

    /// Populated from the [area] header in consolidated format
    #[serde(default)]
    pub area_type: AreaType,

    /// Empty = all
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,
    #[serde(default, alias = "entity", skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<EntityDefinition>,

    /// Replaces entity-ID detection. Supports effect_applied, effect_removed, ability_cast, damage_taken,
    /// threat_modified
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger: Option<Trigger>,

    /// Activates this boss if none was detected this long after combat start (Dxun 3: Dxun 2's threat value never
    /// appears)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger_fallback_secs: Option<f32>,
    #[serde(default, alias = "map", skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<MapDefinition>,

    /// Map pages this boss is drawn on without own `maps` (`just bake-boss-maps`); empty = every page
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_pages: Vec<String>,

    // ─── Mechanics ───────────────────────────────────────────────────────────
    #[serde(default, alias = "phase", skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<PhaseDefinition>,
    #[serde(default, alias = "counter", skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterDefinition>,
    #[serde(default, rename = "timer", skip_serializing_if = "Vec::is_empty")]
    pub timers: Vec<BossTimerDefinition>,
    #[serde(default, alias = "challenge", skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeDefinition>,

    // ─── Notes ────────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,

    // ─── Victory Trigger (for special encounters) ────────────────────────────
    /// Kill only if this fired; kill targets no longer decide. A `combat_end` branch fires once the encounter ended for
    /// good
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub victory_trigger: Option<Trigger>,

    /// ExitCombat, inactivity and re-entering combat don't end the pull (medcenter revive or full wipe do). Coratanni's
    /// ships
    #[serde(
        default,
        alias = "has_victory_trigger",
        skip_serializing_if = "crate::serde_defaults::is_false"
    )]
    pub hold_combat_until_victory: bool,

    /// Empty = all
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub victory_trigger_difficulties: Vec<String>,

    /// Nobody standing is a wipe whatever fired (Ultimate Hunter casts a raid kill at his floor). Off where a raid may
    /// die after a real kill
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub wipe_revokes_victory: bool,

    /// AND'd
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub victory_conditions: Vec<Condition>,

    // ─── Parsely ─────────────────────────────────────────────────────────────
    /// Boss slug on parsely.io (`/api/names`), for percentile ratings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely_slug: Option<String>,

    // ─── Final Boss ──────────────────────────────────────────────────────────
    /// Killing it stops the operations timer
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_final_boss: bool,

    /// Deaths nothing explains are /stuck (mass deaths within 2s excepted)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,

    /// Hateful/Dreadful Entity: not part of a clear or the boss total
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_optional_boss: bool,
}

impl Default for BossEncounterDefinition {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            area_name: String::new(),
            area_id: 0,
            area_type: AreaType::default(),
            difficulties: Vec::new(),
            entities: Vec::new(),
            encounter_trigger: None,
            encounter_trigger_fallback_secs: None,
            maps: Vec::new(),
            map_pages: Vec::new(),
            phases: Vec::new(),
            counters: Vec::new(),
            timers: Vec::new(),
            challenges: Vec::new(),
            notes: None,
            victory_trigger: None,
            hold_combat_until_victory: false,
            victory_trigger_difficulties: Vec::new(),
            wipe_revokes_victory: false,
            victory_conditions: Vec::new(),
            is_final_boss: false,
            unexplained_deaths_are_stuck: false,
            parsely_slug: None,
            is_optional_boss: false,
        }
    }
}

impl BossEncounterDefinition {
    // ─── Entity Roster Methods ───────────────────────────────────────────────

    pub fn entity_for_id(&self, id: i64) -> Option<&EntityDefinition> {
        self.entities.iter().find(|e| e.ids.contains(&id))
    }

    pub fn encounter_trigger_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.triggers_encounter())
            .flat_map(|e| e.ids.iter().copied())
    }

    pub fn boss_npc_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.is_boss)
            .flat_map(|e| e.ids.iter().copied())
    }

    pub fn all_entity_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities.iter().flat_map(|e| e.ids.iter().copied())
    }

    pub fn kill_targets(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.is_kill_target())
    }

    // ─── Phase/Counter Methods ───────────────────────────────────────────────

    pub fn needs_timer_snapshot(&self) -> bool {
        let timer_conds = self.timers.iter().flat_map(|t| t.conditions.iter());
        let phase_conds = self.phases.iter().flat_map(|p| p.conditions.iter());
        let victory_conds = self.victory_conditions.iter();

        timer_conds
            .chain(phase_conds)
            .chain(victory_conds)
            .any(|c| c.uses_timer_time_remaining())
    }

    /// Transitive closure over timer chains and movers from phase, counter, shield and victory triggers and `TimerTimeRemaining`
    /// conditions
    pub fn phase_relevant_timer_ids(&self) -> std::collections::HashSet<String> {
        use std::collections::HashSet;

        let mut relevant: HashSet<String> = HashSet::new();

        for phase in &self.phases {
            phase.start_trigger.collect_timer_refs(&mut relevant);
            if let Some(ref end) = phase.end_trigger {
                end.collect_timer_refs(&mut relevant);
            }
        }

        for counter in &self.counters {
            counter.increment_on.collect_timer_refs(&mut relevant);
            if let Some(ref dec) = counter.decrement_on {
                dec.collect_timer_refs(&mut relevant);
            }
            counter.reset_on.collect_timer_refs(&mut relevant);
        }

        if let Some(ref vt) = self.victory_trigger {
            vt.collect_timer_refs(&mut relevant);
        }

        for shield in self.entities.iter().flat_map(|e| &e.shields) {
            shield.start_trigger.collect_timer_refs(&mut relevant);
            shield.end_trigger.collect_timer_refs(&mut relevant);
        }

        for phase in &self.phases {
            for cond in &phase.conditions {
                Self::collect_condition_timer_refs(cond, &mut relevant);
            }
        }
        for counter_cond in self.victory_conditions.iter() {
            Self::collect_condition_timer_refs(counter_cond, &mut relevant);
        }

        // Also follow timer conditions: a referenced timer that isn't loaded makes its condition always fail in the
        // parse worker
        let mut prev_size = 0;
        while relevant.len() != prev_size {
            prev_size = relevant.len();
            let mut new_refs: HashSet<String> = HashSet::new();

            for timer in &self.timers {
                if timer.moves_timer.iter().any(|id| relevant.contains(id)) {
                    new_refs.insert(timer.id.clone());
                }
                if relevant.contains(&timer.id) {
                    timer.trigger.collect_timer_refs(&mut new_refs);
                    if let Some(ref cancel) = timer.cancel_trigger {
                        cancel.collect_timer_refs(&mut new_refs);
                    }
                    if let Some(ref chain) = timer.chains_to {
                        new_refs.insert(chain.clone());
                    }
                    for cond in &timer.conditions {
                        Self::collect_condition_timer_refs(cond, &mut new_refs);
                    }
                }
            }

            relevant.extend(new_refs);
        }

        relevant
    }

    /// Must be empty: model-driven ends may only follow game events, and nothing may hang off them
    pub fn dynamic_timer_conflicts(&self) -> Vec<&str> {
        if self.timers.iter().all(|t| t.wait_for_ability.is_empty()) {
            return Vec::new();
        }
        let timer_refs = |t: &BossTimerDefinition| {
            let mut refs = std::collections::HashSet::new();
            t.trigger.collect_timer_refs(&mut refs);
            if let Some(cancel) = &t.cancel_trigger {
                cancel.collect_timer_refs(&mut refs);
            }
            refs.extend(t.chains_to.iter().cloned());
            for cond in &t.conditions {
                Self::collect_condition_timer_refs(cond, &mut refs);
            }
            refs
        };
        let mut referenced = self.phase_relevant_timer_ids();
        for t in &self.timers {
            referenced.extend(timer_refs(t).into_iter().filter(|id| *id != t.id));
        }
        self.timers
            .iter()
            .filter(|t| !t.wait_for_ability.is_empty() && (referenced.contains(&t.id) || !timer_refs(t).is_empty()))
            .map(|t| t.id.as_str())
            .collect()
    }

    fn collect_condition_timer_refs(cond: &Condition, out: &mut std::collections::HashSet<String>) {
        match cond {
            Condition::TimerTimeRemaining { timer_id, .. } => {
                out.insert(timer_id.clone());
            }
            Condition::AllOf { conditions } | Condition::AnyOf { conditions } => {
                for c in conditions {
                    Self::collect_condition_timer_refs(c, out);
                }
            }
            Condition::Not { condition } => {
                Self::collect_condition_timer_refs(condition, out);
            }
            _ => {}
        }
    }
}
