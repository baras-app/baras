mod alacrity_buffs;
#[cfg(feature = "query")]
mod attack_types;
mod boss_registry;
mod bosses;
#[cfg(feature = "query")]
mod channel_abilities;
#[cfg(feature = "query")]
mod defensive_cooldowns;
mod discipline;
mod discipline_abilities;
mod effects;
mod internal_names;
mod interrupt_abilities;
mod level_floor;
#[cfg(feature = "query")]
mod long_cooldowns;
mod mirror_abilities;
#[cfg(feature = "query")]
mod npc_radius;
#[cfg(feature = "query")]
mod off_gcd_abilities;
mod patches;
mod pvp_instance;
mod raid_debuffs;
mod raids;
mod shield_absorbs;
#[cfg(feature = "query")]
mod taunt_effects;
mod world_bosses;

pub(crate) use alacrity_buffs::{ALACRITY_BUFFS, AlacrityBuff};
#[cfg(feature = "query")]
pub(crate) use attack_types::ATTACK_TYPES;
pub(crate) use boss_registry::set_defined_entities;
pub use bosses::{BossInfo, ContentType, Difficulty, difficulty_id, is_boss, lookup_boss};
#[cfg(feature = "query")]
pub(crate) use channel_abilities::{cast_secs, channel_proc, channel_proc_effects, channel_secs, channel_ticks};
#[cfg(feature = "query")]
pub(crate) use defensive_cooldowns::{is_defensive_ability, is_defensive_effect};
pub use discipline::{Class, Discipline, DisciplineFilter, Role};
pub(crate) use discipline_abilities::{narrow_disciplines, resolved_discipline};
pub use effects::*;
pub(crate) use internal_names::{internal_name, model_ability_name};
#[cfg(feature = "query")]
pub(crate) use interrupt_abilities::CLEANSE_ABILITIES;
pub(crate) use interrupt_abilities::INTERRUPT_ABILITIES;
pub use level_floor::level_floor;
#[cfg(feature = "query")]
pub(crate) use long_cooldowns::is_long_cooldown;
pub use mirror_abilities::{MIRROR_ABILITIES, MirrorAbility};
#[cfg(feature = "query")]
pub(crate) use npc_radius::npc_radius;
#[cfg(feature = "query")]
pub(crate) use off_gcd_abilities::{is_conditional_off_gcd, is_off_gcd};
pub use pvp_instance::{
    ARENA_ROUND_END_ABILITY_IDS, DESERTER_DETECTION_EFFECT_IDS, MEDALS_EFFECT_ID, PvpAreaKind, REBIRTH_ABILITY_ID,
    is_pvp_area, pvp_area_ids, pvp_area_kind, pvp_match_label,
};
pub use raid_debuffs::{RAID_DEBUFF_DISCIPLINES, RAID_DEBUFFS};
pub(crate) use raids::release_rank;
pub(crate) use shield_absorbs::get_shield_info;
#[cfg(feature = "query")]
pub(crate) use taunt_effects::TAUNT_EFFECTS;

pub use patches::{game_version_at, is_live_patch, server_name};
