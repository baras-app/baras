//! Which overlays exist: their saved keys, labels and window names

use serde::{Deserialize, Serialize};

use crate::OverlayAppearanceConfig;

// ─────────────────────────────────────────────────────────────────────────────
// Metric Types
// ─────────────────────────────────────────────────────────────────────────────

/// Specific metric types (DPS, HPS, etc.)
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

    /// Header drawn on the overlay itself: the label without the detail the app's lists need
    pub fn title(&self) -> &'static str {
        match self {
            MetricType::EDps => "Raw Damage",
            _ => self.label(),
        }
    }

    /// Window namespace for platform identification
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

    /// Key in saved settings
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

    /// Metrics listed under "PvP" instead of "Metrics"
    pub fn pvp() -> &'static [MetricType] {
        &[MetricType::IncomingDamage]
    }

    /// Default appearance with this metric's bar color
    pub fn default_appearance(&self) -> OverlayAppearanceConfig {
        OverlayAppearanceConfig::default_for_type(self.config_key())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Unified Overlay Kind
// ─────────────────────────────────────────────────────────────────────────────

/// Unified overlay kind - covers all overlay types including personal
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum OverlayType {
    /// A metric overlay (DPS, HPS, etc.)
    Metric(MetricType),
    /// The personal stats overlay
    Personal,
    /// The raid frames overlay (shows effects/HoTs on group members)
    Raid,
    /// The boss health bar overlay
    BossHealth,
    /// Timer A countdown bars (default)
    TimersA,
    /// Timer B countdown bars
    TimersB,
    /// Challenge metrics overlay
    Challenges,
    /// Alert text notifications
    Alerts,
    /// Effects A overlay (personal effects)
    EffectsA,
    /// Effects B overlay (personal effects)
    EffectsB,
    /// Effects C overlay (personal effects)
    EffectsC,
    /// Ability cooldowns
    Cooldowns,
    /// Ability cooldowns (second tracker)
    CooldownsB,
    /// DOTs on enemy targets
    DotTracker,
    /// Encounter notes overlay (Markdown)
    Notes,
    /// Standalone combat time display
    CombatTime,
    /// Persistent operation timer (tracks entire raid run)
    OperationTimer,
    /// Enemy HP frames (PvP)
    EnemyFrames,
    /// Recently cast abilities (local player)
    AbilityCast,
    /// Local player's PvP scoreboard line
    PvpScorecard,
    /// The boss's next major cast and ability cooldowns, from its model
    BossPriority,
}

impl OverlayType {
    /// Every overlay that is not a metric
    pub const FIXED: [OverlayType; 20] = [
        Self::Personal,
        Self::Raid,
        Self::BossHealth,
        Self::TimersA,
        Self::TimersB,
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

    /// Overlays whose text follows `FrameStyle::font_scale`. Alerts and Notes have
    /// a font size of their own; raid and enemy frames size text to their frames.
    pub fn has_font_scale(&self) -> bool {
        !matches!(self, Self::Raid | Self::Alerts | Self::Notes | Self::EnemyFrames)
    }

    /// Overlays with live countdowns, redrawn at `AppConfig::overlay_fps`
    /// while locked; the rest poll at a fixed 10 per second
    pub fn is_animated(&self) -> bool {
        matches!(
            self,
            Self::TimersA
                | Self::TimersB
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

    /// Key in saved settings
    pub fn config_key(&self) -> &'static str {
        match self {
            OverlayType::Metric(ot) => ot.config_key(),
            OverlayType::Personal => "personal",
            OverlayType::Raid => "raid",
            OverlayType::BossHealth => "boss_health",
            OverlayType::TimersA => "timers_a",
            OverlayType::TimersB => "timers_b",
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

    /// Window namespace for platform identification
    pub fn namespace(&self) -> &'static str {
        match self {
            OverlayType::Metric(ot) => ot.namespace(),
            OverlayType::Personal => "baras-personal",
            OverlayType::Raid => "baras-raid",
            OverlayType::BossHealth => "baras-boss-health",
            OverlayType::TimersA => "baras-timers", // Keep "baras-timers" for backward compat
            OverlayType::TimersB => "baras-timers-b",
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
