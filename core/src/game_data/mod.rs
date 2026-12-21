mod alacrity_buffs;
mod attack_types;
mod boss_registry;
mod bosses;
mod channel_abilities;
mod defensive_cooldowns;
mod discipline;
mod discipline_abilities;
mod effects;
mod internal_names;
mod interrupt_abilities;
mod long_cooldowns;
mod mirror_abilities;
mod npc_radius;
mod off_gcd_abilities;
mod patches;
mod pvp_instance;
mod raid_debuffs;
mod raids;
mod shield_absorbs;
mod taunt_effects;
mod world_bosses;

pub(crate) use alacrity_buffs::{ALACRITY_BUFFS, AlacrityBuff};
pub(crate) use attack_types::ATTACK_TYPES;
pub(crate) use boss_registry::set_defined_entities;
pub use bosses::{BossInfo, ContentType, Difficulty, difficulty_id, is_boss, lookup_boss};
pub(crate) use channel_abilities::{cast_secs, channel_proc, channel_proc_effects, channel_secs, channel_ticks};
pub(crate) use defensive_cooldowns::{is_defensive_ability, is_defensive_effect};
pub use discipline::{Class, Discipline, DisciplineFilter, Role};
pub(crate) use discipline_abilities::{narrow_disciplines, resolved_discipline};
pub use effects::*;
pub(crate) use internal_names::{internal_name, model_ability_name};
pub(crate) use interrupt_abilities::{CLEANSE_ABILITIES, INTERRUPT_ABILITIES};
pub(crate) use long_cooldowns::is_long_cooldown;
pub use mirror_abilities::{MIRROR_ABILITIES, MirrorAbility};
pub(crate) use npc_radius::npc_radius;
pub(crate) use off_gcd_abilities::{is_conditional_off_gcd, is_off_gcd};
pub use pvp_instance::{
    ARENA_ROUND_END_ABILITY_IDS, DESERTER_DETECTION_EFFECT_IDS, MEDALS_EFFECT_ID, PvpAreaKind, REBIRTH_ABILITY_ID,
    is_pvp_area, pvp_area_ids, pvp_area_kind, pvp_match_label,
};
pub use raid_debuffs::{RAID_DEBUFF_DISCIPLINES, RAID_DEBUFFS};
pub(crate) use raids::release_rank;
pub(crate) use shield_absorbs::get_shield_info;
pub(crate) use taunt_effects::TAUNT_EFFECTS;

pub use patches::{game_version_at, server_name};
