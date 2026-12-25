//! Talent evidence from combat logs: what the local player cast and applied, per discipline.
//! Runs on demand over log files, never in the live signal path. The newest sighting of a row
//! wins, so the last log and its last fight decide.

use std::collections::HashMap;
use std::path::PathBuf;

use baras_types::catalogue::{RowEvidence, TalentKind};
use encoding_rs::WINDOWS_1252;
use memchr::{memchr, memmem, memrchr};

use super::{Evidence, TalentTree, disc_key};
use crate::GameTime;
use crate::game_data::{Discipline, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityKind, LogDate, LogParser};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Ability(i64),
    Effect(i64),
}

struct Hit<'a> {
    level: u8,
    talent: &'a str,
    charges_at_least: Option<i32>,
}

/// Newest sighting of a row in this scan
struct Sighting<'a> {
    talent: &'a str,
    at: GameTime,
    count: u32,
    /// Index into the (character, file) list
    origin: usize,
}

// The event ids worth parsing share this prefix (so do damage and healing, hence the suffixes):
// AbilityActivate, ApplyEffect, ModifyCharges, AreaEntered, DisciplineChanged
const PREFIX: &[u8] = b"{8360454489";
const WANTED: [&[u8]; 5] = [b"45479}", b"45477}", b"53666}", b"53664}", b"53665}"];

/// Lines holding one of the wanted event ids, in one pass over the file
fn wanted_lines<'b>(bytes: &'b [u8], finder: &memmem::Finder<'_>) -> impl Iterator<Item = &'b [u8]> {
    let mut pos = 0;
    std::iter::from_fn(move || {
        while let Some(off) = finder.find(&bytes[pos..]) {
            let at = pos + off;
            let tail = &bytes[at + PREFIX.len()..];
            if !WANTED.iter().any(|w| tail.starts_with(w)) {
                pos = at + PREFIX.len();
                continue;
            }
            let start = memrchr(b'\n', &bytes[..at]).map_or(0, |i| i + 1);
            let end = memchr(b'\n', &bytes[at..]).map_or(bytes.len(), |i| at + i);
            pos = (end + 1).min(bytes.len());
            return Some(&bytes[start..end]);
        }
        None
    })
}

/// How many of `files` (oldest first) could be read, and the newest sighting per row in them
pub fn scan_logs(files: &[PathBuf], trees: &[TalentTree]) -> (u32, Evidence) {
    let mut index: HashMap<(Discipline, Key), Vec<Hit>> = HashMap::new();
    for tree in trees {
        for t in tree.talents.iter().filter(|t| t.kind == TalentKind::Choice) {
            for rule in &t.detect {
                let keys = rule
                    .ability
                    .map(Key::Ability)
                    .into_iter()
                    .chain(rule.effect.map(Key::Effect));
                for key in keys {
                    index.entry((tree.discipline, key)).or_default().push(Hit {
                        level: t.level,
                        talent: &t.id,
                        charges_at_least: rule.charges_at_least,
                    });
                }
            }
        }
    }

    let finder = memmem::Finder::new(PREFIX);
    let mut read = 0;
    let mut best: HashMap<(Discipline, u8), Sighting> = HashMap::new();
    let mut origins: Vec<(String, String)> = Vec::new();
    for path in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let Some(session_date) = LogDate::from_name(&name) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        read += 1;
        let parser = LogParser::for_file(path, session_date);
        // Local player's log id and its index in `origins`
        let mut local: Option<(i64, usize)> = None;
        let mut discipline: Option<Discipline> = None;
        for raw in wanted_lines(&bytes, &finder) {
            let (line, _, _) = WINDOWS_1252.decode(raw);
            let Some(ev) = parser.parse_line(0, line.trim_end()) else {
                continue;
            };
            match ev.effect.type_id {
                effect_type_id::AREAENTERED if ev.source.kind == EntityKind::Player => {
                    if !is_local(&ev, local) {
                        local = Some((ev.source.id, origins.len()));
                        origins.push((ev.source.name.to_string(), name.clone()));
                        // Another character: its discipline is not known yet
                        discipline = None;
                    }
                }
                effect_type_id::DISCIPLINECHANGED if is_local(&ev, local) => {
                    discipline = Discipline::from_guid(ev.effect.discipline_id);
                }
                _ => {}
            }
            let (Some(d), Some((_, origin))) = (discipline, local.filter(|_| is_local(&ev, local))) else {
                continue;
            };
            let key = match ev.effect.type_id {
                effect_type_id::EVENT if ev.effect.id == effect_id::ABILITYACTIVATE => Key::Ability(ev.ability.id),
                effect_type_id::APPLYEFFECT | effect_type_id::MODIFYCHARGES => Key::Effect(ev.effect.id),
                _ => continue,
            };
            let Some(hits) = index.get(&(d, key)) else { continue };
            for hit in hits {
                if hit.charges_at_least.is_some_and(|n| ev.details.charges < n) {
                    continue;
                }
                let row = best.entry((d, hit.level)).or_insert(Sighting {
                    talent: hit.talent,
                    at: ev.timestamp,
                    count: 0,
                    origin,
                });
                if ev.timestamp < row.at {
                    continue;
                }
                if row.talent != hit.talent {
                    row.talent = hit.talent;
                    row.count = 0;
                }
                row.count += 1;
                row.at = ev.timestamp;
                row.origin = origin;
            }
        }
    }

    let mut found = Evidence::new();
    for ((d, level), s) in best {
        let (character, file) = origins[s.origin].clone();
        let sighting = RowEvidence {
            talent: s.talent.to_string(),
            seen: s.at.naive().format("%Y-%m-%d %H:%M:%S").to_string(),
            character,
            file,
            count: s.count,
        };
        found
            .entry(disc_key(d))
            .or_default()
            .insert(level.to_string(), sighting);
    }
    (read, found)
}

fn is_local(ev: &CombatEvent, local: Option<(i64, usize)>) -> bool {
    local.is_some_and(|(id, _)| ev.source.id == id)
}
