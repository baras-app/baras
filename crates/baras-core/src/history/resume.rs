//! Recovery for logs that start mid-session.
//! After a crash or disconnect the game resumes logging into a new file
//! without the `AreaEntered` and `DisciplineChanged` lines it writes on
//! entry, because the player never re-entered the area. The previous log's
//! history file remembers the area it ended in (an instanced visit, or the
//! open-world area it was roaming) and who was playing; once the new log
//! shows that player and an NPC carrying the area's id prefix, both lines can be replayed.

use std::path::Path;

use chrono::NaiveDateTime;

use baras_types::history::{InstanceVisit, NPC_COUNTER_SPAN};

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use super::time::ISO;
use crate::combat_log::{CombatEvent, Effect, Entity, EntityType};
use crate::context::intern;
use crate::engine::Engine;
use crate::game_data::effect_type_id;
use crate::state::ipc::WorkerPlayerDiscipline;

/// Reconnecting takes minutes; past this the prefix may belong to another instance.
const MAX_RESUME_GAP_SECS: i64 = 2 * 3600;
const ROAMING_SINCE: u32 = 8;

pub struct AreaResume {
    previous: String,
    visit: InstanceVisit,
    player: WorkerPlayerDiscipline,
    last_seen: NaiveDateTime,
    player_seen: bool,
}

impl AreaResume {
    /// None unless its history recorded both, or when a log without history sits in between (the player may
    /// have moved on in it).
    pub fn for_log(log_path: &Path) -> Option<Self> {
        let log_name = log_path.file_name()?.to_str()?;
        let current = history_file_name(log_name);
        let dir = history_dir().ok()?;
        let previous = std::fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with("combat_") && n.ends_with(".json") && *n < current)
            .max()?;
        let history = LogHistory::load(&dir.join(previous)).ok()?.history;
        let unrecorded_between = std::fs::read_dir(log_path.parent()?).ok()?.any(|e| {
            e.is_ok_and(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with("combat_") && n > history.filename.as_str() && n < log_name)
                    && e.metadata().is_ok_and(|m| m.len() > 0)
            })
        });
        if unrecorded_between {
            return None;
        }
        let visit = match history.continuity.roaming {
            Some(roaming) => roaming,
            None => history
                .visits
                .last()
                .filter(|v| v.prefix != 0 || history.version >= ROAMING_SINCE)?
                .clone(),
        };
        let last_seen = history
            .pulls
            .iter()
            .filter_map(|p| p.end_time.as_deref())
            .chain(std::iter::once(visit.entered.as_str()))
            .filter_map(|t| NaiveDateTime::parse_from_str(t, ISO).ok())
            .max()?;
        Some(Self {
            previous: history.filename,
            visit,
            player: history.player?,
            last_seen,
            player_seen: false,
        })
    }

    /// For the log that comes right after `log`, which `engine` has read to its end
    pub(crate) fn after(engine: &Engine, log: &Path) -> Option<Self> {
        let cache = engine.cache();
        let player = cache.player_disciplines.get(&cache.player.id)?;
        Some(Self {
            previous: log.file_name()?.to_str()?.to_owned(),
            visit: cache.roaming.as_ref().or(cache.visits.last())?.clone(),
            player: WorkerPlayerDiscipline::from_player(player),
            last_seen: engine.last_line_at()?.naive(),
            player_seen: false,
        })
    }

    /// For a finished log, read whole: the previous log's name and the entry lines this one never got, dated like its
    /// first line. None when it has its own entry, or nothing in it proves the player still was there.
    pub fn entry_before(log_path: &Path, events: &[CombatEvent]) -> Option<(String, [CombatEvent; 2])> {
        let enters_area = |e: &CombatEvent| e.effect.type_id == effect_type_id::AREAENTERED;
        let first = events.first().filter(|e| !enters_area(e))?;
        let mut resume = Self::for_log(log_path)?;
        let entry = events
            .iter()
            .take_while(|e| !enters_area(e))
            .find_map(|e| resume.entry_events(e))?
            .ok()?;
        let entry = entry.map(|line| CombatEvent {
            line_number: first.line_number,
            timestamp: first.timestamp,
            ..line
        });
        Some((resume.previous, entry))
    }

    pub fn previous_log(&self) -> &str {
        &self.previous
    }

    /// Once the remembered player showed and `event` involves an NPC of the remembered area (any event when the
    /// area showed no NPC). `Err` when an NPC proves it is another place, or too much time has passed.
    pub fn entry_events(&mut self, event: &CombatEvent) -> Option<Result<[CombatEvent; 2], ()>> {
        let sides = [&event.source_entity, &event.target_entity];
        self.player_seen |= sides
            .iter()
            .any(|e| e.entity_type == EntityType::Player && e.log_id == self.player.entity_id);
        if !(0..=MAX_RESUME_GAP_SECS).contains(&(event.timestamp - self.last_seen).num_seconds()) {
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
                name: intern(&self.player.name),
                log_id: self.player.entity_id,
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
