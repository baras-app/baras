use super::Engine;
use crate::state::ipc::ParseWorkerOutput;

impl Engine {
    /// Goes on where the parse worker stopped: the next line to push is `next_line`, the next fight gets the id
    /// `encounter_count`. For a new engine, with its encounters and effects already set. The clock starts with that line.
    #[doc(hidden)]
    pub fn resume_after(&mut self, parsed: &ParseWorkerOutput) {
        let cache = &mut self.cache;
        cache.restore_from_worker_output(parsed);
        cache.set_next_encounter_id(parsed.encounter_count as u64);
        cache.push_new_encounter();
        if cache.player_initialized {
            let id = cache.player.id;
            // The worker's player has no discipline id
            let discipline_id = cache.player_disciplines.get(&id).map_or(0, |p| p.discipline_id);
            if let Some(effects) = &mut self.effects {
                effects.set_player_context(id, discipline_id);
            }
            if let Some(part) = &mut self.encounters {
                part.timers.set_player_context(id, discipline_id);
            }
        }
        if let Some(part) = &mut self.encounters {
            part.enter_area(cache.current_area.area_id, cache);
        }
        cache.restore_timer_start_fired();
    }
}
