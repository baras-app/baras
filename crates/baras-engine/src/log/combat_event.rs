use crate::intern::{IStr, empty_istr};
use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
pub struct Action {
    pub name: IStr,
    pub action_id: i64,
}

impl Default for Action {
    fn default() -> Self {
        Self {
            name: empty_istr(),
            action_id: 0,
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
    pub name: IStr,
    pub class_id: i64,
    pub log_id: i64,
    pub entity_type: EntityKind,
    pub health: (i32, i32),
    pub position: Option<Position>,
}

impl Default for Entity {
    fn default() -> Self {
        Self {
            name: empty_istr(),
            class_id: 0,
            log_id: 0,
            entity_type: EntityKind::default(),
            health: (0, 0),
            position: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CombatEvent {
    pub line_number: u64,
    pub timestamp: NaiveDateTime,
    pub source_entity: Entity,
    pub target_entity: Entity,
    pub action: Action,
    pub effect: Effect,
    pub details: Details,
}

#[derive(Debug, Clone)]
pub struct Effect {
    pub type_name: IStr,
    pub type_id: i64,
    pub effect_name: IStr,
    pub effect_id: i64,
    pub difficulty_name: IStr,
    pub difficulty_id: i64,
    pub discipline_name: IStr,
    pub discipline_id: i64,
    /// e.g. `he3000` (empty otherwise)
    pub server: IStr,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            type_name: empty_istr(),
            type_id: 0,
            effect_name: empty_istr(),
            effect_id: 0,
            difficulty_name: empty_istr(),
            difficulty_id: 0,
            discipline_name: empty_istr(),
            discipline_id: 0,
            server: empty_istr(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Details {
    pub damage: i32,
    pub is_crit: bool,
    pub is_reflect: bool,
    pub damage_effective: i32,
    pub damage_type: IStr,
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
            damage_type: empty_istr(),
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
