use serde::{Deserialize, Serialize};

/// The log does not say which. By the game data of the ability
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DamageKind {
    /// Channels included
    Direct,
    /// A tick of a damage over time effect
    Periodic,
}

impl DamageKind {
    pub const ALL: &'static [Self] = &[Self::Direct, Self::Periodic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Direct => "Direct",
            Self::Periodic => "Periodic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AttackType {
    Melee,
    Ranged,
    Force,
    Tech,
}

impl AttackType {
    pub const ALL: &'static [Self] = &[Self::Melee, Self::Ranged, Self::Force, Self::Tech];

    pub fn label(self) -> &'static str {
        match self {
            Self::Melee => "Melee",
            Self::Ranged => "Ranged",
            Self::Force => "Force",
            Self::Tech => "Tech",
        }
    }
}
