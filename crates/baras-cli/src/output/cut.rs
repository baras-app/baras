use baras_engine::GameTime;
use hashbrown::{HashMap, HashSet};
use jiff::civil::Time;
use memchr::memmem;

use baras_engine::fight::summary::FinishedFight;
use baras_engine::game_data::{effect_id, effect_type_id};
use baras_engine::log::{line_time, lines, player_ids};

/// Damage and deaths are logged late
const TRAILING_MS: i64 = 5_000;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Line numbers of a fight, from 1
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FightLines {
    pub first: u64,
    pub last: u64,
    pub area_entered: Option<u64>,
}

impl FightLines {
    pub fn of(fight: &FinishedFight) -> Option<Self> {
        Some(Self {
            first: fight.event_start_line?,
            last: fight.event_end_line?,
            area_entered: fight.area_entered_line,
        })
    }
}

/// The lines that make the fight parse alone, in log order and as they are in the file: the fight and the seconds after
/// it, the line that entered its area, and the last discipline line of each of its players that has none inside.
pub fn cut_fight<'a>(log: &'a [u8], fight: &FightLines) -> Vec<&'a [u8]> {
    let discipline_id = format!("{{{}}}", effect_type_id::DISCIPLINECHANGED);
    let discipline = memmem::Finder::new(discipline_id.as_bytes());

    let enter_combat_id = format!("{{{}}}", effect_id::ENTERCOMBAT);
    let enter_combat = memmem::Finder::new(enter_combat_id.as_bytes());

    let mut area_entered = None;
    let mut disciplines: HashMap<i64, (u64, &[u8])> = HashMap::new();
    let mut players = HashSet::new();
    let mut inside = Vec::new();
    let mut ended_at = None;
    let mut number = 0;
    for line in lines(log) {
        number += 1;
        if number < fight.first {
            if Some(number) == fight.area_entered {
                area_entered = Some((number, line));
            }
            if discipline.find(line).is_some()
                && let Some(player) = player_ids(line).next()
            {
                disciplines.insert(player, (number, line));
            }
            continue;
        }
        if number <= fight.last {
            if discipline.find(line).is_some()
                && let Some(player) = player_ids(line).next()
            {
                disciplines.remove(&player);
            }
            players.extend(player_ids(line));
            ended_at = line_time(line);
        } else if enter_combat.find(line).is_some()
            || !ended_at
                .zip(line_time(line))
                .is_some_and(|(end, now)| ms_between(end, now) <= TRAILING_MS)
        {
            break;
        }
        inside.push(line);
    }

    let mut before: Vec<_> = disciplines
        .into_iter()
        .filter(|(player, _)| players.contains(player))
        .map(|(_, line)| line)
        .chain(area_entered)
        .collect();
    before.sort_unstable_by_key(|(number, _)| *number);
    before.into_iter().map(|(_, line)| line).chain(inside).collect()
}

/// The name the game gives a log it starts at this moment
pub fn log_file_name(start: GameTime) -> String {
    start.naive().strftime("combat_%Y-%m-%d_%H_%M_%S_%6f.txt").to_string()
}

/// Across midnight too
fn ms_between(end: Time, now: Time) -> i64 {
    (now.duration_since(end).as_millis() as i64).rem_euclid(DAY_MS)
}
