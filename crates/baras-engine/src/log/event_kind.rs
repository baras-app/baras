use super::CombatEvent;
use crate::game_data::{effect_id, effect_type_id};

/// What a line reports. The ids behind it are in `game_data::effect_type_id` and `game_data::effect_id`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    Other,
}

impl CombatEvent {
    pub fn kind(&self) -> EventKind {
        use EventKind as K;
        match self.effect.type_id {
            effect_type_id::APPLYEFFECT => match self.effect.effect_id {
                effect_id::DAMAGE => K::Damage,
                effect_id::HEAL => K::Heal,
                _ => K::EffectApplied,
            },
            effect_type_id::REMOVEEFFECT => K::EffectRemoved,
            effect_type_id::MODIFYCHARGES => K::ChargesChanged,
            effect_type_id::SPEND => K::Spend,
            effect_type_id::RESTORE => K::Restore,
            effect_type_id::AREAENTERED => K::AreaEntered,
            effect_type_id::DISCIPLINECHANGED => K::DisciplineChanged,
            effect_type_id::AVERAGE_DURABILITY => K::Durability,
            effect_type_id::EVENT => match self.effect.effect_id {
                effect_id::ABILITYACTIVATE => K::AbilityActivated,
                effect_id::ABILITYDEACTIVATE => K::AbilityDeactivated,
                effect_id::ABILITYINTERRUPT => K::AbilityInterrupted,
                effect_id::ABILITYCANCEL => K::AbilityCanceled,
                effect_id::FAILEDEFFECT => K::AbilityFailed,
                effect_id::ENTERCOMBAT => K::EnterCombat,
                effect_id::EXITCOMBAT => K::ExitCombat,
                effect_id::TARGETSET => K::TargetSet,
                effect_id::TARGETCLEARED => K::TargetCleared,
                effect_id::MODIFYTHREAT => K::Threat,
                effect_id::TAUNT => K::Taunt,
                effect_id::DEATH => K::Death,
                effect_id::REVIVED => K::Revive,
                effect_id::FALLING_DAMAGE => K::FallDamage,
                _ => K::Other,
            },
            _ => K::Other,
        }
    }
}
