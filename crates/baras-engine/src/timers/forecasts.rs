//! Dynamic bars follow what the boss model says about their ability

use chrono::NaiveDateTime;

use super::active::secs_until;
use super::reactive::Forecast;
use super::{TimerManager, TimerMode};
use crate::cue::FiredAlert;
use crate::game_data::Difficulty;
use crate::signal::GameSignal;

impl TimerManager {
    /// None out of combat (the model sees nothing then)
    pub(super) fn model_combat_start(&self, encounter: &crate::encounter::CombatEncounter) -> Option<NaiveDateTime> {
        encounter
            .lifecycle
            .enter_combat_time
            .filter(|_| encounter.lifecycle.state == crate::encounter::EncounterState::InCombat)
    }

    /// Runs before expirations, so a timer whose ability was just cast completes through the normal expiry path.
    pub(super) fn apply_forecasts(
        &mut self,
        signal: &GameSignal,
        encounter: &crate::encounter::CombatEncounter,
        clock_now: NaiveDateTime,
    ) {
        if self.reactive.is_none() {
            return;
        }
        let combat_start = self.model_combat_start(encounter);
        let difficulty = encounter.ident.difficulty;
        let master = matches!(
            difficulty,
            Some(Difficulty::Master4 | Difficulty::Master8 | Difficulty::Master16)
        );
        let Some(reactive) = &mut self.reactive else { return };
        reactive.set_difficulty(difficulty);
        // a changed model moves every bar; otherwise only bars started since the last forecast
        let changed = reactive.observe(signal, combat_start, master);
        // no board on story: nothing there needs it
        let story = matches!(difficulty, Some(Difficulty::Story8 | Difficulty::Story16));
        if changed && self.board_enabled && !story {
            let mut board = reactive
                .board(signal.timestamp())
                .map(|(start, board)| super::reactive::label_board(start, board, &self.definitions));
            if let Some(board) = board.as_mut() {
                let now = (signal.timestamp() - board.start).num_milliseconds() as f64 / 1000.0;
                board.keep_next(self.board.as_ref(), now);
            }
            self.board = board;
        }
        if !changed && !self.run.active_timers.values().any(|t| t.forecast_pending) {
            return;
        }
        let now = signal.timestamp();
        let display = &self.display;
        let mut canceled = Vec::new();
        // blocks a bar was cast from: the pool's next turn cues again
        let mut cast_blocks = Vec::new();
        // bars cast just before their shown zero: (the zero's alert, its block, its own sound owed)
        let mut early_zeros = Vec::new();
        for (key, timer) in &mut self.run.active_timers {
            let Some(def) = self.definitions.get(timer.id()) else {
                continue;
            };
            let pending = std::mem::take(&mut timer.forecast_pending);
            if def.wait_for_ability.is_empty() || timer.is_dropped() || !(changed || pending) {
                continue;
            }
            // the awaited cast happened: a refreshable timer starts over, any other is at zero now
            let awaited = timer.started_at != now && reactive.was_just_cast(&def.wait_for_ability);
            if awaited && timer.block != 0 {
                cast_blocks.push(timer.block);
            }
            // a cast landing within a GCD before the shown zero is that zero: its cue plays now, since the restart
            // below would swallow it
            if awaited
                && timer.shown.is_some()
                && !timer.shown_expiry_fired
                && !timer.role_hidden
                && secs_until(timer.shown_end(), now) <= baras_types::BOSS_GCD_SECS
            {
                timer.shown_expiry_fired = true;
                let own_audio = timer.zero_plays_audio();
                let alert = FiredAlert {
                    alert_text_enabled: timer.alerts_on_expire(),
                    audio_file: timer.look.audio_file.clone(),
                    ..timer.alert(timer.alert_line(), now)
                };
                early_zeros.push((alert, timer.block, own_audio, timer.look.audio_enabled));
            }
            if awaited && def.can_be_refreshed {
                timer.refresh(now);
                timer.apply_display(display, def.window_gcds);
            }
            if awaited && !def.can_be_refreshed {
                timer.end_at_cast(now);
                continue;
            }
            timer.tie_slot = None;
            let (end, tie_slot) = match reactive.forecast(&def.wait_for_ability, now) {
                Forecast::Unknown => continue,
                // only a change in the model removes a bar: a first forecast may predate its phase
                Forecast::NotPossible if !changed => continue,
                Forecast::NotPossible => {
                    canceled.push(key.clone());
                    continue;
                }
                Forecast::At(time) => (time.max(now), None),
                Forecast::Shared(time, _) => (time.max(now), Some(time)),
                // a near tie never pulls an opted-in running bar earlier (Overcharge after Revan's Force Bond)
                Forecast::Tied(time) if def.hold_on_near_tie && timer.started_at != now && time < timer.expires_at => {
                    continue;
                }
                Forecast::Tied(time) => (time.max(now), None),
            };
            timer.tie_slot = tie_slot;
            if end != timer.expires_at {
                timer.move_end(end, now);
            }
        }
        for (mut alert, block, own_audio, bar_audio) in early_zeros {
            // a bar in a block is silent: its block plays the sound. The cast bar has left the block by now, so its
            // own audio setting still counts for the block
            if block == 0 {
                alert.audio_enabled = own_audio;
            } else if self.take_block_sound(block, bar_audio, now) {
                alert.audio_enabled = true;
                alert.audio_file = Some(self.display.block_sound.clone());
            }
            if alert.audio_enabled || alert.alert_text_enabled {
                self.cues.push(alert);
            }
        }
        self.group_ties();
        self.latch_blocks(now);
        for id in cast_blocks {
            self.rearm_block(id);
        }
        self.sync_block_cues(now);
        for key in canceled {
            if self.mode == TimerMode::Replay {
                self.model_removals.push(key.definition_id.clone());
            }
            self.cancel_active(key, clock_now);
        }
    }
}
