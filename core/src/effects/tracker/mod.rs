use std::collections::HashMap;
use std::time::Duration;

use chrono::NaiveDateTime;

use crate::combat_log::EntityType;
use crate::context::{GameClock, IStr};
use crate::encounter::{CombatEncounter, PvpFaction};
use crate::game_data::{Discipline, DisciplineFilter};
use crate::signal_processor::{GameSignal, SignalHandler};

use crate::timers::FiredAlert;

use super::alacrity::AlacrityBuffTracker;
use super::alerts;
use super::filter_ctx::{EntityInfo, FilterCtx};
use super::log_names::LogNames;
use super::modifier_adjust::ModifierAdjustment;
use super::{
    ActiveEffect, AlertTrigger, DefId, DefinitionSet, DisplayTarget, EffectDefinition, EffectKey, RefreshTrigger,
};

mod apply;
mod cast;
mod deferred_refresh;
mod filters;
mod modifiers;
mod pending;
mod queries;
mod refresh;
mod signal;
mod tick;
mod view;

use pending::{AoeRefreshCollecting, PendingAoeRefresh, PendingDotRefresh};
pub use view::{EffectState, EffectView, ViewEntity};

/// After the duration timer expires, `refresh_abilities` can still revive the effect for this long: the
/// timer is a heuristic and the in-game buff may outlast it. `EffectRemoved` removes immediately.
const TIMER_EXPIRY_GRACE_MS: i64 = 8000;

/// A log untouched for this long when opened is a session that is over
const SESSION_TIMEOUT: chrono::Duration = chrono::Duration::minutes(20);

#[derive(Debug, Clone)]
pub struct NewTargetInfo {
    pub entity_id: i64,
    pub name: IStr,
}

#[derive(Debug)]
pub struct EffectTracker {
    definitions: DefinitionSet,

    active_effects: HashMap<EffectKey, ActiveEffect>,

    clock: GameClock,

    /// When a log already on disk was opened; effects that ended by then drop without an end alert
    opened_at: Option<NaiveDateTime>,

    /// Opened after its session timed out: no-duration effects last seen by then drop with it
    session_ended_at: Option<NaiveDateTime>,

    local_player_id: Option<i64>,

    local_player_discipline: Option<Discipline>,

    player_disciplines: HashMap<i64, Discipline>,

    alacrity_percent: f32,

    alacrity_buffs: AlacrityBuffTracker,

    /// Milliseconds, may be negative; corrects a consistent discrepancy in alacrity-scaled durations
    latency_ms: i16,

    new_targets: Vec<NewTargetInfo>,

    pending_aoe_refresh: Option<PendingAoeRefresh>,

    aoe_collecting: Option<AoeRefreshCollecting>,

    pending_dot_refresh: Option<PendingDotRefresh>,

    fired_alerts: Vec<FiredAlert>,

    current_targets: HashMap<i64, (i64, IStr, EntityType)>,

    last_seen_charges: HashMap<(i64, i64), u8>,

    /// Definition id -> icon ability id, kept after the effect ends so multi-effect definitions keep
    /// their placeholder on the variant the player last used.
    uptime_last_icons: HashMap<String, u64>,

    /// Instanced areas log AreaEntered twice (plain, then difficulty-qualified) with the effect restatement
    /// in between, so same-area re-entries skip the wipe.
    last_area_id: Option<i64>,
}

impl Default for EffectTracker {
    fn default() -> Self {
        Self::new(DefinitionSet::new())
    }
}

