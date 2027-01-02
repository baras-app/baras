use serde::{Deserialize, Serialize};

use crate::OverlayType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewTarget {
    TimersA,
    TimersB,
    EffectsA,
    EffectsB,
    EffectsC,
    Cooldowns,
    CooldownsB,
    DotTracker,
    RaidFrames,
    BossHealth,
    Alerts,
}

impl PreviewTarget {
    pub const COUNT: usize = 11;

    pub const ALL: [PreviewTarget; Self::COUNT] = [
        Self::TimersA,
        Self::TimersB,
        Self::EffectsA,
        Self::EffectsB,
        Self::EffectsC,
        Self::Cooldowns,
        Self::CooldownsB,
        Self::DotTracker,
        Self::RaidFrames,
        Self::BossHealth,
        Self::Alerts,
    ];

    pub fn kind(&self) -> OverlayType {
        match self {
            Self::TimersA => OverlayType::TimersA,
            Self::TimersB => OverlayType::TimersB,
            Self::EffectsA => OverlayType::EffectsA,
            Self::EffectsB => OverlayType::EffectsB,
            Self::EffectsC => OverlayType::EffectsC,
            Self::Cooldowns => OverlayType::Cooldowns,
            Self::CooldownsB => OverlayType::CooldownsB,
            Self::DotTracker => OverlayType::DotTracker,
            Self::RaidFrames => OverlayType::Raid,
            Self::BossHealth => OverlayType::BossHealth,
            Self::Alerts => OverlayType::Alerts,
        }
    }

    pub fn from_kind(kind: OverlayType) -> Option<Self> {
        Self::ALL.into_iter().find(|target| target.kind() == kind)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::TimersA => "Timers A",
            Self::TimersB => "Timers B",
            Self::EffectsA => "Effects A",
            Self::EffectsB => "Effects B",
            Self::EffectsC => "Effects C",
            Self::Cooldowns => "Cooldowns",
            Self::CooldownsB => "Cooldowns B",
            Self::DotTracker => "DOT Tracker",
            Self::RaidFrames => "Raid Frames",
            Self::BossHealth => "Boss Health",
            Self::Alerts => "Alerts",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayPreviewRequest {
    /// Placeholders unresolved
    pub text: String,
    /// Placeholders unresolved
    pub alert_text: Option<String>,
    pub alert_timing: PreviewAlertTiming,
    pub duration_secs: f32,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    pub show_icon: bool,
    pub display_source: bool,
    pub show_target: bool,
    pub show_single_stack: bool,
    pub show_countdown: bool,
    pub stack_priority: bool,
    /// `None` for entries without stacks (timers)
    pub stacks: Option<u8>,
    pub targets: Vec<PreviewTarget>,
    /// `None` when audio is disabled
    pub audio: Option<PreviewAudio>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewAudio {
    pub file: Option<String>,
    /// 0 = on expiry
    pub offset: u8,
    /// 0 = off
    pub countdown_start: u8,
    pub countdown_voice: Option<String>,
    pub instant: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PreviewAlertTiming {
    Start,
    Expire,
    Countdown(f32),
}
