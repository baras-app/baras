use serde::{Deserialize, Serialize};

use crate::{DisplayTarget, EffectDefinition};

/// The tab an effect is on
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectList {
    Kit,
    Group,
    #[default]
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Dot,
    Hot,
    #[default]
    Buff,
    Debuff,
    Cooldown,
}

impl EffectKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dot => "DoT",
            Self::Hot => "HoT",
            Self::Buff => "Buff",
            Self::Debuff => "Debuff",
            Self::Cooldown => "Cooldown",
        }
    }
}

impl EffectDefinition {
    /// For a shipped effect: the player's own are Custom
    pub fn bundled_list(&self) -> EffectList {
        if self.source_filter().is_local_player() {
            EffectList::Kit
        } else {
            EffectList::Group
        }
    }

    /// Ask the shipped definition: the overlay a player moved an effect to says nothing about it
    pub fn kind(&self) -> EffectKind {
        let on = |targets: &[DisplayTarget]| targets.iter().any(|t| self.displays_on(*t));
        if on(&[DisplayTarget::Cooldowns, DisplayTarget::CooldownsB]) {
            EffectKind::Cooldown
        } else if on(&[DisplayTarget::BossHealth]) && !self.source_filter().is_local_player() {
            EffectKind::Debuff
        } else if on(&[DisplayTarget::DotTracker]) {
            EffectKind::Dot
        } else if on(&[DisplayTarget::RaidFrames]) {
            EffectKind::Hot
        } else {
            EffectKind::Buff
        }
    }
}
