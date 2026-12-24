use serde::{Deserialize, Serialize};

use crate::dsl::AudioConfig;
use crate::dsl::BossTimerDefinition;
use crate::dsl::Condition;
use crate::dsl::CounterCondition;
use crate::dsl::Trigger;
use crate::game_data::{Difficulty, Role};
use baras_types::AlertTrigger;
pub use baras_types::TimerDisplayTarget;

pub use crate::dsl::Trigger as TimerTrigger;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerDefinition {
    pub id: String,
    pub name: String,

    /// Shown when a player clears the display text
    #[serde(default)]
    pub own_name: String,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub enabled: bool,

    // ─── Trigger ────────────────────────────────────────────────────────────
    pub trigger: Trigger,

    // ─── Duration ───────────────────────────────────────────────────────────
    /// 0 = instant, use with is_alert
    #[serde(default)]
    pub duration_secs: f32,

    /// Instant alert, no countdown bar
    #[serde(default)]
    pub is_alert: bool,
    #[serde(default)]
    pub can_be_refreshed: bool,
    #[serde(default)]
    pub retrigger_lockout_secs: Option<f32>,

    /// Repeats after the initial trigger (0 = no repeat)
    #[serde(default)]
    pub repeats: u8,

    // ─── Display ────────────────────────────────────────────────────────────
    #[serde(default = "crate::serde_defaults::default_timer_color")]
    pub color: [u8; 4],
    #[serde(default)]
    pub icon_ability_id: Option<u64>,

    /// 0 = always show
    #[serde(default)]
    pub show_at_secs: f32,
    #[serde(default)]
    pub show_on_raid_frames: bool,

    /// Accepts the legacy single `display_target`; omitted = `[TimersA]`. Not skipped on serialize: an explicit `[]`
    /// (no overlay) must round-trip, or the default would overwrite it.
    #[serde(
        default = "TimerDisplayTarget::default_list",
        alias = "display_target",
        deserialize_with = "baras_types::deserialize_display_targets"
    )]
    pub display_targets: Vec<TimerDisplayTarget>,

    // ─── Alerts ─────────────────────────────────────────────────────────────
    #[serde(default)]
    pub alert_on: AlertTrigger,

    /// None = no alert
    pub alert_at_secs: Option<f32>,

    /// None = use timer name
    pub alert_text: Option<String>,

    /// Seconds, 0..10
    pub alert_countdown_secs: Option<f32>,

    // ─── Audio ───────────────────────────────────────────────────────────────
    #[serde(default)]
    pub audio: AudioConfig,

    // ─── Chaining & Cancellation ────────────────────────────────────────────
    pub triggers_timer: Option<String>,
    pub cancel_trigger: Option<Trigger>,

    // ─── Context ────────────────────────────────────────────────────────────
    #[serde(default)]
    pub area_ids: Vec<i64>,

    /// Fallback when area_ids is empty
    #[serde(default)]
    pub encounters: Vec<String>,
    pub boss: Option<String>,

    /// More precise than `boss` (display name), which can collide across definitions
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_definition_id: Option<String>,
    #[serde(default)]
    pub difficulties: Vec<String>,
    #[serde(default)]
    pub group_size: Option<u8>,

    // ─── Conditions (state guards) ──────────────────────────────────────────
    /// AND'd
    #[serde(default)]
    pub conditions: Vec<Condition>,

    /// DEPRECATED: use `conditions` with `phase_active`
    #[serde(default)]
    pub phases: Vec<String>,

    /// DEPRECATED: use `conditions` with `counter_compare`
    #[serde(default)]
    pub counter_condition: Option<CounterCondition>,

    // ─── Instance Behavior ───────────────────────────────────────────────────
    /// False = one instance keyed by definition ID only
    #[serde(default = "crate::serde_defaults::default_true")]
    pub per_target: bool,

    /// Wins over `per_target`. Canceled when that caster dies
    #[serde(default)]
    pub per_source: bool,

    /// Ability ids whose predicted cast this timer's zero follows (reactive boss model)
    #[serde(default)]
    pub wait_for_ability: Vec<u64>,

    /// A near tie in the forecast (a higher-priority ability may go first) never moves the bar earlier, only later
    #[serde(default)]
    pub hold_on_near_tie: bool,

    /// In boss GCDs
    #[serde(default)]
    pub window_gcds: Option<f32>,

    /// Running timers whose end this one moves to now + its duration instead of showing its own bar
    #[serde(default)]
    pub moves_timer: Vec<String>,

    /// Used when the user has no role preference (empty = all roles)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub default_roles: Vec<Role>,
}

