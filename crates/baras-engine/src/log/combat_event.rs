use crate::name::Name;
use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
pub struct Ability {
    pub name: Name,
    pub id: i64,
}

impl Default for Ability {
    fn default() -> Self {
        Self {
            name: Name::default(),
            id: 0,
        }
    }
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

#[derive(Debug, Clone)]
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

impl Default for Entity {
    fn default() -> Self {
        Self {
            name: Name::default(),
            id: 0,
            npc_id: 0,
            kind: EntityKind::default(),
            health: (0, 0),
            position: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CombatEvent {
    pub line_number: u64,
    pub timestamp: NaiveDateTime,
    pub source: Entity,
    pub target: Entity,
    pub ability: Ability,
    pub effect: Effect,
    pub details: Details,
}

#[derive(Debug, Clone)]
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

impl Default for Effect {
    fn default() -> Self {
        Self {
            type_name: Name::default(),
            type_id: 0,
            name: Name::default(),
            id: 0,
            difficulty_name: Name::default(),
            difficulty_id: 0,
            discipline_name: Name::default(),
            discipline_id: 0,
            server: Name::default(),
        }
    }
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
