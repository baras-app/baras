use std::collections::BTreeMap;

use baras_types::history::PullDeath;

use super::{AreaView, PvpView};
use crate::combat_log::EntityType;
use crate::context::{GameTime, resolve};
use crate::dsl::{BossEncounterDefinition, PhaseDefinition};
use crate::encounter::challenges::live_challenges;
use crate::encounter::metrics::{EntityMetrics, IncomingDamageRow, PlayerMetrics, calculate_entity_metrics};
use crate::encounter::roster::{boss_health, death_list, npc_states, player_states};
use crate::encounter::summary::{boss_name, classify_encounter, phases_seen};
use crate::encounter::{
    CombatEncounter, EncounterState, LiveChallenge, NpcState, OverlayHealthEntry, PhaseType, PlayerState,
};
use crate::game_data::{BossInfo, Difficulty};
use crate::state::SessionCache;

/// A fight as it stands now, or as it ended
#[derive(Clone, Copy)]
pub struct FightView<'a> {
    cache: &'a SessionCache,
    encounter: &'a CombatEncounter,
    now: GameTime,
    last_line_at: GameTime,
}

/// A phase the fight entered
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenPhase<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Seconds into the fight
    pub at_secs: f32,
}

/// Counted for the definitions that ask for it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectStacks<'a> {
    pub effect_id: i64,
    pub effect_name: &'a str,
    pub entity_id: i64,
    pub stacks: u8,
}

impl<'a> FightView<'a> {
    pub(super) fn new(
        cache: &'a SessionCache,
        encounter: &'a CombatEncounter,
        now: GameTime,
        last_line_at: GameTime,
    ) -> Self {
        Self {
            cache,
            encounter,
            now,
            last_line_at,
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Which fight
    // ═══════════════════════════════════════════════════════════════════════

    pub fn encounter_id(&self) -> u64 {
        self.encounter.id
    }

    /// The same as in its summary: "Brontes - 3", "Raid Trash 4"
    pub fn name(&self) -> String {
        let history = &self.cache.encounter_history;
        let mut summaries = history.summaries().iter();
        if self.is_over()
            && let Some(summary) = summaries.rfind(|summary| summary.encounter_id == self.encounter.id)
        {
            return summary.display_name.clone();
        }
        let area = self.area();
        let (kind, boss) = self.classify();
        history.next_name(kind, boss_name(self.encounter, boss), area.id, area.name)
    }

    pub fn kind(&self) -> PhaseType {
        self.classify().0
    }

    fn classify(&self) -> (PhaseType, Option<&'static BossInfo>) {
        let area = self.area();
        classify_encounter(self.encounter, area.id, area.difficulty_id)
    }

    /// Where it takes place: the player can be elsewhere by now
    pub fn area(&self) -> AreaView<'a> {
        let ident = &self.encounter.ident;
        let current = AreaView::new(&self.cache.current_area);
        let entered_at_line = ident.area_entered_line.or(current.entered_at_line);
        let difficulty_id = ident.difficulty_id.unwrap_or(current.difficulty_id);
        AreaView {
            id: ident.area_id.unwrap_or(current.id),
            name: ident.area_name.as_deref().unwrap_or(current.name),
            difficulty: Difficulty::from_difficulty_id(difficulty_id),
            difficulty_id,
            difficulty_name: ident.difficulty_name.as_deref().unwrap_or(current.difficulty_name),
            entered_at: current
                .entered_at
                .filter(|_| entered_at_line == current.entered_at_line),
            entered_at_line,
            server: current.server,
        }
    }

    /// `None` for trash, and until the boss shows up in the log
    pub fn boss(&self) -> Option<&'a BossEncounterDefinition> {
        self.encounter.active_boss_definition().map(|boss| &boss.def)
    }

