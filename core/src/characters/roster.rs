//! Builds the roster: every character the logs name, merged with the store.

use std::collections::{BTreeMap, BTreeSet};

use hashbrown::HashMap;

use baras_types::characters::{
    CLASSES, CharacterRecord, CharacterRoster, CharacterRow, DisciplineRating, IconLabel, OperationRef, TierBosses,
    TimerCount, character_key, operation_key,
};
use baras_types::history::{PullFilter, PullRow};

use super::lockouts::{lockouts, next_reset, now_utc_ms};
use super::store::CharacterStore;
use crate::game_data::{Class, Discipline, Role, release_rank};
use crate::history::{AreaCatalog, LibraryMeta, PullIndex, history_file_name};

#[derive(Default)]
struct Seen<'a> {
    name: String,
    server: String,
    /// Local-time millis of the newest thing known about the character
    last_ms: i64,
    rows: Vec<&'a PullRow>,
}

impl Seen<'_> {
    fn note(&mut self, started_ms: i64, last_event_ms: Option<i64>, rows: &[PullRow]) {
        let newest = rows.iter().map(|r| r.start_ms + r.duration_seconds * 1000).max();
        self.last_ms = [Some(started_ms), last_event_ms, newest]
            .into_iter()
            .flatten()
            .fold(self.last_ms, i64::max);
    }
}

/// Classes the character logged, newest first, one entry per class
fn logged_classes(rows: &[&PullRow]) -> Vec<Class> {
    let mut sorted: Vec<&&PullRow> = rows.iter().filter(|r| r.discipline.is_some()).collect();
    sorted.sort_by_key(|r| std::cmp::Reverse(r.start_ms));
    let mut classes: Vec<Class> = Vec::new();
    for r in sorted {
        if let Some(c) = r
            .discipline
            .as_deref()
            .and_then(Discipline::from_name)
            .map(|d| d.class())
            && !classes.contains(&c)
        {
            classes.push(c);
        }
    }
    classes
}

/// Rating of the newest pull per discipline, newest first
fn item_ratings(rows: &[&PullRow]) -> Vec<DisciplineRating> {
    let mut sorted: Vec<&&PullRow> = rows.iter().filter(|r| r.item_rating.is_some()).collect();
    sorted.sort_by_key(|r| std::cmp::Reverse(r.start_ms));
    let mut out: Vec<DisciplineRating> = Vec::new();
    for r in sorted {
        if let (Some(d), Some(item_rating)) = (r.discipline.as_deref(), r.item_rating)
            && !out.iter().any(|o| o.discipline == d)
        {
            out.push(DisciplineRating {
                discipline: d.to_string(),
                icon: r.discipline_icon.clone().unwrap_or_default(),
                item_rating,
            });
        }
    }
    out
}

fn disciplines_of(class: Class) -> Vec<IconLabel> {
    Discipline::all()
        .iter()
        .filter(|d| d.class() == class)
        .map(|d| IconLabel {
            name: d.name().to_string(),
            icon: d.icon_name().to_string(),
        })
        .collect()
}

