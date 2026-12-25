//! PvP rows for the index: what each player did in a match, over its rounds

use baras_types::PvpFaction;
use baras_types::history::{PvpMatchRow, PvpPlayer, PvpRound, PvpStats};

use crate::history::store::{LogHistory, PullRecord, RosterLine};
use crate::history::time::game_time;
use baras_engine::encounter::PhaseType;
use baras_engine::facts::{MatchRound, PvpMatch, pvp_matches};
use baras_engine::game_data::{game_version_at, server_name};

pub(super) fn pvp_rows(log: &LogHistory) -> Vec<PvpMatchRow> {
    let fights: Vec<&PullRecord> = log.pulls.iter().filter(|p| p.kind == PhaseType::PvP).collect();
    let rounds: Vec<MatchRound> = fights.iter().map(|p| round_of(p)).collect();
    pvp_matches(&rounds)
        .iter()
        .map(|played| {
            let group: Vec<&PullRecord> = played.rounds.iter().map(|&i| fights[i]).collect();
            match_from(log, &group, played)
        })
        .collect()
}

fn round_of(p: &PullRecord) -> MatchRound {
    MatchRound {
        start: game_time(p.start_ms),
        duration_secs: p.duration_secs,
        area_id: p.area_id,
        outcome: p.pvp_outcome,
        ends_match: p.pvp_match_end,
    }
}

fn match_from(log: &LogHistory, group: &[&PullRecord], played: &PvpMatch) -> PvpMatchRow {
    let first = group[0];
    let character = log.character();
    let me = group
        .iter()
        .rev()
        .find_map(|p| p.roster.iter().find(|m| m.name == character));

    // Everyone else, deduplicated by name; a later round's discipline wins
    let mut players: Vec<PvpPlayer> = Vec::new();
    for m in group
        .iter()
        .flat_map(|p| p.roster.iter())
        .filter(|m| m.name != character)
    {
        let Some(faction) = m.pvp_faction else { continue };
        let friendly = faction == PvpFaction::Friendly;
        match players.iter_mut().find(|x| x.name == m.name) {
            Some(x) => {
                x.friendly = friendly;
                if m.discipline_name.is_some() {
                    x.discipline = m.discipline_name.clone();
                }
                if m.item_rating.is_some() {
                    x.item_rating = m.item_rating;
                }
            }
            None => players.push(PvpPlayer {
                name: m.name.clone(),
                discipline: m.discipline_name.clone(),
                item_rating: m.item_rating,
                friendly,
                kills: 0,
                deaths: 0,
            }),
        }
    }
    // Killing blows between me and each of them; entity ids are per round's roster
    for p in group {
        let Some(my_id) = p.roster.iter().find(|m| m.name == character).map(|m| m.entity_id) else {
            continue;
        };
        for d in &p.deaths {
            if d.killer == my_id
                && let Some(x) = players.iter_mut().find(|x| x.name == d.name)
            {
                x.kills += 1;
            } else if d.entity_id == my_id
                && let Some(killer) = p.roster.iter().find(|m| m.entity_id == d.killer)
                && let Some(x) = players.iter_mut().find(|x| x.name == killer.name)
            {
                x.deaths += 1;
            }
        }
    }
    players.sort_by(|a, b| b.friendly.cmp(&a.friendly).then_with(|| a.name.cmp(&b.name)));

    let rounds: Vec<PvpRound> = group
        .iter()
        .map(|p| PvpRound {
            encounter_id: p.encounter_id,
            start_ms: p.start_ms,
            won: round_of(p).won(),
            duration_seconds: p.duration_secs,
        })
        .collect();

    let stats = stats_of(group, &character);
    let spec = me.map(RosterLine::spec_labels).unwrap_or_default();
    PvpMatchRow {
        filename: log.filename.clone(),
        path: None,
        start_ms: first.start_ms,
        encounter_id: first.encounter_id,
        character,
        timestamp: first.start_time.clone(),
        server: server_name(&first.server).to_string(),
        game_version: game_version_at(&first.start_time).to_string(),
        area_id: first.area_id,
        map: first.area_name.clone(),
        arena: played.arena,
        won: played.won,
        duration_seconds: rounds.iter().map(|r| r.duration_seconds).sum(),
        rounds,
        discipline: spec.discipline,
        role: spec.role,
        role_icon: spec.role_icon,
        discipline_icon: spec.discipline_icon,
        players,
        stats,
        hidden: false,
    }
}

/// As the scorecard overlay shows them: healing without absorbs. Medals count up through the match, so the
/// highest round's count. None when no round recorded the counters (older history).
fn stats_of(group: &[&PullRecord], character: &str) -> Option<PvpStats> {
    let mut stats: Option<PvpStats> = None;
    for p in group {
        let (Some(score), Some(me)) = (&p.pvp_score, p.roster.iter().find(|m| m.name == character)) else {
            continue;
        };
        let s = stats.get_or_insert_default();
        let t = &me.totals;
        s.damage += t.damage;
        s.healing += t.healing - t.shielding;
        s.protection += t.shielding;
        s.taken += t.taken;
        s.killing_blows += score.killing_blows;
        s.participation_kills += score.participation_kills;
        s.deaths += score.deaths;
        s.medals = s.medals.max(score.medals);
    }
    stats
}