    /// Also of a boss without a definition
    pub fn boss_name(&self) -> Option<&'a str> {
        boss_name(self.encounter, self.classify().1)
    }

    /// Numbers of its first and last line so far, for cutting it out of the log
    pub fn lines(&self) -> Option<(u64, u64)> {
        let metrics = &self.encounter.metrics;
        metrics.first_event_line.zip(metrics.last_event_line)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Time
    // ═══════════════════════════════════════════════════════════════════════

    pub fn started_at(&self) -> Option<GameTime> {
        self.encounter.lifecycle.enter_combat_time.map(GameTime::from_log)
    }

    /// Already set in the grace window after combat, which a fight that goes on can take back
    pub fn ended_at(&self) -> Option<GameTime> {
        self.encounter.lifecycle.effective_end_time().map(GameTime::from_log)
    }

    /// False in the grace window
    pub fn is_in_combat(&self) -> bool {
        self.encounter.lifecycle.state == EncounterState::InCombat
    }

    /// Nothing can change it anymore. `Engine::finished_fight` has its summary
    pub fn is_over(&self) -> bool {
        self.encounter.id != self.cache.current_encounter().id
    }

    /// Stands still in the grace window after combat
    pub fn elapsed_secs(&self) -> f32 {
        self.encounter
            .lifecycle
            .compute_combat_time_secs(self.now.naive())
            .unwrap_or(0.0)
    }

    /// As in its summary, and what everything per second is over. A clock shows its whole seconds
    pub fn duration_ms(&self) -> i64 {
        self.encounter.lifecycle.duration_ms(self.now.naive()).unwrap_or(0)
    }

    /// The clock its timers and phases go by. Runs on after a kill, as long as the raid is in combat
    pub fn combat_secs(&self) -> f32 {
        self.encounter.lifecycle.combat_time_secs
    }

    pub fn last_damage_at(&self) -> Option<GameTime> {
        self.encounter.lifecycle.last_damage_time.map(GameTime::from_log)
    }

    /// When the definition's victory trigger fired
    pub fn victory_at(&self) -> Option<GameTime> {
        self.encounter.lifecycle.victory_triggered_at.map(GameTime::from_log)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Mechanics
    // ═══════════════════════════════════════════════════════════════════════

    /// Definition id
    pub fn phase(&self) -> Option<&'a str> {
        self.encounter.mechanics.phase()
    }

    pub fn phase_name(&self) -> Option<&'a str> {
        Some(self.phase_definition(self.phase()?)?.name.as_str())
    }

    /// Since it began; 0 without one
    pub fn phase_secs(&self) -> f32 {
        self.encounter.mechanics.phase_duration_secs(self.now.naive())
    }

    /// In the order entered, with the one going on. One entered twice is there twice
    pub fn phases(&self) -> Vec<SeenPhase<'a>> {
        phases_seen(self.encounter)
            .map(|(id, at_secs)| SeenPhase {
                id: id.as_str(),
                name: self
                    .phase_definition(id)
                    .map_or(id.as_str(), |phase| phase.name.as_str()),
                at_secs: *at_secs,
            })
            .collect()
    }

    /// Seconds spent in each phase, without the time since the last one began
    pub fn phase_totals(&self) -> BTreeMap<&'a str, f32> {
        let totals = self.encounter.challenges.phase_durations();
        totals.iter().map(|(id, secs)| (id.as_str(), *secs)).collect()
    }

    fn phase_definition(&self, id: &str) -> Option<&'a PhaseDefinition> {
        self.boss()?.phases.iter().find(|phase| phase.id == id)
    }

    /// 0 for one that has not moved
    pub fn counter(&self, id: &str) -> u32 {
        self.encounter.mechanics.get_counter(id)
    }

    /// The boss's, by id
    pub fn counters(&self) -> BTreeMap<&'a str, u32> {
        let defined = self.boss().into_iter().flat_map(|boss| &boss.counters);
        let mut counters: BTreeMap<_, _> = defined.map(|counter| (counter.id.as_str(), 0)).collect();
        let moved = &self.encounter.mechanics.counters;
        counters.extend(moved.iter().map(|(id, value)| (id.as_str(), *value)));
        counters
    }

    pub fn effect_stacks(&self) -> Vec<EffectStacks<'a>> {
        let effects = self.encounter.mechanics.effect_stacks.iter();
        let mut stacks: Vec<_> = effects
            .flat_map(|(&effect_id, (name, entities))| {
                entities.iter().map(move |(&entity_id, &stacks)| EffectStacks {
                    effect_id,
                    effect_name: resolve(*name),
                    entity_id,
                    stacks,
                })
            })
            .collect();
        stacks.sort_unstable_by_key(|s| (s.effect_id, s.entity_id));
        stacks
    }

    /// Those with a value so far
    pub fn challenges(&self) -> Vec<LiveChallenge<'a>> {
        // Not `now`: durations stand still while nothing is logged
        let until = self.encounter.lifecycle.exit_combat_time;
        let until = until.unwrap_or(self.last_line_at.naive());
        live_challenges(self.encounter, self.area().difficulty_id, until)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Who is in it
    // ═══════════════════════════════════════════════════════════════════════

    /// Everybody seen, in the order they showed up
    pub fn npcs(&self) -> Vec<NpcState<'a>> {
        npc_states(self.encounter, &self.cache.player_disciplines)
    }

    /// Of `npcs` those on our boss health overlay: `NpcState::in_boss_health`
    pub fn boss_health(&self) -> Vec<OverlayHealthEntry> {
        boss_health(self.encounter, &self.cache.player_disciplines)
    }

    /// Health, targets and the rest; `players` has their numbers. In the order they showed up
    pub fn player_states(&self) -> Vec<PlayerState<'a>> {
        player_states(self.encounter, &self.cache.player_disciplines, self.cache.player.id)
    }

    /// Of players, in order, up to the end of combat: after a kill (`victory_at`) that can be later than the fight's end
    pub fn deaths(&self) -> Vec<PullDeath> {
        death_list(self.encounter)
    }

    /// Stays true once it was
    pub fn all_players_dead(&self) -> bool {
        self.encounter.roster.all_players_dead
    }

    /// Players casting a revive that works in combat
    pub fn battle_rez_casters(&self) -> &'a [i64] {
        &self.encounter.revives.battle_rez_casters
    }

    pub fn pvp(&self) -> Option<PvpView<'a>> {
        PvpView::new(self.cache, self.encounter)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Numbers
    // ═══════════════════════════════════════════════════════════════════════

    /// Of players, companions and NPCs. Most damage per second first
    pub fn metrics(&self) -> Vec<EntityMetrics> {
        calculate_entity_metrics(
            self.encounter,
            &self.cache.player_disciplines,
            self.cache.player.id,
            self.now.naive(),
        )
        .unwrap_or_default()
    }

    /// The players of `metrics`
    pub fn players(&self) -> Vec<PlayerMetrics> {
        self.metrics()
            .iter()
            .filter(|m| m.entity_type == EntityType::Player)
            .map(|m| m.to_player_metrics())
            .collect()
    }

    /// Who hurts the player who logs, by the last seconds (`INCOMING_DAMAGE_WINDOW_SECS`). In a summary the rate is over
    /// the whole fight
    pub fn incoming_damage(&self) -> Vec<IncomingDamageRow> {
        let rows = self.encounter.metrics.incoming_damage.snapshot(self.now.naive());
        rows.into_iter()
            .filter_map(|(entity_id, rate, total)| {
                Some(IncomingDamageRow {
                    entity_id,
                    name: resolve(self.encounter.roster.get_entity_name(entity_id)?).to_string(),
                    rate,
                    total,
                })
            })
            .collect()
    }
}
