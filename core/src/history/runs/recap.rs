//! One run's recap: boss order, and what each player did over the whole run,
//! boss pulls and trash fights totalled separately.

use hashbrown::{HashMap, HashSet};

use baras_types::history::{
    PlayerSpec, PullRow, RunBoss, RunDetail, RunPlayer, RunSummary, Totals, TrashFight, difficulty_parts,
};

use super::end_ms;
use crate::game_data::Discipline;
use crate::history::catalog::AreaCatalog;
use crate::history::store::{PullRecord, TrashRecord};
use crate::history::time::iso_of;

#[derive(Default)]
struct Acc {
    /// Disciplines in order of first appearance
    specs: Vec<(Discipline, String)>,
    /// Item rating at the latest pull that logged one, with that pull's start
    item_rating: Option<(i64, u16)>,
    pulls: u32,
    trash_fights: u32,
    deaths_boss: u32,
    deaths_trash: u32,
    first_deaths: u32,
    boss: Totals,
    trash: Totals,
    combat_secs: i64,
    deaths_by_boss: Vec<u32>,
}

fn entry<'a, 'n>(acc: &'a mut HashMap<&'n str, Acc>, name: &'n str, bosses: usize) -> &'a mut Acc {
    acc.entry(name).or_insert_with(|| Acc {
        deaths_by_boss: vec![0; bosses],
        ..Default::default()
    })
}

/// The trash fights of `trash` inside the run's window, in its area and difficulty
fn run_trash<'a>(run: &RunSummary, window: Option<(i64, i64)>, trash: &[&'a TrashRecord]) -> Vec<&'a TrashRecord> {
    let Some((start, end)) = window else {
        return Vec::new();
    };
    let mut out: Vec<&TrashRecord> = trash
        .iter()
        .copied()
        .filter(|t| t.area_id == run.area_id && t.difficulty == run.difficulty)
        .filter(|t| t.start_ms >= start && t.start_ms < end)
        .collect();
    out.sort_by_key(|t| t.start_ms);
    out.dedup_by_key(|t| t.start_ms);
    out
}

