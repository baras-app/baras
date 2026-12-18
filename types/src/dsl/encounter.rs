//! Boss encounter definition types
//!
//! Definitions are loaded from TOML config files and describe boss encounters
//! with their phases, counters, timers, and challenges.

use serde::{Deserialize, Serialize};

use crate::{
    BossTimerDefinition, ChallengeDefinition, Condition, CounterDefinition, EntityDefinition, MapDefinition,
    PhaseDefinition, Trigger,
};

/// Type of content area (used for UI grouping and boss DPS tracking)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaType {
    /// Raid/operation (8 or 16 player)
    #[default]
    Operation,
    /// Flashpoint (4 player)
    Flashpoint,
    /// Uprising (4 player, shorter than a flashpoint)
    Uprising,
    /// World boss / lair boss
    LairBoss,
    /// Training dummy (parsing area)
    TrainingDummy,
    /// Open world content (heroics, dailies, etc.)
    OpenWorld,
}

impl AreaType {
    /// Convert to category string for UI grouping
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

/// Definition of a boss encounter (e.g., "Dread Guard", "Brontes")
/// Uses an entity roster pattern: define NPCs once, reference by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossEncounterDefinition {
    /// Unique identifier (e.g., "apex_vanguard")
    pub id: String,

    /// Display name
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,

    /// Whether this boss definition is enabled.
    /// Disabled bosses are skipped for encounter detection and timer loading.
    /// Useful in custom overlays to completely disable a bundled boss definition.
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,

    /// Area name as it appears in the game log (for display/logging)
    /// E.g., "Dxun - The CI-004 Facility", "Blood Hunt"
    /// In consolidated format, this is populated from the [area] header
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area_name: String,

    /// Area ID from game (primary matching key - more reliable than name)
    /// In consolidated format, this is populated from the [area] header
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_i64")]
    pub area_id: i64,

    /// Content type for this encounter (Operation, Flashpoint, etc.)
    /// In consolidated format, this is populated from the [area] header
    #[serde(default)]
    pub area_type: AreaType,

    /// Difficulties this boss config applies to (empty = all)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,

    /// Entity roster: all NPCs relevant to this encounter
    /// Define once with IDs, reference by name in triggers
    #[serde(default, alias = "entity", skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<EntityDefinition>,

    /// Optional trigger that replaces entity-ID-based encounter detection.
    /// Supported variants: effect_applied, effect_removed, ability_cast, damage_taken, threat_modified.
    /// When absent, detection falls back to entity class ID matching as usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger: Option<Trigger>,

    /// Activates this boss if no boss has been detected within this many seconds of combat start.
    /// Useful for encounters that can only be identified by the absence of another trigger
    /// (e.g. Dxun 3 add rush fires only when Dxun 2's specific threat_modified value never appears).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger_fallback_secs: Option<f32>,

    /// Replay maps: one entry per floor or room the fight uses
    #[serde(default, alias = "map", skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<MapDefinition>,

    /// Images of the area's map pages this boss is fought on (`just bake-boss-maps`).
    /// Without own `maps`, the replay draws the boss on these instead of on
    /// every page of the area; empty = every page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_pages: Vec<String>,

    // ─── Mechanics ───────────────────────────────────────────────────────────
    /// Phase definitions
    #[serde(default, alias = "phase", skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<PhaseDefinition>,

    /// Counter definitions
    #[serde(default, alias = "counter", skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterDefinition>,

    /// Boss-specific timers
    #[serde(default, rename = "timer", skip_serializing_if = "Vec::is_empty")]
    pub timers: Vec<BossTimerDefinition>,

    /// Challenge definitions for tracking metrics
    #[serde(default, alias = "challenge", skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeDefinition>,

    // ─── Notes ────────────────────────────────────────────────────────────────
    /// User notes for this encounter (Markdown formatted)
    /// Displayed on the Notes overlay when this encounter is active
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,

