use serde::{Deserialize, Serialize};

use crate::OverlayAppearanceConfig;

// ─────────────────────────────────────────────────────────────────────────────
// Metric Types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetricType {
    Dps,
    EDps,
    BossDps,
    Hps,
    EHps,
    #[serde(rename = "abs", alias = "htps")]
    Htps,
    Dtps,
    Tps,
    Apm,
    Interrupts,
    /// Serialized form must match `config_key()`
    #[serde(rename = "incoming_damage")]
    IncomingDamage,
}

impl MetricType {
    pub fn label(&self) -> &'static str {
        match self {
            MetricType::Dps => "Damage",
            MetricType::EDps => "Damage (Raw/Boss)",
            MetricType::BossDps => "Boss Damage",
            MetricType::Hps => "Healing",
            MetricType::EHps => "Effective Healing",
            MetricType::Tps => "Threat",
            MetricType::Dtps => "Damage Taken",
            MetricType::Htps => "Healing Taken",
            MetricType::Apm => "APM",
            MetricType::Interrupts => "Interrupts",
            MetricType::IncomingDamage => "Incoming Damage",
        }
    }

    /// Without the detail the app's lists need
    pub fn title(&self) -> &'static str {
        match self {
            MetricType::EDps => "Damage",
            _ => self.label(),
        }
    }

    pub fn namespace(&self) -> &'static str {
        match self {
            MetricType::Dps => "baras-dps",
            MetricType::EDps => "baras-edps",
            MetricType::BossDps => "baras-boss-dps",
            MetricType::Hps => "baras-hps",
            MetricType::EHps => "baras-ehps",
            MetricType::Tps => "baras-tps",
            MetricType::Dtps => "baras-dtps",
            MetricType::Htps => "baras-abs",
            MetricType::Apm => "baras-apm",
            MetricType::Interrupts => "baras-interrupts",
            MetricType::IncomingDamage => "baras-incoming-damage",
        }
    }

    pub fn all() -> &'static [MetricType] {
        &[
            MetricType::Dps,
            MetricType::EDps,
            MetricType::BossDps,
            MetricType::Hps,
            MetricType::EHps,
            MetricType::Htps,
            MetricType::Dtps,
            MetricType::Tps,
            MetricType::Apm,
            MetricType::Interrupts,
            MetricType::IncomingDamage,
        ]
    }

    pub fn config_key(&self) -> &'static str {
        match self {
            MetricType::Dps => "dps",
            MetricType::EDps => "edps",
            MetricType::BossDps => "bossdps",
            MetricType::Hps => "hps",
            MetricType::EHps => "ehps",
            MetricType::Tps => "tps",
            MetricType::Dtps => "dtps",
            MetricType::Htps => "abs",
            MetricType::Apm => "apm",
            MetricType::Interrupts => "interrupts",
            MetricType::IncomingDamage => "incoming_damage",
        }
    }

    pub fn from_config_key(key: &str) -> Option<Self> {
        Self::all().iter().copied().find(|m| m.config_key() == key)
    }

    pub fn keys() -> impl Iterator<Item = &'static str> {
        Self::all().iter().map(Self::config_key)
    }

    pub fn pvp() -> &'static [MetricType] {
        &[MetricType::IncomingDamage]
    }

    pub fn default_appearance(&self) -> OverlayAppearanceConfig {
        OverlayAppearanceConfig::default_for_type(self.config_key())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Unified Overlay Kind
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum OverlayType {
    Metric(MetricType),
    Personal,
    Raid,
    BossHealth,
    TimersA,
    TimersB,
    TimersFocus,
    Challenges,
    Alerts,
    EffectsA,
    EffectsB,
    EffectsC,
    Cooldowns,
    CooldownsB,
    DotTracker,
    Notes,
    CombatTime,
    OperationTimer,
    EnemyFrames,
    AbilityCast,
    PvpScorecard,
    BossPriority,
}

impl OverlayType {
    pub const FIXED: [OverlayType; 21] = [
        Self::Personal,
        Self::Raid,
        Self::BossHealth,
        Self::TimersA,
        Self::TimersB,
        Self::TimersFocus,
        Self::Challenges,
        Self::Alerts,
        Self::EffectsA,
        Self::EffectsB,
        Self::EffectsC,
        Self::Cooldowns,
        Self::CooldownsB,
        Self::DotTracker,
        Self::Notes,
        Self::CombatTime,
        Self::OperationTimer,
        Self::EnemyFrames,
        Self::AbilityCast,
        Self::PvpScorecard,
        Self::BossPriority,
    ];

    pub fn all() -> impl Iterator<Item = OverlayType> {
        Self::FIXED
            .into_iter()
            .chain(MetricType::all().iter().copied().map(Self::Metric))
    }

    pub fn from_config_key(key: &str) -> Option<Self> {
        // "timers" is the pre-split name of Timers A
        let key = if key == "timers" { "timers_a" } else { key };
        Self::FIXED
            .into_iter()
            .find(|kind| kind.config_key() == key)
            .or_else(|| MetricType::from_config_key(key).map(Self::Metric))
    }

    /// Alerts and Notes have their own font size; raid and enemy frames size text to their frames
    pub fn has_font_scale(&self) -> bool {
        !matches!(self, Self::Raid | Self::Alerts | Self::Notes)
    }

    /// Redrawn at `AppConfig::overlay_fps` while locked; the rest poll at 10/s
    pub fn is_animated(&self) -> bool {
        matches!(
            self,
            Self::TimersA
                | Self::TimersB
                | Self::TimersFocus
                | Self::Alerts
                | Self::EffectsA
                | Self::EffectsB
                | Self::EffectsC
                | Self::Raid
                | Self::Cooldowns
                | Self::CooldownsB
                | Self::DotTracker
                | Self::BossPriority
        )
    }

    pub fn config_key(&self) -> &'static str {
        match self {
            OverlayType::Metric(ot) => ot.config_key(),
            OverlayType::Personal => "personal",
            OverlayType::Raid => "raid",
            OverlayType::BossHealth => "boss_health",
            OverlayType::TimersA => "timers_a",
            OverlayType::TimersB => "timers_b",
            OverlayType::TimersFocus => "timers_focus",
            OverlayType::Challenges => "challenges",
            OverlayType::Alerts => "alerts",
            OverlayType::EffectsA => "effects_a",
            OverlayType::EffectsB => "effects_b",
            OverlayType::EffectsC => "effects_c",
            OverlayType::Cooldowns => "cooldowns",
            OverlayType::CooldownsB => "cooldowns_b",
            OverlayType::DotTracker => "dot_tracker",
            OverlayType::Notes => "notes",
            OverlayType::CombatTime => "combat_time",
            OverlayType::OperationTimer => "operation_timer",
            OverlayType::EnemyFrames => "enemy_frames",
            OverlayType::AbilityCast => "ability_cast",
            OverlayType::PvpScorecard => "pvp_scorecard",
            OverlayType::BossPriority => "boss_priority",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            OverlayType::Metric(m) => m.label(),
            OverlayType::Personal => "Personal Stats",
            OverlayType::Raid => "Raid Frames",
            OverlayType::BossHealth => "Boss Health",
            OverlayType::TimersA => "Timers A",
            OverlayType::TimersB => "Timers B",
            OverlayType::TimersFocus => "Focus Timers",
            OverlayType::Challenges => "Challenges",
            OverlayType::Alerts => "Alerts",
            OverlayType::EffectsA => "Effects A",
            OverlayType::EffectsB => "Effects B",
            OverlayType::EffectsC => "Effects C",
            OverlayType::Cooldowns => "Cooldowns A",
            OverlayType::CooldownsB => "Cooldowns B",
            OverlayType::DotTracker => "DOT Tracker",
            OverlayType::Notes => "Notes",
            OverlayType::CombatTime => "Combat Time",
            OverlayType::OperationTimer => "Op Timer",
            OverlayType::EnemyFrames => "Enemy Frames",
            OverlayType::AbilityCast => "Abilities Cast",
            OverlayType::PvpScorecard => "PvP Scorecard",
            OverlayType::BossPriority => "Boss Priority",
        }
    }

    pub fn namespace(&self) -> &'static str {
        match self {
            OverlayType::Metric(ot) => ot.namespace(),
            OverlayType::Personal => "baras-personal",
            OverlayType::Raid => "baras-raid",
            OverlayType::BossHealth => "baras-boss-health",
            OverlayType::TimersA => "baras-timers", // Keep "baras-timers" for backward compat
            OverlayType::TimersB => "baras-timers-b",
            OverlayType::TimersFocus => "baras-timers-focus",
            OverlayType::Challenges => "baras-challenges",
            OverlayType::Alerts => "baras-alerts",
            OverlayType::EffectsA => "baras-effects-a",
            OverlayType::EffectsB => "baras-effects-b",
            OverlayType::EffectsC => "baras-effects-c",
            OverlayType::Cooldowns => "baras-cooldowns",
            OverlayType::CooldownsB => "baras-cooldowns-b",
            OverlayType::DotTracker => "baras-dot-tracker",
            OverlayType::Notes => "baras-notes",
            OverlayType::CombatTime => "baras-combat-time",
            OverlayType::OperationTimer => "baras-operation-timer",
            OverlayType::EnemyFrames => "baras-enemy-frames",
            OverlayType::AbilityCast => "baras-ability-cast",
            OverlayType::PvpScorecard => "baras-pvp-scorecard",
            OverlayType::BossPriority => "baras-boss-priority",
        }
    }
}
