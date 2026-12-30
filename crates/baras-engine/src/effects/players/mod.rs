mod conditions;
mod filters;
mod game_effects;
mod health;
mod uses;

use std::collections::HashMap;

use baras_types::InstanceKind;

use crate::engine::Talents;
use crate::fight::Fight;
use crate::game_data::Discipline;
use crate::log::EntityKind;
use crate::signal::Party;

use game_effects::GameEffects;
pub(in crate::effects) use health::Kill;

/// Who logs, what everyone plays, whom they have targeted and what is on them
#[derive(Debug, Default)]
pub(in crate::effects) struct Players {
    pub(in crate::effects) local_id: Option<i64>,
    pub(in crate::effects) local_discipline: Option<Discipline>,
    pub(in crate::effects) disciplines: HashMap<i64, Discipline>,
    pub(in crate::effects) targets: HashMap<i64, Party>,
    pub(in crate::effects) talents: Talents,
    pub(in crate::effects) is_pvp: bool,
    pub(in crate::effects) content: InstanceKind,
    pub(in crate::effects) game_effects: GameEffects,
}

impl Players {
    pub(in crate::effects) fn set_discipline(&mut self, player_id: i64, discipline_id: i64) {
        let discipline = Discipline::from_guid(discipline_id);
        match discipline {
            Some(discipline) => self.disciplines.insert(player_id, discipline),
            None => self.disciplines.remove(&player_id),
        };
        if self.local_id == Some(player_id) {
            self.local_discipline = discipline;
        }
    }

    pub(in crate::effects) fn is_republic(&self, player_id: i64) -> bool {
        self.disciplines.get(&player_id).is_some_and(|d| d.is_republic())
    }

    /// `targets` may be more up to date than the engine's (works outside combat) when the signal still reports
    /// the caster as target. A target found this way counts as one without an NPC class id.
    pub(in crate::effects) fn cast_target(&self, source: Party, target: Party, encounter: &Fight) -> Party {
        if target.id != 0 && target.id != source.id {
            return target;
        }
        if let Some(current) = self.targets.get(&source.id) {
            return Party { npc_id: 0, ..*current };
        }
        let Some(id) = encounter.roster.get_current_target(source.id) else {
            return source;
        };
        let player = encounter.roster.players.get(&id);
        Party {
            id,
            npc_id: 0,
            kind: match player {
                Some(_) => EntityKind::Player,
                None => EntityKind::Npc,
            },
            name: player.map_or(source.name, |player| player.name),
        }
    }
}