/// `records` and `trash` are the full records of every log the run touches;
/// only those belonging to the run are read.
pub(in crate::history) fn run_detail(
    run: RunSummary,
    rows: Vec<PullRow>,
    records: &[&PullRecord],
    trash: &[&TrashRecord],
    window: Option<(i64, i64)>,
    catalog: &AreaCatalog,
) -> RunDetail {
    let bosses = bosses(&run, &rows, catalog);
    let boss_of: HashMap<i64, usize> = rows
        .iter()
        .filter_map(|r| Some((r.start_ms, bosses.iter().position(|b| b.name == r.boss)?)))
        .collect();

    let mut acc: HashMap<&str, Acc> = HashMap::new();
    let n = bosses.len();
    let in_run: HashSet<i64> = rows.iter().map(|r| r.start_ms).collect();
    for p in records.iter().filter(|p| in_run.contains(&p.start_ms)) {
        for line in &p.roster {
            let a = entry(&mut acc, &line.name, n);
            a.pulls += 1;
            a.boss += line.totals;
            a.combat_secs += p.duration_secs;
            if let Some(r) = line.item_rating
                && a.item_rating.is_none_or(|(at, _)| at < p.start_ms)
            {
                a.item_rating = Some((p.start_ms, r));
            }
            if let Some(d) = line.discipline
                && !a.specs.iter().any(|(x, _)| *x == d)
            {
                a.specs.push((d, line.discipline_name.clone().unwrap_or_default()));
            }
        }
        for (i, d) in p.deaths.iter().enumerate() {
            let a = entry(&mut acc, &d.name, n);
            a.deaths_boss += 1;
            a.first_deaths += u32::from(i == 0);
            if let Some(&b) = boss_of.get(&p.start_ms) {
                a.deaths_by_boss[b] += 1;
            }
        }
    }
    let fights = run_trash(&run, window, trash);
    for t in &fights {
        for line in &t.roster {
            let a = entry(&mut acc, &line.name, n);
            a.trash_fights += 1;
            a.trash += line.totals;
            a.combat_secs += t.duration_secs;
        }
        for name in &t.deaths {
            entry(&mut acc, name, n).deaths_trash += 1;
        }
    }

    let mut players: Vec<RunPlayer> = acc
        .into_iter()
        .map(|(name, a)| RunPlayer {
            name: name.to_string(),
            specs: a
                .specs
                .into_iter()
                .map(|(d, name)| PlayerSpec {
                    discipline: name,
                    discipline_icon: d.icon_name().to_string(),
                    role_icon: d.role().icon_name().to_string(),
                })
                .collect(),
            item_rating: a.item_rating.map(|(_, r)| r),
            pulls: a.pulls,
            trash_fights: a.trash_fights,
            deaths_boss: a.deaths_boss,
            deaths_trash: a.deaths_trash,
            first_deaths: a.first_deaths,
            boss: a.boss,
            trash: a.trash,
            combat_secs: a.combat_secs,
            deaths_by_boss: a.deaths_by_boss,
        })
        .collect();
    // Grouped by the role first played, most damage first within it
    let role = |p: &RunPlayer| p.specs.first().map(|s| s.role_icon.clone());
    let damage = |p: &RunPlayer| p.boss.damage + p.trash.damage;
    players.sort_by(|a, b| (role(a), damage(b), &a.name).cmp(&(role(b), damage(a), &b.name)));

    // Who died first in each pull, with their rating on that pull
    let (first_deaths, first_death_ratings) = rows
        .iter()
        .map(|r| {
            let pull = records.iter().find(|p| p.start_ms == r.start_ms);
            let name = pull.and_then(|p| p.deaths.first()).map(|d| d.name.clone());
            let rating = pull
                .zip(name.as_ref())
                .and_then(|(p, n)| p.roster.iter().find(|l| &l.name == n)?.item_rating);
            (name, rating)
        })
        .unzip();

    RunDetail {
        entered_ms: window.map(|(start, _)| start),
        trash: fights
            .iter()
            .map(|t| TrashFight {
                start_ms: t.start_ms,
                secs: t.duration_secs,
                deaths: t.deaths.len() as u32,
            })
            .collect(),
        run,
        bosses,
        players,
        pulls: rows,
        first_deaths,
        first_death_ratings,
    }
}

/// Definition order first, then anything pulled that the definition lacks
fn bosses(run: &RunSummary, rows: &[PullRow], catalog: &AreaCatalog) -> Vec<RunBoss> {
    let (tier, size) = difficulty_parts(&run.difficulty);
    let tier_key = tier.to_lowercase();
    let mut names: Vec<String> = catalog
        .area(run.area_id)
        .map(|a| a.bosses_at(&tier_key, size).map(|b| b.name.clone()).collect())
        .unwrap_or_default();
    for r in rows {
        if !names.contains(&r.boss) {
            names.push(r.boss.clone());
        }
    }
    names
        .into_iter()
        .map(|name| {
            let pulls: Vec<&PullRow> = rows.iter().filter(|r| r.boss == name).collect();
            let kill = pulls.iter().find(|r| r.success);
            let best = pulls
                .iter()
                .filter(|r| !r.success)
                .filter_map(|r| r.boss_hp_pct.map(|p| (p, *r)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            RunBoss {
                pulls: pulls.len() as u32,
                killed: kill.is_some(),
                kill_time: kill.map(|k| iso_of(end_ms(k))),
                kill_secs: kill.map(|k| (end_ms(k) - run.start_ms) / 1000),
                best_hp_pct: best.map(|(p, _)| p),
                phase: best
                    .and_then(|(_, r)| r.phase.clone())
                    .or_else(|| pulls.last().and_then(|r| r.phase.clone())),
                deaths: pulls.iter().map(|r| u32::from(r.deaths)).sum(),
                skipped: pulls.is_empty(),
                name,
            }
        })
        .collect()
}