fn iso_local(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .filter(|_| ms > 0)
        .map(|t| t.naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default()
}

/// Timed runs the logs prove: character key → area id → count. Runs hidden
/// in History don't count.
fn logged_timers(
    index: &PullIndex,
    catalog: &AreaCatalog,
    meta: &LibraryMeta,
    log_keys: &HashMap<&str, String>,
) -> HashMap<String, BTreeMap<i64, u32>> {
    let filter = PullFilter {
        timed_only: true,
        ..Default::default()
    };
    let mut out: HashMap<String, BTreeMap<i64, u32>> = HashMap::new();
    for run in index.runs(catalog, &filter, meta) {
        // The index keys logs by history file name, runs carry the log's own
        if let Some(key) = log_keys.get(history_file_name(&run.filename).as_str()) {
            *out.entry(key.clone()).or_default().entry(run.area_id).or_default() += 1;
        }
    }
    out
}

/// Logged timers and the hand adjustment per operation. An adjustment that
/// cancels the logged ones stays listed, so the editor can show and undo it.
fn timer_counts(logged: Option<&BTreeMap<i64, u32>>, manual: &BTreeMap<i64, i32>) -> Vec<TimerCount> {
    let ids: BTreeSet<i64> = manual
        .keys()
        .chain(logged.into_iter().flat_map(|m| m.keys()))
        .copied()
        .collect();
    ids.into_iter()
        .map(|area_id| TimerCount {
            area_id,
            logged: logged.and_then(|m| m.get(&area_id)).copied().unwrap_or(0),
            manual: manual.get(&area_id).copied().unwrap_or(0),
        })
        .filter(|c| c.logged > 0 || c.manual != 0)
        .collect()
}

/// `last_events` maps history file name → last event time (local millis) from the
/// directory index, for logs the history has no pulls for.
pub fn roster(
    index: &PullIndex,
    store: &CharacterStore,
    catalog: &AreaCatalog,
    meta: &LibraryMeta,
    last_events: &std::collections::HashMap<String, i64>,
) -> CharacterRoster {
    let now_ms = now_utc_ms();
    let mut seen: HashMap<String, Seen> = HashMap::new();
    // History file name → the character key its log was credited to
    let mut log_keys: HashMap<&str, String> = HashMap::new();
    let mut unplaced = Vec::new();
    for log in index
        .logs()
        .filter(|l| !l.character.is_empty() && l.character != "Unknown")
    {
        if log.server.is_empty() {
            unplaced.push(log);
            continue;
        }
        let key = character_key(log.character, log.server);
        log_keys.insert(log.filename, key.clone());
        let s = seen.entry(key).or_insert_with(|| Seen {
            name: log.character.to_string(),
            server: log.server.to_string(),
            ..Default::default()
        });
        s.note(log.started_ms, last_events.get(log.filename).copied(), log.rows);
        s.rows.extend(log.rows);
    }
    // A log that never named its server joins the one character of that
    // name we know about; with several (or none) it stands alone
    for log in unplaced {
        let candidates: Vec<String> = seen
            .values()
            .map(|s| (&s.name, &s.server))
            .chain(store.characters.values().map(|r| (&r.name, &r.server)))
            .filter(|(n, _)| n.as_str() == log.character)
            .map(|(n, s)| character_key(n, s))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let key = match candidates.as_slice() {
            [one] => one.clone(),
            _ => character_key(log.character, ""),
        };
        let (name, server) = key.rsplit_once('@').unwrap_or((&key, ""));
        let (name, server) = (name.to_string(), server.to_string());
        log_keys.insert(log.filename, key.clone());
        let s = seen.entry(key).or_insert_with(|| Seen {
            name,
            server,
            ..Default::default()
        });
        s.note(log.started_ms, last_events.get(log.filename).copied(), log.rows);
        s.rows.extend(log.rows);
    }

    let logged = logged_timers(index, catalog, meta, &log_keys);
    let empty = CharacterRecord::default();
    let mut keys: Vec<String> = seen.keys().chain(store.characters.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    let rows: Vec<CharacterRow> = keys
        .into_iter()
        .map(|key| {
            let record = store.characters.get(&key);
            let s = seen.get(&key);
            let r = record.unwrap_or(&empty);
            let (name, server) = match (record, s) {
                (Some(r), _) => (r.name.clone(), r.server.clone()),
                (None, Some(s)) => (s.name.clone(), s.server.clone()),
                (None, None) => unreachable!("key came from one of the two maps"),
            };
            let pulls = s.map(|s| s.rows.as_slice()).unwrap_or(&[]);
            let classes_auto = r.classes.is_empty();
            let classes: Vec<Class> = if classes_auto {
                logged_classes(pulls)
            } else {
                r.classes.iter().filter_map(|c| Class::from_name(c)).collect()
            };
            let mut roles: Vec<Role> = classes.iter().flat_map(Class::roles).collect();
            roles.sort_by_key(|r| r.to_u8());
            roles.dedup();
            CharacterRow {
                // Combat styles cross factions, so only the user can say
                faction: r.faction.unwrap_or_default(),
                classes: classes
                    .iter()
                    .map(|c| IconLabel {
                        name: c.name().to_string(),
                        icon: c.icon_name().to_string(),
                    })
                    .collect(),
                classes_auto,
                disciplines: classes.iter().map(|c| disciplines_of(*c)).collect(),
                geared: r.geared.clone(),
                item_ratings: item_ratings(pulls),
                geared_roles: r
                    .geared
                    .iter()
                    .filter_map(|d| Discipline::from_name(d))
                    .filter(|d| classes.contains(&d.class()))
                    .map(|d| format!("{:?}", d.role()))
                    .collect(),
                roles: roles
                    .iter()
                    .map(|r| IconLabel {
                        name: format!("{r:?}"),
                        icon: r.icon_name().to_string(),
                    })
                    .collect(),
                crew_skills: r.crew_skills.clone(),
                guild: r.guild.clone(),
                note: r.note.clone(),
                last_seen: iso_local(s.map_or(0, |s| s.last_ms)),
                lockouts: lockouts(pulls, &r.manual_locks, catalog, store.reset_hour_utc, now_ms),
                timers: timer_counts(logged.get(&key), &r.timers),
                saved: record.is_some(),
                hidden: store.hidden.contains(&key),
                key,
                name,
                server,
            }
        })
        .collect();

    let mut servers: Vec<String> = rows
        .iter()
        .map(|r| r.server.clone())
        .filter(|s| !s.is_empty())
        .collect();
    servers.sort();
    servers.dedup();
    // Pull counts per (area, name); each area keeps its most-used name
    let mut names: HashMap<(i64, &str), usize> = HashMap::new();
    for r in index.logs().flat_map(|l| l.rows.iter()).filter(|r| r.is_operation) {
        *names.entry((r.area_id, r.operation.as_str())).or_default() += 1;
    }
    let mut best: HashMap<String, (&str, i64, usize)> = HashMap::new();
    for ((area_id, name), n) in names {
        let e = best.entry(operation_key(area_id, name)).or_insert((name, area_id, 0));
        if n > e.2 {
            *e = (name, area_id, n);
        }
    }
    let mut operations: Vec<OperationRef> = best
        .into_values()
        .map(|(name, area_id, _)| OperationRef {
            name: name.to_string(),
            area_id,
            timer_title: None,
            tiers: catalog
                .area(area_id)
                .map(|a| {
                    a.tiers()
                        .into_iter()
                        .map(|t| TierBosses {
                            // Config keys are lowercase; rows and lockouts use the capitalized word
                            tier: capitalize(t),
                            bosses: a
                                .bosses_at(t, 8)
                                .chain(a.bosses_at(t, 16))
                                .map(|b| b.name.clone())
                                .fold(Vec::new(), |mut v, n| {
                                    if !v.contains(&n) {
                                        v.push(n);
                                    }
                                    v
                                }),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    operations.sort_by(|a, b| a.name.cmp(&b.name));
    let mut timer_operations: Vec<OperationRef> = catalog
        .timed_areas()
        .map(|(area_id, a)| OperationRef {
            name: a.name.clone(),
            area_id,
            timer_title: a.timer.as_ref().and_then(|t| t.title.clone()),
            tiers: Vec::new(),
        })
        .collect();
    // Release order; unknown areas last
    timer_operations.sort_by_key(|o| release_rank(o.area_id).unwrap_or(usize::MAX));
    CharacterRoster {
        rows,
        class_disciplines: CLASSES
            .iter()
            .filter_map(|n| Class::from_name(n))
            .map(|c| (c.name().to_string(), disciplines_of(c)))
            .collect(),
        servers,
        operations,
        timer_operations,
        reset_hour_utc: store.reset_hour_utc,
        next_weekly_reset_ms: next_reset(now_ms, true, store.reset_hour_utc),
        next_daily_reset_ms: next_reset(now_ms, false, store.reset_hour_utc),
    }
}

/// First letter uppercased; char-safe for empty or non-ASCII config keys
fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_counts_add_logged_and_manual() {
        let logged = BTreeMap::from([(1, 2), (2, 1), (5, 1)]);
        let manual = BTreeMap::from([(2, 3), (3, 1), (4, 0), (5, -1)]);
        let counts = timer_counts(Some(&logged), &manual);
        let got: Vec<(i64, u32, i32, u32)> = counts
            .iter()
            .map(|c| (c.area_id, c.logged, c.manual, c.total()))
            .collect();
        assert_eq!(got, vec![(1, 2, 0, 2), (2, 1, 3, 4), (3, 0, 1, 1), (5, 1, -1, 0)]);
        assert!(timer_counts(None, &BTreeMap::new()).is_empty());
    }
}
