use baras_engine::shown;
use base64::Engine;
use tauri::{AppHandle, State};

use baras_engine::dsl::{AreaIndex, AreaIndexEntry, Layers, build_area_index, load_area_config};
use baras_engine::game_data::is_pvp_area;
use baras_engine::timer_replay::{ReplayLines, replay_timers};
use baras_types::{BossMapPages, MapDefinition, MapPage, ReplayMapStatus, ReplayMaps, ReplayTimers};

use crate::paths::bundled_encounters_dir;
use crate::service::{ServiceHandle, map_store};
use baras_core::paths::user_encounters_dir;

/// Replayed with the definitions and timer preferences in use now. Empty for non-boss fights.
#[tauri::command]
pub async fn query_replay_timers(handle: State<'_, ServiceHandle>, fight_id: u32) -> Result<ReplayTimers, String> {
    let (path, session_date, lines, bosses, (preferences, display), local_player_id) = {
        let session_guard = handle.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let summary = session.finished_fight(fight_id.into()).ok_or("Encounter not found")?;
        let (Some(_), Some(start), Some(end)) = (&summary.boss_name, summary.event_start_line, summary.event_end_line)
        else {
            return Ok(ReplayTimers::default());
        };
        let Some(bosses) = session.load_area_definitions(summary.area_id).map(|d| d.bosses) else {
            return Ok(ReplayTimers::default());
        };
        let fight_start = Some(summary.started_at.whole_second());
        let player = session.player().filter(|_| session.player_confirmed());
        let local_player_id = player.map(|player| player.id);
        let settings = session.settings();
        let settings = (settings.timers.clone(), settings.timer_display.clone());
        (
            session.path().to_path_buf(),
            session.started().ok_or("Log has no date")?,
            (summary.area_entered_line, start, end, fight_start),
            bosses,
            settings,
            local_player_id,
        )
    };
    tokio::task::spawn_blocking(move || {
        let (area_entered, start, end, fight_start) = lines;
        let lines = ReplayLines {
            path: &path,
            session_date,
            area_entered,
            start,
            end,
            fight_start,
            warm_from: None,
            hide_names: None,
        };
        // the Replay tab always shows smoothed bars; the rest is the user's setting
        let display = baras_types::TimerDisplay {
            smooth_model_bars: true,
            ..display
        };
        replay_timers(lines, bosses, preferences, display, local_player_id)
            .map(Option::unwrap_or_default)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `boss` + `area_id` come from a History pull. `allow` records the user's agreement to downloads.
#[tauri::command]
pub async fn get_replay_maps(
    app_handle: AppHandle,
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    area_id: Option<i64>,
    boss: Option<String>,
    area_name: Option<String>,
    allow: bool,
) -> Result<ReplayMaps, String> {
    let (area_id, boss_name) = if let Some(area_id) = area_id {
        (area_id, boss)
    } else {
        let fight_id = fight_id.ok_or("No encounter given")?;
        let session_guard = handle.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let summary = session.finished_fight(fight_id.into()).ok_or("Encounter not found")?;
        // A PvP match has no boss: it is replayed on the pages of its zone
        if summary.boss_name.is_none() && !is_pvp_area(summary.area_id) {
            return Ok(ready(Vec::new()));
        }
        (summary.area_id, summary.boss_name.clone())
    };

    let user_dir = user_encounters_dir();
    let bundled_dir = bundled_encounters_dir(&app_handle).unwrap_or_default();
    let index = build_area_index(&bundled_dir, user_dir.as_deref()).map_err(|e| e.to_string())?;
    let entry = area_entry(index, area_id, area_name.as_deref());
    let area_id = entry.as_ref().map_or(area_id, |e| e.area_id);
    if allow {
        handle.set_config(|config| config.replay_map_downloads = true).await?;
    }
    let may_download = handle.config().await.replay_map_downloads;
    let index_error = match may_download {
        true => map_store::refresh_index().await.err(),
        false => None,
    };

    // The boss's own maps win; otherwise the area's pages it is fought on
    let boss = match entry {
        Some(area) => Layers::read(area.all_files())
            .bosses
            .into_iter()
            .find(|b| Some(&b.name) == boss_name.as_ref()),
        None => None,
    };
    let (own, pages) = boss.map(|b| (b.maps, b.map_pages)).unwrap_or_default();
    let has_own = !own.is_empty();
    let maps = match has_own {
        true => own,
        false => boss_pages(map_store::area_pages(area_id), &pages),
    };
    let missing = map_store::missing_images(&maps);
    let status = if !has_own && !map_store::has_index() {
        // Without the index there is no telling whether the area has maps
        match may_download {
            true => unavailable(index_error.unwrap_or_default()),
            false => ReplayMapStatus::NeedsConsent,
        }
    } else if missing.is_empty() {
        ReplayMapStatus::Ready
    } else if !may_download {
        ReplayMapStatus::NeedsConsent
    } else {
        match map_store::download_images(missing).await {
            Ok(()) => ReplayMapStatus::Ready,
            Err(e) => unavailable(e),
        }
    };
    Ok(ReplayMaps { maps, status })
}

/// History rows written before area ids were recorded carry 0
fn area_entry(mut index: AreaIndex, area_id: i64, name: Option<&str>) -> Option<AreaIndexEntry> {
    index.remove(&area_id).or_else(|| {
        let name = name?;
        index.into_values().find(|e| e.name == name)
    })
}

/// All of them when the boss lists none, or none it lists is in the index.
fn boss_pages(area: Vec<MapDefinition>, pages: &[String]) -> Vec<MapDefinition> {
    match area.iter().any(|m| pages.contains(&m.image)) {
        true => area.into_iter().filter(|m| pages.contains(&m.image)).collect(),
        false => area,
    }
}

fn ready(maps: Vec<MapDefinition>) -> ReplayMaps {
    ReplayMaps {
        maps,
        status: ReplayMapStatus::Ready,
    }
}

fn unavailable(error: String) -> ReplayMapStatus {
    tracing::warn!(error = %error, "Replay maps unavailable");
    ReplayMapStatus::Unavailable
}

/// `maps` (the boss's own entries), else the area's repository pages narrowed to its `pages`.
/// Nothing is downloaded here.
#[tauri::command]
pub async fn get_boss_map_pages(
    file_path: String,
    maps: Vec<MapDefinition>,
    pages: Vec<String>,
) -> Result<BossMapPages, String> {
    let from_area = maps.is_empty();
    let maps = match from_area {
        true => load_area_config(std::path::Path::new(&file_path))
            .map_err(|e| e.to_string())?
            .map(|area| boss_pages(map_store::area_pages(area.area_id), &pages))
            .unwrap_or_default(),
        false => maps,
    };
    let pages = maps
        .into_iter()
        .map(|map| MapPage {
            on_disk: map_store::find_image(&map.image).is_some(),
            map,
        })
        .collect();
    Ok(BossMapPages {
        pages,
        from_area,
        has_index: map_store::has_index(),
    })
}

#[tauri::command]
pub async fn get_replay_map_image(image: String) -> Result<String, String> {
    let mime = map_store::image_mime(&image)?;
    let path = map_store::find_image(&image).ok_or_else(|| format!("Map image not found: {image}"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read {}: {e}", shown(&path)))?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[tauri::command]
pub async fn get_replay_map_storage() -> u64 {
    map_store::stored_bytes()
}

#[tauri::command]
pub async fn clear_replay_maps() -> Result<(), String> {
    map_store::clear()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_recorded_without_its_id_is_found_by_name() {
        let entry = AreaIndexEntry {
            name: "Dread Palace".into(),
            area_id: 5,
            files: vec!["dp.toml".into()],
            edits: Vec::new(),
        };
        let index = AreaIndex::from_iter([(5, entry)]);
        assert_eq!(
            area_entry(index.clone(), 0, Some("Dread Palace")).map(|e| e.area_id),
            Some(5)
        );
        assert_eq!(area_entry(index, 5, None).map(|e| e.area_id), Some(5));
    }
}
