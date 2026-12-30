use serde::{Deserialize, Serialize};

/// What a line reports. The engine works it out from the line's ids
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EventKind {
    Damage,
    Heal,
    /// Any other effect that was applied: buffs, debuffs, taunts
    EffectApplied,
    EffectRemoved,
    ChargesChanged,
    /// Energy, force, heat or ammo
    Spend,
    Restore,
    AbilityActivated,
    AbilityDeactivated,
    AbilityInterrupted,
    AbilityCanceled,
    AbilityFailed,
    EnterCombat,
    ExitCombat,
    TargetSet,
    TargetCleared,
    Threat,
    Taunt,
    Death,
    Revive,
    /// The player is the source, and there is no target
    FallDamage,
    AreaEntered,
    DisciplineChanged,
    Durability,
    /// The game's own start and end of an operation boss pull
    RaidStarted,
    RaidEnded,
    /// An event with none of the above, such as taking cover
    OtherEvent,
    /// A kind of line that is not known
    Other,
}
