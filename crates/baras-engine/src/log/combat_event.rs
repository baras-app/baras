use crate::game_time::GameTime;
use crate::name::Name;

#[derive(Debug, Clone, Default)]
pub struct Ability {
    pub name: Name,
    pub id: i64,
}

pub use baras_types::Position;

#[derive(Debug, Clone, PartialEq, Default, Copy)]
pub enum EntityKind {
    Player,
    Npc,
    Companion,
    #[default]
    Empty,
    SelfReference,
}

#[derive(Debug, Clone, Default)]
pub struct Entity {
    pub name: Name,
    /// Of this one player, companion or NPC
    pub id: i64,
    /// Of its kind, the same in every log; 0 for players
    pub npc_id: i64,
    pub kind: EntityKind,
    pub health: (i32, i32),
    pub position: Option<Position>,
}

#[derive(Debug, Clone)]
pub struct CombatEvent {
    pub line_number: u64,
    pub timestamp: GameTime,
    pub source: Entity,
    pub target: Entity,
    pub ability: Ability,
    pub effect: Effect,
    pub details: Details,
}

#[derive(Debug, Clone, Default)]
pub struct Effect {
    pub type_name: Name,
    pub type_id: i64,
    pub name: Name,
    pub id: i64,
    pub difficulty_name: Name,
    pub difficulty_id: i64,
    pub discipline_name: Name,
    pub discipline_id: i64,
    /// e.g. `he3000` (empty otherwise)
    pub server: Name,
}

/// What a RaidStarted or RaidEnded line says, as the game writes it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaidMarker {
    /// Of the boss, the same in every log
    pub encounter_id: i64,
    pub pull_id: u32,
    /// Present at that moment, not the group size
    pub players: u8,
    /// 1 is story, 2 is veteran and master
    pub difficulty: u8,
    pub nightmare: bool,
}

#[derive(Debug, Clone)]
pub struct Details {
    pub damage: i32,
    pub is_crit: bool,
    pub is_reflect: bool,
    pub damage_effective: i32,
    pub damage_type: Name,
    pub damage_type_id: i64,
    pub defense_type_id: i64,
    pub damage_absorbed: i32,
    pub threat: f32,
    pub heal_amount: i32,
    pub heal_effective: i32,
    pub charges: i32,
    pub ability_id: i64,
    /// Spend, Restore or FallingDamage amount, kept out of the damage fields (a fall's source is the player). Also
    /// the 8.0 DisciplineChanged item rating and the durability fraction.
    pub resource_amount: f32,
    /// Boxed: a few lines per log have one
    pub raid: Option<Box<RaidMarker>>,
}

impl Details {
    /// The log writes no defense type for a hit a shield or barrier swallowed whole, so that one reads as `Absorbed`
    pub(crate) fn trigger_defense_type(&self) -> i64 {
        if self.defense_type_id == 0 && self.damage_effective == 0 && self.damage_absorbed > 0 {
            crate::game_data::defense_type::ABSORBED
        } else {
            self.defense_type_id
        }
    }
}

impl Default for Details {
    fn default() -> Self {
        Self {
            damage: 0,
            is_crit: false,
            is_reflect: false,
            damage_effective: 0,
            damage_type: Name::default(),
            damage_type_id: 0,
            defense_type_id: 0,
            damage_absorbed: 0,
            threat: 0.0,
            heal_amount: 0,
            heal_effective: 0,
            charges: 0,
            ability_id: 0,
            resource_amount: 0.0,
            raid: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Details;
    use crate::game_data::defense_type;

    fn hit(effective: i32, absorbed: i32, defense: i64) -> Details {
        Details {
            damage: effective + absorbed,
            damage_effective: effective,
            damage_absorbed: absorbed,
            defense_type_id: defense,
            ..Details::default()
        }
    }

    #[test]
    fn a_fully_absorbed_hit_is_an_absorbed_result() {
        assert_eq!(hit(0, 27090, 0).trigger_defense_type(), defense_type::ABSORBED);
        assert_eq!(hit(5000, 1200, 0).trigger_defense_type(), 0);
        assert_eq!(
            hit(0, 0, defense_type::SHIELD).trigger_defense_type(),
            defense_type::SHIELD
        );
        assert_eq!(hit(4000, 0, 0).trigger_defense_type(), 0);
    }
}