impl TimerDefinition {
    pub fn displays_on(&self, target: TimerDisplayTarget) -> bool {
        self.display_targets.contains(&target)
    }

    pub(crate) fn is_active_for_context(
        &self,
        area_id: Option<i64>,
        encounter: Option<&str>,
        boss: Option<&str>,
        boss_def_id: Option<&str>,
        difficulty: Option<Difficulty>,
    ) -> bool {
        if !self.area_ids.is_empty() {
            if let Some(id) = area_id {
                if !self.area_ids.contains(&id) {
                    return false;
                }
            } else {
                return false;
            }
        } else if !self.encounters.is_empty() {
            if let Some(enc) = encounter {
                if !self.encounters.iter().any(|e| e.eq_ignore_ascii_case(enc)) {
                    return false;
                }
            } else {
                return false;
            }
        }

        if let Some(timer_boss_def_id) = &self.boss_definition_id {
            if let Some(current_def_id) = boss_def_id {
                if !timer_boss_def_id.eq_ignore_ascii_case(current_def_id) {
                    return false;
                }
            } else {
                return false;
            }
        } else if let Some(timer_boss) = &self.boss {
            if let Some(current_boss) = boss {
                if !timer_boss.eq_ignore_ascii_case(current_boss) {
                    return false;
                }
            } else {
                return false;
            }
        }

        if !self.difficulties.is_empty() {
            let Some(diff) = difficulty else {
                return false;
            };
            if !self.difficulties.iter().any(|d| diff.matches_config_key(d)) {
                return false;
            }
        }

        if let Some(required_size) = self.group_size {
            let Some(diff) = difficulty else {
                return false;
            };
            if diff.group_size() != required_size {
                return false;
            }
        }

        true
    }
}

pub(crate) trait BossTimerDefinitionExt {
    fn to_timer_definition(&self, area_id: i64, area_name: &str, boss_name: &str, boss_id: &str) -> TimerDefinition;
}

impl BossTimerDefinitionExt for BossTimerDefinition {
    fn to_timer_definition(&self, area_id: i64, area_name: &str, boss_name: &str, boss_id: &str) -> TimerDefinition {
        TimerDefinition {
            id: self.id.clone(),
            name: self.display_text.clone().unwrap_or_else(|| self.name.clone()),
            own_name: self.name.clone(),
            enabled: self.enabled,
            trigger: self.trigger.clone(),
            duration_secs: self.duration_secs,
            is_alert: self.is_alert,
            can_be_refreshed: self.can_be_refreshed,
            retrigger_lockout_secs: self.retrigger_lockout_secs,
            repeats: self.repeats,
            color: self.color,
            show_on_raid_frames: self.show_on_raid_frames,
            show_at_secs: self.show_at_secs,
            display_targets: self.display_targets.clone(),
            alert_on: self.alert_on,
            alert_at_secs: self.alert_at_secs,
            alert_text: self.alert_text.clone(),
            alert_countdown_secs: self.alert_countdown_secs,
            audio: self.audio.clone(),
            triggers_timer: self.chains_to.clone(),
            cancel_trigger: self.cancel_trigger.clone(),
            area_ids: vec![area_id],
            encounters: vec![area_name.to_string()], // Kept for logging/legacy
            boss: Some(boss_name.to_string()),
            boss_definition_id: Some(boss_id.to_string()),
            difficulties: self.difficulties.clone(),
            group_size: self.group_size,
            conditions: self.conditions.clone(),
            phases: self.phases.clone(),
            counter_condition: self.counter_condition.clone(),
            per_target: self.per_target,
            per_source: self.per_source,
            icon_ability_id: self.icon_ability_id,
            wait_for_ability: self.wait_for_ability.clone(),
            hold_on_near_tie: self.hold_on_near_tie,
            window_gcds: self.window_gcds,
            moves_timer: self.moves_timer.clone(),
            default_roles: self
                .roles
                .iter()
                .filter_map(|r| {
                    [Role::Tank, Role::Healer, Role::Dps]
                        .into_iter()
                        .find(|x| x.as_str() == r)
                })
                .collect(),
        }
    }
}
