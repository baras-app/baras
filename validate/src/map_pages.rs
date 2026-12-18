//! Map pages per boss (`--map-pages`).
//!
//! Replays a whole log and, for each boss fight in it, tallies which pages of
//! the map index (`pages.v2.toml` of the maps repository) the players stood on.
//! Prints one `boss id<TAB>image` line per page a fight really used, by the
//! rule the Replay tab narrows an area's pages with: a position counts for the
//! first (smallest) page containing it, and a page needs 1/20 of a fight's
//! positions, except the one the players pulled on (each player's first position).
//! Unlike the Replay tab, a page contains a position only where its image draws
//! something (or no page draws it): rectangles overlap into blank corners.
//! `just bake-boss-maps` unions these over many logs into the `map_pages` of
//! the bundled boss definitions.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use encoding_rs::WINDOWS_1252;
use serde::Deserialize;

use baras_core::boss::{LoadedBoss, build_area_index, load_bosses_from_file};
use baras_core::combat_log::{EntityType, LogParser};
use baras_core::context::{DefinitionLoader, ParsingSession, parse_log_filename};
use baras_core::effects::DefinitionSet;
use baras_core::encounter::EncounterState;
use baras_types::{MapDefinition, is_floor_known};

use crate::page_alpha::PageImages;

/// Same share as the Replay tab's `MAP_SHARE_DIVISOR`
const SHARE_DIVISOR: u32 = 20;

#[derive(Deserialize)]
struct Index {
    #[serde(default)]
    area: Vec<Area>,
}

#[derive(Deserialize)]
struct Area {
    id: i64,
    #[serde(default)]
    maps: Vec<MapDefinition>,
}

#[derive(Default)]
struct Fight<'a> {
    total: u32,
    pages: BTreeMap<&'a str, u32>,
    /// Players already seen, and the page each was first seen on
    seen: HashSet<i64>,
    pulled: BTreeMap<&'a str, u32>,
}

pub fn run(log: &Path, definitions_root: Option<&Path>, index: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let root = definitions_root.map(Path::to_path_buf).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("core/definitions")
    });
    let mut images = PageImages::new(index.parent().unwrap_or(Path::new(".")).join("maps"));
    let index: Index = toml::from_str(&std::fs::read_to_string(index)?)?;

    let mut bytes = Vec::new();
    File::open(log)?.read_to_end(&mut bytes)?;
    let (content, _, _) = WINDOWS_1252.decode(&bytes);
    let session_date = log
        .file_name()
        .and_then(|f| f.to_str())
        .and_then(parse_log_filename)
        .map(|(_, dt)| dt)
        .unwrap_or_else(|| chrono::Local::now().naive_local());
    let parser = LogParser::new(session_date);

    let mut session = ParsingSession::new(log.to_path_buf(), DefinitionSet::new());
    let area_index = build_area_index(&root.join("encounters"))?;
    let loader: DefinitionLoader = Box::new(move |area_id| {
        area_index.get(&area_id).and_then(|entry| {
            load_bosses_from_file(&entry.file_path)
                .ok()
                .map(|b| LoadedBoss::for_file(b, &entry.file_path))
        })
    });
    session.set_definition_loader(Arc::new(loader));

    // (encounter, boss id) → positions in the fight, per page image, and players' first positions per page
    let mut fights: BTreeMap<(u64, String), Fight> = BTreeMap::new();
    for event in content
        .lines()
        .enumerate()
        .filter_map(|(line_num, line)| parser.parse_line(line_num as u64, line))
    {
        let positions = [&event.source_entity, &event.target_entity].map(|e| {
            e.position
                .filter(|_| e.entity_type == EntityType::Player)
                .map(|at| (e.log_id, at))
        });
        session.process_event(event);
        let Some(enc) = session.session_cache.as_ref().and_then(|c| c.current_encounter()) else {
            continue;
        };
        if enc.lifecycle.state != EncounterState::InCombat {
            continue;
        }
        let (Some(boss), Some(area)) = (
            enc.active_boss_definition(),
            enc.ident.area_id.and_then(|id| index.area.iter().find(|a| a.id == id)),
        ) else {
            continue;
        };
        let fight = fights.entry((enc.id, boss.id.clone())).or_default();
        for (player, at) in positions.into_iter().flatten() {
            fight.total += 1;
            let at = (at.x, at.y, at.z);
            let known = is_floor_known(&area.maps, at);
            let mut covering = area.maps.iter().filter(|p| p.covers(at, known));
            let first = covering.clone().next();
            if let Some(page) = covering.find(|p| images.draws(p, (at.0, at.1))).or(first) {
                *fight.pages.entry(page.image.as_str()).or_default() += 1;
                if fight.seen.insert(player) {
                    *fight.pulled.entry(page.image.as_str()).or_default() += 1;
                }
            }
        }
    }

    for ((_, boss), fight) in &fights {
        let pull = fight.pulled.iter().max_by_key(|(_, n)| **n).map(|(image, _)| *image);
        for (image, n) in &fight.pages {
            if Some(*image) == pull || n * SHARE_DIVISOR >= fight.total.max(1) {
                println!("{boss}\t{image}");
            }
        }
    }
    Ok(())
}
