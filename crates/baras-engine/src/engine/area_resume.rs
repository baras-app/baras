//! Recovery for logs that start mid-session.
//! After a crash or disconnect the game resumes logging into a new file
//! without the `AreaEntered` and `DisciplineChanged` lines it writes on
//! entry, because the player never re-entered the area. Whoever read the log
//! before it knows the area it ended in (an instanced visit, or the
//! open-world area it was roaming) and who was playing; once the new log
//! shows that player and an NPC carrying the area's id prefix, both lines can be replayed.

use std::borrow::Borrow;
use std::path::Path;

use baras_types::history::{InstanceVisit, NPC_COUNTER_SPAN};

use super::Engine;
use crate::encounter::roster::PlayerInfo;
use crate::game_data::effect_type_id;
use crate::game_time::GameTime;
use crate::intern::intern;
use crate::log::{CombatEvent, Effect, Entity, EntityType};

/// Reconnecting takes minutes; past this the prefix may belong to another instance.
const MAX_RESUME_GAP_SECS: i64 = 2 * 3600;

pub struct AreaResume {
    previous: String,
    visit: InstanceVisit,
    player: PlayerInfo,
    last_seen: GameTime,
    player_seen: bool,
}

impl AreaResume {
    /// `previous`: the name of the log before, which ended in `visit` at `last_seen`
    pub fn new(previous: String, visit: InstanceVisit, player: PlayerInfo, last_seen: GameTime) -> Self {
        Self {
            previous,
            visit,
            player,
            last_seen,
            player_seen: false,
        }
    }

    /// For the log that comes right after `log`, which `engine` has read to its end
    pub(crate) fn after(engine: &Engine, log: &Path) -> Option<Self> {
        let cache = engine.cache();
        let instances = &cache.instances;
        Some(Self::new(
            log.file_name()?.to_str()?.to_owned(),
            instances.roaming.as_ref().or(instances.visits.last())?.clone(),
            cache.player_disciplines.get(&cache.player.id)?.clone(),
            engine.last_line_at()?,
        ))
    }

    pub fn previous_log(&self) -> &str {
        &self.previous
    }

    /// For a finished log, read whole: the lines it never got, dated like its first one. None when it has its own area
    /// entry, or nothing before that proves the player still was there.
    pub fn entry_before<E: Borrow<CombatEvent>>(
        mut self,
        events: impl IntoIterator<Item = E>,
    ) -> Option<[CombatEvent; 2]> {
        let mut events = events.into_iter().peekable();
        let first = events.peek()?.borrow();
        let (line_number, timestamp) = (first.line_number, first.timestamp);
        let entry = events
            .take_while(|event| event.borrow().effect.type_id != effect_type_id::AREAENTERED)
            .find_map(|event| self.entry_events(event.borrow()))?
            .ok()?;
        Some(entry.map(|line| CombatEvent {
            line_number,
            timestamp,
            ..line
        }))
    }

    /// Once the remembered player showed and `event` involves an NPC of the remembered area (any event when the
    /// area showed no NPC). `Err` when an NPC proves it is another place, or too much time has passed.
    pub(crate) fn entry_events(&mut self, event: &CombatEvent) -> Option<Result<[CombatEvent; 2], ()>> {
        let sides = [&event.source_entity, &event.target_entity];
        self.player_seen |= sides
            .iter()
            .any(|e| e.entity_type == EntityType::Player && e.log_id == self.player.id);
        if !(0..=MAX_RESUME_GAP_SECS).contains(&(event.timestamp - self.last_seen.naive()).num_seconds()) {
            return Some(Err(()));
        }
        if self.visit.prefix != 0 {
            let npc = sides
                .into_iter()
                .find(|e| e.entity_type == EntityType::Npc && e.log_id != 0)?;
            if npc.log_id / NPC_COUNTER_SPAN != self.visit.prefix {
                return Some(Err(()));
            }
        }
        if !self.player_seen {
            return None;
        }
        let line = |effect| CombatEvent {
            line_number: event.line_number,
            timestamp: event.timestamp,
            source_entity: Entity {
                name: self.player.name,
                log_id: self.player.id,
                entity_type: EntityType::Player,
                ..Default::default()
            },
            target_entity: Entity::default(),
            action: Default::default(),
            effect,
            details: Default::default(),
        };
        Some(Ok([
            line(Effect {
                type_id: effect_type_id::AREAENTERED,
                effect_name: intern(&self.visit.area_name),
                effect_id: self.visit.area_id,
                difficulty_name: intern(&self.visit.difficulty),
                difficulty_id: self.visit.difficulty_id,
                server: intern(&self.visit.server),
                ..Default::default()
            }),
            line(Effect {
                type_id: effect_type_id::DISCIPLINECHANGED,
                effect_name: intern(&self.player.class_name),
                effect_id: self.player.class_id,
                discipline_name: intern(&self.player.discipline_name),
                discipline_id: self.player.discipline_id,
                ..Default::default()
            }),
        ]))
    }
}
