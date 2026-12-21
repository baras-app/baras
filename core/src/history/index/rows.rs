//! A stored pull as a boss-view row.

use baras_types::history::PullRow;

use crate::encounter::PhaseType;
use crate::game_data::{game_version_at, server_name};
use crate::history::DUMMY_GROUP;
use crate::history::store::{LogHistory, PullRecord, RosterLine};
use crate::history::time::iso_of_naive;

pub(super) fn row_from(log: &LogHistory, p: &PullRecord) -> PullRow {
    let character = log.character();
    let me = p.roster.iter().find(|m| m.name == character);
    let spec = me.map(RosterLine::spec_labels).unwrap_or_default();
    let (operation, boss) = if p.kind == PhaseType::DummyParse {
        (DUMMY_GROUP.to_string(), DUMMY_GROUP.to_string())
    } else {
        (
            p.area_name.clone(),
            p.boss_name.clone().unwrap_or_else(|| p.display_name.clone()),
        )
    };
    let progress = p.progress.as_ref();
    PullRow {
        filename: log.filename.clone(),
        path: None,
        archived: false,
        encounter_id: p.encounter_id,
        start_ms: p.start_ms,
        timestamp: if p.start_time.is_empty() {
            log.started_at.map(iso_of_naive).unwrap_or_default()
        } else {
            p.start_time.clone()
        },
        operation,
        area_id: p.area_id,
        server: server_name(&p.server).to_string(),
        game_version: game_version_at(&p.start_time).to_string(),
        tags: Vec::new(),
        hidden: false,
        boss,
        difficulty: p.difficulty.clone().unwrap_or_else(|| "-".into()),
        success: p.success,
        duration_seconds: p.duration_secs,
        is_operation: p.kind == PhaseType::Raid,
        is_flashpoint: p.kind == PhaseType::Flashpoint,
        discipline: spec.discipline,
        item_rating: me.and_then(|m| m.item_rating),
        role: spec.role,
        role_icon: spec.role_icon,
        discipline_icon: spec.discipline_icon,
        dps: me.map(|m| m.dps),
        hps: me.map(|m| m.hps),
        ehps: me.map(|m| m.ehps),
        parsely: None,
        end_reason: p.end_reason,
        boss_hp_pct: progress
            .filter(|pr| pr.bosses.len() == 1)
            .map(|pr| pr.bosses[0].lowest_pct),
        phase: progress.and_then(|pr| pr.phase_reached.as_ref().map(|ph| ph.name.clone())),
        deaths: p.deaths.len() as u16,
        my_deaths: p.deaths.iter().filter(|d| d.name == character).count() as u16,
        raid_size: p.raid_size,
        partial: p.partial,
        // Challenge values only count on kills, whatever the page's filter
        challenges: me
            .filter(|_| p.success)
            .map(|m| p.challenges.iter().filter_map(|c| c.for_owner(m.entity_id)).collect())
            .unwrap_or_default(),
        character,
    }
}
