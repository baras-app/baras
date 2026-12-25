use chrono::TimeDelta;

use crate::encounter::PvpOutcome;
use crate::encounter::summary::FinishedFight;
use crate::game_data::{PvpAreaKind, pvp_area_kind};
use crate::game_time::GameTime;

/// Rounds of one match are never this far apart (queue pop to next round is
/// well under two minutes); a longer gap is a new match on the same map.
const ROUND_GAP: TimeDelta = TimeDelta::minutes(10);

/// One PvP fight: a round of an arena, or a whole warzone
#[derive(Debug, Clone, Copy)]
pub struct MatchRound {
    pub start: GameTime,
    pub duration_secs: i64,
    pub area_id: i64,
    pub outcome: Option<PvpOutcome>,
    /// The log showed the match ending with it
    pub ends_match: bool,
}

impl From<&FinishedFight> for MatchRound {
    fn from(fight: &FinishedFight) -> Self {
        Self {
            start: fight.started_at.whole_second(),
            duration_secs: fight.duration_seconds,
            area_id: fight.area_id,
            outcome: fight.pvp_outcome,
            ends_match: fight.pvp_match_end,
        }
    }
}

impl MatchRound {
    /// None for a timeout and for warzones
    pub fn won(&self) -> Option<bool> {
        match self.outcome {
            Some(PvpOutcome::Win) => Some(true),
            Some(PvpOutcome::Loss) => Some(false),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PvpMatch {
    /// Where they are in the input, in the order they were played
    pub rounds: Vec<usize>,
    pub arena: bool,
    /// None when the rounds didn't decide it (timeouts, a quit) and for every warzone
    pub won: Option<bool>,
}

/// Arena rounds as their best-of-3 matches, each warzone on its own. `rounds` are the PvP fights of one log
pub fn pvp_matches(rounds: &[MatchRound]) -> Vec<PvpMatch> {
    let mut order: Vec<usize> = (0..rounds.len()).collect();
    order.sort_by_key(|&i| rounds[i].start);

    let mut out: Vec<PvpMatch> = Vec::new();
    for i in order {
        let round = &rounds[i];
        match out.last_mut().filter(|open| goes_on_with(open, rounds, round)) {
            Some(open) => {
                open.rounds.push(i);
                open.won = winner(open, rounds);
            }
            None => out.push(PvpMatch {
                rounds: vec![i],
                arena: pvp_area_kind(round.area_id) == Some(PvpAreaKind::Arena),
                won: None,
            }),
        }
    }
    out
}

fn goes_on_with(open: &PvpMatch, rounds: &[MatchRound], next: &MatchRound) -> bool {
    let Some(prev) = open.rounds.last().map(|&i| &rounds[i]) else {
        return false;
    };
    let gap = next.start.naive() - prev.start.plus_secs(prev.duration_secs).naive();
    open.arena
        && prev.area_id == next.area_id
        && gap < ROUND_GAP
        && !prev.ends_match
        && open.rounds.len() < 3
        && open.won.is_none()
}

/// The side with two rounds
fn winner(played: &PvpMatch, rounds: &[MatchRound]) -> Option<bool> {
    let won = |by: bool| played.rounds.iter().filter(|&&i| rounds[i].won() == Some(by)).count() >= 2;
    [true, false].into_iter().find(|&by| won(by))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::pvp_area_ids;

    #[test]
    fn rounds_group_until_one_side_has_two() {
        let of = |kind| pvp_area_ids().find(|id| pvp_area_kind(*id) == Some(kind)).unwrap();
        let (arena, warzone) = (of(PvpAreaKind::Arena), of(PvpAreaKind::Warzone));
        let round = |start, area_id, outcome| MatchRound {
            start: GameTime::default().plus_secs(start),
            duration_secs: 60,
            area_id,
            outcome,
            ends_match: false,
        };
        let (win, loss) = (Some(PvpOutcome::Win), Some(PvpOutcome::Loss));
        let matches = pvp_matches(&[
            round(300, arena, win),
            round(0, arena, win),
            round(150, arena, loss),
            round(450, arena, loss),
            round(1200, arena, loss),
            round(2000, warzone, None),
            round(2100, warzone, None),
        ]);
        let got: Vec<_> = matches.iter().map(|m| (m.rounds.as_slice(), m.won)).collect();
        assert_eq!(
            got,
            [
                (&[1, 2, 0][..], Some(true)),
                (&[3][..], None),
                (&[4][..], None),
                (&[5][..], None),
                (&[6][..], None)
            ]
        );
    }
}
