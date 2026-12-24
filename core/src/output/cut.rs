use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};
use memchr::memmem;

use crate::combat_log::player_ids;
use crate::encounter::summary::EncounterSummary;
use crate::game_data::effect_type_id;

/// Damage and deaths are logged late
const TRAILING_MS: u32 = 5_000;
const DAY_MS: u32 = 24 * 60 * 60 * 1000;

/// Line numbers of a pull, from 1
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PullLines {
    pub first: u64,
    pub last: u64,
    pub area_entered: Option<u64>,
}

impl PullLines {
    pub fn of(summary: &EncounterSummary) -> Option<Self> {
        Some(Self {
            first: summary.event_start_line?,
            last: summary.event_end_line?,
            area_entered: summary.area_entered_line,
        })
    }
}

/// The lines that make the pull parse alone, in log order and as they are in the file: the pull and the seconds after
/// it, the line that entered its area, and the last discipline line of each of its players that has none inside.
pub fn cut_pull<'a>(log: &'a [u8], pull: &PullLines) -> Vec<&'a [u8]> {
    let discipline_id = format!("{{{}}}", effect_type_id::DISCIPLINECHANGED);
    let discipline = memmem::Finder::new(discipline_id.as_bytes());

    let mut area_entered = None;
    let mut disciplines: HashMap<i64, (u64, &[u8])> = HashMap::new();
    let mut players = HashSet::new();
    let mut lines = Vec::new();
    let mut ended_at = None;
    let mut number = 0;
    for line in log.split_inclusive(|b| *b == b'\n').filter(|line| *line != b"\n") {
        number += 1;
        if number < pull.first {
            if Some(number) == pull.area_entered {
                area_entered = Some((number, line));
            }
            if discipline.find(line).is_some()
                && let Some(player) = player_ids(line).next()
            {
                disciplines.insert(player, (number, line));
            }
            continue;
        }
        if number <= pull.last {
            if discipline.find(line).is_some()
                && let Some(player) = player_ids(line).next()
            {
                disciplines.remove(&player);
            }
            players.extend(player_ids(line));
            ended_at = time_of_day_ms(line);
        } else if !ended_at
            .zip(time_of_day_ms(line))
            .is_some_and(|(end, now)| (now + DAY_MS - end) % DAY_MS <= TRAILING_MS)
        {
            break;
        }
        lines.push(line);
    }

    let mut before: Vec<_> = disciplines
        .into_iter()
        .filter(|(player, _)| players.contains(player))
        .map(|(_, line)| line)
        .chain(area_entered)
        .collect();
    before.sort_unstable_by_key(|(number, _)| *number);
    before.into_iter().map(|(_, line)| line).chain(lines).collect()
}

/// The name the game gives a log it starts at this moment
pub fn log_file_name(start: NaiveDateTime) -> String {
    start.format("combat_%Y-%m-%d_%H_%M_%S_%6f.txt").to_string()
}

/// `[HH:MM:SS.mmm]`
fn time_of_day_ms(line: &[u8]) -> Option<u32> {
    let number = |from: usize, to: usize| {
        line.get(from..to)?
            .iter()
            .try_fold(0, |n, b| b.is_ascii_digit().then(|| n * 10 + u32::from(b - b'0')))
    };
    Some(((number(1, 3)? * 60 + number(4, 6)?) * 60 + number(7, 9)?) * 1000 + number(10, 13)?)
}
