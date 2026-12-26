use serde::{Deserialize, Serialize};

use crate::{DisplayTarget, EffectDefinition, Trigger};

/// The tab an effect is on
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectList {
    Kit,
    /// The player's own, whatever their discipline
    General,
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
    /// How long until a proc can happen again
    Proc,
    Cooldown,
}

impl EffectKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dot => "DoT",
            Self::Hot => "HoT",
            Self::Buff => "Buff",
            Self::Debuff => "Debuff",
            Self::Proc => "Proc",
            Self::Cooldown => "Cooldown",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Self::Dot => "DoTs",
            Self::Hot => "HoTs",
            Self::Buff => "Buffs",
            Self::Debuff => "Debuffs",
            Self::Proc => "Procs",
            Self::Cooldown => "Cooldowns",
        }
    }
}

impl EffectDefinition {
    /// For a shipped effect: the player's own are Custom
    pub fn bundled_list(&self) -> EffectList {
        // Health and conditions are asked about the player and have no source
        let is_own_state = matches!(
            self.trigger.first_branch(),
            Trigger::HealthBelow { .. } | Trigger::While
        );
        if !is_own_state && !self.source_filter().is_local_player() {
            EffectList::Group
        } else if self.disciplines.is_empty() {
            EffectList::General
        } else {
            EffectList::Kit
        }
    }

    /// Ask the shipped definition: the overlay a player moved an effect to says nothing about it
    pub fn kind(&self) -> EffectKind {
        let on = |targets: &[DisplayTarget]| targets.iter().any(|t| self.displays_on(*t));
        if on(&[DisplayTarget::Cooldowns, DisplayTarget::CooldownsB]) {
            if self.ignore_refreshes {
                EffectKind::Proc
            } else {
                EffectKind::Cooldown
            }
        } else if on(&[DisplayTarget::BossHealth]) && !self.source_filter().is_local_player() {
            EffectKind::Debuff
        } else if on(&[DisplayTarget::DotTracker]) {
            EffectKind::Dot
        } else if on(&[DisplayTarget::RaidFrames])
            && (self.source_filter().is_local_player() || !self.refresh_abilities.is_empty())
        {
            EffectKind::Hot
        } else {
            EffectKind::Buff
        }
    }
}
