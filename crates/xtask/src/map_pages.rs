//! Same rule the Replay tab narrows pages with: a position counts for the first (smallest) page
//! containing it, and a page needs 1/20 of a fight's positions, except the pull page (each player's
//! first position). Unlike the Replay tab, a page only contains positions where its image draws
//! something: rectangles overlap into blank corners. `just bake-boss-maps` unions these over many logs.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Args;
use encoding_rs::WINDOWS_1252;
use serde::Deserialize;

use baras_core::log_folder::parse_log_filename;
use baras_engine::log::{EntityType, LogParser};
use baras_engine::{Encounters, Engine, TimerScope};
use baras_types::{MapDefinition, is_floor_known};

use crate::isolated::{Error, definitions_root};
use crate::page_alpha::PageImages;

/// Same share as the Replay tab's `MAP_SHARE_DIVISOR`
const SHARE_DIVISOR: u32 = 20;

#[derive(Args)]
pub struct MapPagesArgs {
    /// Path to combat log file
    log: PathBuf,

    /// The maps repository's `pages.v2.toml`
    #[arg(long)]
    index: PathBuf,

    /// Folder holding `encounters/` (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,
}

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
    seen: HashSet<i64>,
    pulled: BTreeMap<&'a str, u32>,
}

pub fn run(args: MapPagesArgs) -> Result<(), Error> {
    let (log, index) = (&args.log, &args.index);
    let root = definitions_root(args.definitions.as_deref());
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

    let encounters = Encounters::folder(root.join("encounters"))?.scope(TimerScope::ForPhases);
    let mut engine = Engine::new().with_encounters(encounters);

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
        engine.push(event);
        let Some(going_on) = engine.fight().filter(|fight| fight.is_in_combat()) else {
            continue;
        };
        let area_id = going_on.area().id;
        let area = index.area.iter().find(|a| a.id == area_id);
        let (Some(boss), Some(area)) = (going_on.boss(), area) else {
            continue;
        };
        let fight = fights.entry((going_on.encounter_id(), boss.id.clone())).or_default();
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
