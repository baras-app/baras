//! The boss's priority board from its model, named from game data. Display only: nothing on it is a
//! prediction, so nothing on it moves.

use std::collections::HashMap;
use std::sync::Arc;

use baras_types::BoardAbility;
use chrono::NaiveDateTime;

use super::Board;
use crate::game_data::model_ability_name;
use crate::timers::TimerDefinition;

/// The board in seconds since `start` (the combat's start)
#[derive(Debug, Clone, PartialEq)]
pub struct BossBoard {
    pub start: NaiveDateTime,
    /// The ability the boss is casting: (it, start, end of its hold)
    pub turn: Option<(BoardAbility, f64, f64)>,
    /// One per ability on a cooldown, highest priority first
    pub rows: Vec<BossBoardRow>,
    /// The next major cast: the hold's end, or the soonest free row if later. Fixed when the boss starts
    /// a cast, so a late cast holds the countdown at zero instead of moving it. None = none this phase
    pub next: Option<f64>,
    /// When the current cast was canceled (or interrupted): the countdown restarted there
    pub canceled_at: Option<f64>,
    /// The current cast is one of the rows (a major cast), not a scripted one
    turn_is_row: bool,
    turn_failed: bool,
}

impl BossBoard {
    /// Shift guard: only a major cast, or its cancel, restarts the countdown. While the boss is on the same
    /// cast, or makes a cast that is no row (the bite after its immobilize, a scripted phase cast), the
    /// previous countdown and its bar stay: a late cast holds at zero instead of the bar jumping back.
    /// A cancel restarts it at `now` (raiders see the cast bar break in game)
    pub(in crate::timers) fn keep_next(&mut self, previous: Option<&BossBoard>, now: f64) {
        let Some(prev) = previous.filter(|p| p.next.is_some()) else {
            return;
        };
        let same_turn = prev.turn.as_ref().map(|t| t.1) == self.turn.as_ref().map(|t| t.1);
        if same_turn && self.turn_failed {
            self.canceled_at = if prev.turn_failed { prev.canceled_at } else { Some(now) };
            if prev.turn_failed {
                self.next = prev.next;
            }
        } else if same_turn {
            self.next = prev.next;
        } else if !self.turn_is_row {
            self.next = prev.next;
            self.turn.clone_from(&prev.turn);
            self.turn_is_row = prev.turn_is_row;
            // the kept turn keeps its Canceled marker
            self.turn_failed = prev.turn_failed;
            self.canceled_at = prev.canceled_at;
        }
    }
}

/// A board row in seconds since `start`
#[derive(Debug, Clone, PartialEq)]
pub struct BossBoardRow {
    pub ability: BoardAbility,
    pub prio: i32,
    /// Fixed at its cast (infinite = not usable in this stage)
    pub off_cooldown: f64,
    /// Also after lockout tags
    pub free: f64,
    pub last: Option<f64>,
}

/// Named from game data; colored like the boss timer its cast starts (the first by id), so the board
/// matches Timers A/B and follows the user's color edits
pub(in crate::timers) fn label(
    start: NaiveDateTime,
    board: Board,
    definitions: &HashMap<String, Arc<TimerDefinition>>,
) -> BossBoard {
    let ability = |shown: i64, cast: i64| {
        let name = model_ability_name(shown)?;
        let color = definitions
            .values()
            .filter(|d| d.enabled && d.trigger.matches_ability(cast as u64, None))
            .min_by(|a, b| a.id.cmp(&b.id))
            .map(|d| d.color);
        Some(BoardAbility {
            name: name.to_string(),
            icon_ability_id: shown as u64,
            color,
        })
    };
    let turn_is_row = board.turn.is_some_and(|(id, ..)| board.rows.iter().any(|r| r.id == id));
    let turn = board.turn.and_then(|(id, from, to)| {
        let shown = board.rows.iter().find(|r| r.id == id).map_or(id, |r| r.shown);
        Some((ability(shown, id)?, from, to))
    });
    // only what the boss can cast in this phase: the rest shows once it comes back. In downtime (none)
    // every row, which the overlay hides unless the user turned Hide During Downtime off
    let usable = |row: &super::BoardRow| row.usable && row.off_cooldown.is_finite();
    let downtime = !board.rows.iter().any(usable);
    let mut rows: Vec<BossBoardRow> = board
        .rows
        .into_iter()
        .filter(|row| downtime || usable(row))
        .filter_map(|row| {
            Some(BossBoardRow {
                ability: ability(row.shown, row.id)?,
                prio: row.prio,
                off_cooldown: row.off_cooldown,
                free: row.free,
                last: row.last,
            })
        })
        .collect();
    rows.sort_by(|a, b| b.prio.cmp(&a.prio).then_with(|| a.ability.name.cmp(&b.ability.name)));
    let hold = turn.as_ref().map_or(f64::NEG_INFINITY, |t| t.2);
    let next = rows
        .iter()
        .map(|r| r.free)
        .filter(|f| f.is_finite())
        .reduce(f64::min)
        .map(|f| f.max(hold));
    BossBoard {
        start,
        turn,
        rows,
        next,
        canceled_at: None,
        turn_is_row,
        turn_failed: board.failed,
    }
}