    // ─── Victory Trigger (for special encounters) ────────────────────────────
    /// Decides success: when set, the pull is a kill only if this fired (kill
    /// targets no longer decide it). Fires on a matching event, or for a
    /// `combat_end` branch, once the encounter has ended for good. Pull
    /// boundaries are untouched unless `hold_combat_until_victory` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub victory_trigger: Option<Trigger>,

    /// Keep the pull open until the victory trigger fires: ExitCombat, the
    /// inactivity timeout and re-entering combat don't end it (a medcenter
    /// revive or a full wipe still does). For fights that drop combat mid-pull
    /// (e.g. Coratanni's two ships).
    #[serde(
        default,
        alias = "has_victory_trigger",
        skip_serializing_if = "crate::serde_defaults::is_false"
    )]
    pub hold_combat_until_victory: bool,

    /// Difficulties the victory trigger applies to (empty = all difficulties).
    /// Used for encounters like Trandoshan Squad where victory conditions differ by difficulty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub victory_trigger_difficulties: Vec<String>,

    /// The victory trigger can fire before the fight is settled (the Ultimate
    /// Hunter reaches his health floor, then casts a raid-wide kill): a group
    /// left with nobody standing has wiped, whatever fired before or after.
    /// Off by default, where a group may die after a real kill (e.g. to leave
    /// a combat that adds keep alive).
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub wipe_revokes_victory: bool,

    /// State conditions that must be satisfied for the victory trigger to fire.
    /// Implicitly AND'd — all conditions must be true.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub victory_conditions: Vec<Condition>,

    // ─── Parsely ─────────────────────────────────────────────────────────────
    /// Boss slug on parsely.io (`/api/names`), for percentile ratings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely_slug: Option<String>,

    // ─── Final Boss ──────────────────────────────────────────────────────────
    /// Whether this is the final boss of an operation.
    /// When the final boss is killed, the operations timer is automatically stopped.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_final_boss: bool,

    /// No mechanic on this fight kills without logging damage or naming an NPC,
    /// so a death nothing explains is a /stuck (mass deaths within 2s excepted)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,

    /// Secret / bonus boss (Hateful Entity, Dreadful Entity): not part of a
    /// clear, not counted in the operation's boss total.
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

    /// Get an entity by name (case-insensitive)
    pub fn entity_by_name(&self, name: &str) -> Option<&EntityDefinition> {
        self.entities.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Get the entity that contains a given NPC ID
    pub fn entity_for_id(&self, id: i64) -> Option<&EntityDefinition> {
        self.entities.iter().find(|e| e.ids.contains(&id))
    }

    /// Get all boss entities (is_boss = true) for health bar display
    pub fn boss_entities(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.is_boss)
    }

    /// Get all entities that should show on the HP overlay
    pub fn hp_overlay_entities(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.shows_on_hp_overlay())
    }

    /// Get all NPC IDs that trigger encounter detection
    pub fn encounter_trigger_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.triggers_encounter())
            .flat_map(|e| e.ids.iter().copied())
    }

    /// Get all NPC IDs for boss entities only (for health bar tracking)
    pub fn boss_npc_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.is_boss)
            .flat_map(|e| e.ids.iter().copied())
    }

    /// Get all NPC IDs from all entities (for trigger matching)
    pub fn all_entity_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities.iter().flat_map(|e| e.ids.iter().copied())
    }

    /// Resolve an entity reference to its NPC IDs
    /// Returns None if entity not found
    pub fn resolve_entity_ids(&self, entity_name: &str) -> Option<Vec<i64>> {
        self.entity_by_name(entity_name).map(|e| e.ids.clone())
    }

    /// Get kill target entities
    pub fn kill_targets(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.is_kill_target)
    }

    // ─── Phase/Counter Methods ───────────────────────────────────────────────

    /// Check if this encounter is for the given area
    pub fn matches_area(&self, area_name: &str) -> bool {
        self.area_name.eq_ignore_ascii_case(area_name)
    }

    /// Returns true if any condition on timers, phases, or victory uses `TimerTimeRemaining`.
    pub fn needs_timer_snapshot(&self) -> bool {
        let timer_conds = self.timers.iter().flat_map(|t| t.conditions.iter());
        let phase_conds = self.phases.iter().flat_map(|p| p.conditions.iter());
        let victory_conds = self.victory_conditions.iter();

        timer_conds
            .chain(phase_conds)
            .chain(victory_conds)
            .any(|c| c.uses_timer_time_remaining())
    }

    /// Returns the set of timer IDs needed for phase/counter trigger evaluation.
    ///
    /// This computes the transitive closure: starting from timer IDs directly referenced
    /// by phase triggers, counter triggers, and victory triggers, it follows timer chains
    /// (timer_expires/timer_started in timer triggers and cancel_triggers, plus chains_to)
    /// until no new timer IDs are discovered.
    ///
    /// Also includes timer IDs from `TimerTimeRemaining` conditions on phases and counters.
    pub fn phase_relevant_timer_ids(&self) -> std::collections::HashSet<String> {
        use std::collections::HashSet;

        let mut relevant: HashSet<String> = HashSet::new();

        // Seed: collect timer IDs from phase start/end triggers
        for phase in &self.phases {
            phase.start_trigger.collect_timer_refs(&mut relevant);
            if let Some(ref end) = phase.end_trigger {
                end.collect_timer_refs(&mut relevant);
            }
        }

        // Seed: collect timer IDs from counter triggers
        for counter in &self.counters {
            counter.increment_on.collect_timer_refs(&mut relevant);
            if let Some(ref dec) = counter.decrement_on {
                dec.collect_timer_refs(&mut relevant);
            }
            counter.reset_on.collect_timer_refs(&mut relevant);
        }

        // Seed: collect timer IDs from victory trigger
        if let Some(ref vt) = self.victory_trigger {
            vt.collect_timer_refs(&mut relevant);
        }

        // Seed: collect timer IDs from TimerTimeRemaining conditions
        for phase in &self.phases {
            for cond in &phase.conditions {
                Self::collect_condition_timer_refs(cond, &mut relevant);
            }
        }
        for counter_cond in self.victory_conditions.iter() {
            Self::collect_condition_timer_refs(counter_cond, &mut relevant);
        }

        // Transitive closure: follow timer trigger/cancel/chain references,
        // and timer conditions (e.g. TimerTimeRemaining guards on another
        // timer's active state — that timer must also be loaded or its
        // condition will always fail in the parse worker).
        let mut prev_size = 0;
        while relevant.len() != prev_size {
            prev_size = relevant.len();
            let mut new_refs: HashSet<String> = HashSet::new();

            for timer in &self.timers {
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

    /// Timers with `wait_for_ability` wired to other timers or to encounter state. Must be empty:
    /// their end moves with the model, so they run on game events only (casts, effects, phases, HP)
    /// and nothing may hang off them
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
        // every timer some other timer starts, ends, chains to or checks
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

    /// Extract timer IDs from TimerTimeRemaining conditions (recursive).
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

/// One editable part of a boss encounter, as the Encounter Builder sends it
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "item_type", rename_all = "snake_case")]
pub enum EncounterItem {
    Timer(BossTimerDefinition),
    Phase(PhaseDefinition),
    Counter(CounterDefinition),
    Challenge(ChallengeDefinition),
    Entity(EntityDefinition),
}

impl EncounterItem {
    /// Get the unique identifier for this item.
    /// Most types use `id` field, Entity uses `name`.
    pub fn id(&self) -> &str {
        match self {
            Self::Timer(t) => &t.id,
            Self::Phase(p) => &p.id,
            Self::Counter(c) => &c.id,
            Self::Challenge(c) => &c.id,
            Self::Entity(e) => &e.name,
        }
    }

    /// The `item_type` tag, also the snippet's table name
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Timer(_) => "timer",
            Self::Phase(_) => "phase",
            Self::Counter(_) => "counter",
            Self::Challenge(_) => "challenge",
            Self::Entity(_) => "entity",
        }
    }
}