impl EffectTracker {
    pub fn new(definitions: DefinitionSet) -> Self {
        Self {
            definitions,
            active_effects: HashMap::new(),
            clock: GameClock::default(),
            opened_at: None,
            session_ended_at: None,
            local_player_id: None,
            local_player_discipline: None,
            player_disciplines: HashMap::new(),
            alacrity_percent: 0.0,
            alacrity_buffs: AlacrityBuffTracker::default(),
            latency_ms: 0,
            new_targets: Vec::new(),
            pending_aoe_refresh: None,
            aoe_collecting: None,
            pending_dot_refresh: None,
            fired_alerts: Vec::new(),
            current_targets: HashMap::new(),
            last_seen_charges: HashMap::new(),
            uptime_last_icons: HashMap::new(),
            last_area_id: None,
        }
    }
    pub fn take_fired_alerts(&mut self) -> Vec<FiredAlert> {
        std::mem::take(&mut self.fired_alerts)
    }
    pub fn set_player_context(&mut self, player_id: i64, discipline_id: i64) {
        self.local_player_id = Some(player_id);
        self.local_player_discipline = Discipline::from_guid(discipline_id);
    }
    pub(crate) fn set_alacrity(&mut self, alacrity_percent: f32) {
        self.alacrity_percent = alacrity_percent;
    }
    pub(crate) fn set_latency(&mut self, latency_ms: i16) {
        self.latency_ms = latency_ms;
    }
    pub(crate) fn set_opened_at(&mut self, last_line: NaiveDateTime, age: chrono::Duration) {
        let now = last_line + age;
        self.clock.advance(now);
        self.opened_at = Some(now);
        self.session_ended_at = (age > SESSION_TIMEOUT).then_some(last_line);
    }
    fn total_alacrity(&self, at: NaiveDateTime) -> f32 {
        self.alacrity_percent + self.alacrity_buffs.bonus_percent(at)
    }
    fn effective_icd(&self, modifier: &baras_types::EffectModifier, at: NaiveDateTime) -> Option<f32> {
        let icd = modifier.icd_secs?;
        let alacrity = if modifier.icd_affected_by_alacrity {
            self.total_alacrity(at)
        } else {
            0.0
        };
        Some(if alacrity > 0.0 {
            icd / (1.0 + alacrity / 100.0)
        } else {
            icd
        })
    }
    /// (base_duration / (1 + alacrity)) + bias + cooldown_ready_secs. `at` is the triggering event's log
    /// time; temporary alacrity buffs are evaluated against it, never the interpolated anchor.
    fn effective_duration(&self, def: &EffectDefinition, at: NaiveDateTime) -> Option<Duration> {
        def.duration_secs.map(|base_secs| {
            let total_alacrity = self.total_alacrity(at);
            let adjusted = if def.is_affected_by_alacrity && total_alacrity > 0.0 {
                base_secs / (1.0 + total_alacrity / 100.0)
            } else {
                base_secs
            };
            let with_bias = if def.is_affected_by_alacrity && self.latency_ms != 0 {
                adjusted + (self.latency_ms as f32 / 1000.0)
            } else {
                adjusted
            };
            let total = with_bias + def.cooldown_ready_secs;
            Duration::from_secs_f32(total.max(0.0))
        })
    }
    /// For `single_instance_per_target` groups (e.g. `kolto_shell` + `kolto_shell_others`), any source; the
    /// game keeps one instance per target. Takes the map so callers can hold definition borrows.
    fn find_single_instance_effect<'a>(
        active_effects: &'a mut HashMap<EffectKey, ActiveEffect>,
        group: &[DefId],
        target_id: i64,
    ) -> Option<&'a mut ActiveEffect> {
        active_effects
            .iter_mut()
            .find(|(k, e)| e.target_entity_id == target_id && group.contains(&k.def))
            .map(|(_, e)| e)
    }
    pub(crate) fn handle_signals_with_player(
        &mut self,
        signals: &[GameSignal],
        encounter: &crate::encounter::CombatEncounter,
        local_player_id: Option<i64>,
    ) {
        self.local_player_id = local_player_id;
        self.handle_signals(signals, encounter);
    }
    pub fn set_definitions(&mut self, definitions: DefinitionSet) {
        let old = std::mem::take(&mut self.active_effects);
        self.active_effects = old
            .into_iter()
            .filter_map(|(key, mut effect)| {
                let def_id = definitions.id_of(&effect.definition_id)?;
                let def = definitions.def(def_id);
                if !def.enabled {
                    return None;
                }
                // An effect switched to OnExpire mid-flight must not fire an
                // unexpected end alert for an instance that started without one
                let was_on_expire = self.definitions.def(key.def).alert_on == AlertTrigger::OnExpire;
                if def.alert_on == AlertTrigger::OnExpire && !was_on_expire {
                    effect.on_end_alert_fired = true;
                }
                effect.apply_definition(def);
                Some((EffectKey { def: def_id, ..key }, effect))
            })
            .collect();

        self.definitions = definitions;
    }
    pub fn interpolated_game_time(&self) -> Option<NaiveDateTime> {
        self.clock.now()
    }

    pub fn take_new_targets(&mut self) -> Vec<NewTargetInfo> {
        std::mem::take(&mut self.new_targets)
    }
}
