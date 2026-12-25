use crate::EntitySelector;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Entity Filter
// ─────────────────────────────────────────────────────────────────────────────

/// Matching lives in core since it needs runtime types
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EntityFilter {
    LocalPlayer,
    #[serde(alias = "group_members_except_local")]
    OtherPlayers,
    #[serde(alias = "group_members")]
    AnyPlayer,
    /// PvE: same as AnyPlayer
    AnyFriendlyPlayer,
    /// PvE: never matches
    AnyEnemyPlayer,
    AnyCompanion,
    AnyPlayerOrCompanion,
    AnyExceptLocal,
    CurrentTarget,
    Boss,
    NpcExceptBoss,
    AnyNpc,
    Selector(Vec<EntitySelector>),
    #[default]
    Any,
}

impl EntityFilter {
    pub fn label(&self) -> &'static str {
        match self {
            Self::LocalPlayer => "Local Player",
            Self::OtherPlayers => "Other Players",
            Self::AnyPlayer => "Any Player",
            Self::AnyFriendlyPlayer => "Any Friendly Player (PvP)",
            Self::AnyEnemyPlayer => "Any Enemy Player (PvP)",
            Self::AnyCompanion => "Any Companion",
            Self::AnyPlayerOrCompanion => "Any Player or Companion",
            Self::AnyExceptLocal => "Any Except Local",
            Self::CurrentTarget => "Current Target",
            Self::Boss => "Boss",
            Self::NpcExceptBoss => "Adds (Non-Boss)",
            Self::AnyNpc => "Any NPC",
            Self::Selector(_) => "Specific Selector",
            Self::Any => "Any",
        }
    }

    pub fn default_any() -> Self {
        Self::Any
    }

    pub fn is_any(&self) -> bool {
        matches!(self, Self::Any)
    }

    pub fn is_local_player(&self) -> bool {
        matches!(self, Self::LocalPlayer)
    }

    pub fn is_boss(&self) -> bool {
        matches!(self, Self::Boss)
    }

    pub fn matches_npc_id(&self, npc_id: i64) -> bool {
        match self {
            Self::Selector(selectors) => selectors
                .iter()
                .any(|s| matches!(s, EntitySelector::Id(id) if *id == npc_id)),
            Self::AnyNpc | Self::Boss | Self::NpcExceptBoss | Self::Any => true,
            _ => false,
        }
    }

    pub fn common_options() -> &'static [EntityFilter] {
        &[
            Self::Boss,
            Self::NpcExceptBoss,
            Self::AnyNpc,
            Self::AnyPlayer,
            Self::LocalPlayer,
            Self::Any,
        ]
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::LocalPlayer => "local_player",
            Self::OtherPlayers => "other_players",
            Self::AnyPlayer => "any_player",
            Self::AnyFriendlyPlayer => "any_friendly_player",
            Self::AnyEnemyPlayer => "any_enemy_player",
            Self::AnyCompanion => "any_companion",
            Self::AnyPlayerOrCompanion => "any_player_or_companion",
            Self::AnyExceptLocal => "any_except_local",
            Self::CurrentTarget => "current_target",
            Self::Boss => "boss",
            Self::NpcExceptBoss => "npc_except_boss",
            Self::AnyNpc => "any_npc",
            Self::Selector(_) => "selector",
            Self::Any => "any",
        }
    }

    pub fn source_options() -> &'static [EntityFilter] {
        &[
            Self::Any,
            Self::LocalPlayer,
            Self::OtherPlayers,
            Self::AnyPlayer,
            Self::AnyFriendlyPlayer,
            Self::AnyEnemyPlayer,
            Self::AnyCompanion,
            Self::AnyPlayerOrCompanion,
            Self::AnyExceptLocal,
            Self::CurrentTarget,
            Self::Boss,
            Self::NpcExceptBoss,
            Self::AnyNpc,
        ]
    }

    pub fn target_options() -> &'static [EntityFilter] {
        &[
            Self::Any,
            Self::LocalPlayer,
            Self::OtherPlayers,
            Self::AnyPlayer,
            Self::AnyFriendlyPlayer,
            Self::AnyEnemyPlayer,
            Self::AnyCompanion,
            Self::AnyPlayerOrCompanion,
            Self::AnyExceptLocal,
            Self::CurrentTarget,
            Self::Boss,
            Self::NpcExceptBoss,
            Self::AnyNpc,
        ]
    }
}
