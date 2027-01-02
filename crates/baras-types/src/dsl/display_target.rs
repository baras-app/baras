use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::OverlayType;

// ─────────────────────────────────────────────────────────────────────────────
// Effects
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DisplayTarget {
    #[default]
    None,
    RaidFrames,
    #[serde(alias = "personal_buffs")]
    EffectsA,
    #[serde(alias = "personal_debuffs")]
    EffectsB,
    EffectsC,
    Cooldowns,
    CooldownsB,
    DotTracker,
    BossHealth,
    /// Legacy, not offered in the editor
    EffectsOverlay,
}

impl DisplayTarget {
    pub fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::RaidFrames => "Raid Frames",
            Self::EffectsA => "Effects A",
            Self::EffectsB => "Effects B",
            Self::EffectsC => "Effects C",
            Self::Cooldowns => "Cooldowns A",
            Self::CooldownsB => "Cooldowns B",
            Self::DotTracker => "DOT Tracker",
            Self::BossHealth => "Boss HP Bar",
            Self::EffectsOverlay => "Effects Overlay",
        }
    }

    pub fn overlay(&self) -> Option<OverlayType> {
        match self {
            Self::None | Self::EffectsOverlay => None,
            Self::RaidFrames => Some(OverlayType::Raid),
            Self::EffectsA => Some(OverlayType::EffectsA),
            Self::EffectsB => Some(OverlayType::EffectsB),
            Self::EffectsC => Some(OverlayType::EffectsC),
            Self::Cooldowns => Some(OverlayType::Cooldowns),
            Self::CooldownsB => Some(OverlayType::CooldownsB),
            Self::DotTracker => Some(OverlayType::DotTracker),
            Self::BossHealth => Some(OverlayType::BossHealth),
        }
    }

    pub fn all() -> &'static [DisplayTarget] {
        &[
            Self::None,
            Self::RaidFrames,
            Self::EffectsA,
            Self::EffectsB,
            Self::EffectsC,
            Self::Cooldowns,
            Self::CooldownsB,
            Self::DotTracker,
            Self::BossHealth,
        ]
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Timers
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TimerDisplayTarget {
    #[default]
    TimersA,
    TimersB,
    /// Alerts only. `ability_queue` is a removed overlay: its timers show nowhere
    #[serde(alias = "ability_queue")]
    None,
}

impl TimerDisplayTarget {
    pub fn label(&self) -> &'static str {
        match self {
            Self::TimersA => "Timers A",
            Self::TimersB => "Timers B",
            Self::None => "None",
        }
    }

    pub fn all() -> &'static [TimerDisplayTarget] {
        &[Self::TimersA, Self::TimersB, Self::None]
    }

    /// Many definitions never set `display_targets` and rely on showing on Timers A
    pub fn default_list() -> Vec<TimerDisplayTarget> {
        vec![Self::TimersA]
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Reading `display_targets`
// ─────────────────────────────────────────────────────────────────────────────

pub trait DisplayTargetList: Copy + PartialEq {
    const NONE: Self;
}

impl DisplayTargetList for DisplayTarget {
    const NONE: Self = Self::None;
}

impl DisplayTargetList for TimerDisplayTarget {
    const NONE: Self = Self::None;
}

/// List or legacy single value; "none" and repeats are dropped, so `"none"` and `[]` both mean no overlay
pub fn deserialize_display_targets<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DisplayTargetList + Deserialize<'de>,
{
    struct OneOrMany<T>(PhantomData<T>);

    impl<'de, T: DisplayTargetList + Deserialize<'de>> Visitor<'de> for OneOrMany<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a display target string or a list of them")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            let target = T::deserialize(de::value::StrDeserializer::<E>::new(v))?;
            Ok(if target == T::NONE { Vec::new() } else { vec![target] })
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(target) = seq.next_element::<T>()? {
                if target != T::NONE && !out.contains(&target) {
                    out.push(target);
                }
            }
            Ok(out)
        }
    }

    deserializer.deserialize_any(OneOrMany(PhantomData))
}
