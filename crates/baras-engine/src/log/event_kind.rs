use baras_types::EventKind;

use super::CombatEvent;
use crate::game_data::{effect_id, effect_type_id};

impl CombatEvent {
    pub fn kind(&self) -> EventKind {
        event_kind(self.effect.type_id, self.effect.id)
    }
}

/// Of a line by its `effect_type_id` and `effect_id`, as the recorded rows have them
pub fn event_kind(effect_type_id: i64, effect_id: i64) -> EventKind {
    use EventKind as K;
    match effect_type_id {
        effect_type_id::APPLYEFFECT => match effect_id {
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
        effect_type_id::PHASE_EVENT => match effect_id {
            effect_id::RAID_STARTED => K::RaidStarted,
            effect_id::RAID_ENDED => K::RaidEnded,
            _ => K::Other,
        },
        effect_type_id::EVENT => match effect_id {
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
            _ => K::OtherEvent,
        },
        _ => K::Other,
    }
}
