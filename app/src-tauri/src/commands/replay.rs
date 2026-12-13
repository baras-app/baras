//! Replay tab: the maps of the boss or PvP zone an encounter was fought on, and their images.

use base64::Engine;
use tauri::{AppHandle, State};

use baras_core::boss::{AreaIndex, AreaIndexEntry, build_area_index, load_area_config, load_bosses_with_custom};
use baras_core::game_data::is_pvp_area;
use baras_core::timers::{ReplayLines, replay_timers};
use baras_types::{BossMapPages, MapDefinition, MapPage, ReplayMapStatus, ReplayMaps, ReplayTimers};

use super::encounters::{get_bundled_encounters_dir, get_user_encounters_dir};
use crate::service::{ServiceHandle, map_store};

/// Timers and alerts of a boss fight, replayed from its log lines with the
/// definitions and timer preferences in use now. Empty for anything else.
#[tauri::command]
pub async fn query_replay_timers(handle: State<'_, ServiceHandle>, encounter_idx: u32) -> Result<ReplayTimers, String> {
    let (path, session_date, lines, bosses, (preferences, display), local_player_id) = {
        let session_guard = handle.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let summary = session
            .session_cache
            .as_ref()
            .and_then(|cache| {
                cache
                    .encounter_history
                    .summaries()
                    .iter()
                    .find(|s| s.encounter_id == encounter_idx as u64)
            })
            .ok_or("Encounter not found")?;
        let (Some(_), Some(start), Some(end)) = (&summary.boss_name, summary.event_start_line, summary.event_end_line)
        else {
            return Ok(ReplayTimers::default());
        };
        let Some(bosses) = session.load_area_definitions(summary.area_id) else {
            return Ok(ReplayTimers::default());
        };
        let fight_start = summary.start_time.as_deref().and_then(|t| t.parse().ok());
        let local_player_id = session
            .session_cache
            .as_ref()
            .filter(|cache| cache.player_initialized)
            .map(|cache| cache.player.id);
        // the user's timer preferences and display settings
        let settings = session
            .timer_manager()
            .map(|mgr| {
                let mgr = mgr.lock().unwrap_or_else(|p| p.into_inner());
                (mgr.preferences().clone(), mgr.display().clone())
            })
            .unwrap_or_default();
        (
            session.active_file.clone().ok_or("No active log file")?,
            session.game_session_date.ok_or("Log has no date")?,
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
        };
        // the Replay tab always shows smoothed bars; the rest is the user's setting
        let display = baras_types::TimerDisplay {
            smooth_model_bars: true,
            ..display
        };
        replay_timers(lines, bosses, preferences, display, local_player_id)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Maps of the boss or PvP zone of an encounter of the open log, or of `boss`
/// in `area_id` (a pull from History), downloading the images that are not on
/// disk yet. `allow` records the user's agreement to those downloads.
#[tauri::command]
pub async fn get_replay_maps(
    app_handle: AppHandle,
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    area_id: Option<i64>,
    boss: Option<String>,
    area_name: Option<String>,
    allow: bool,
) -> Result<ReplayMaps, String> {
    let (area_id, boss_name) = if let Some(area_id) = area_id {
        (area_id, boss)
    } else {
        let encounter_idx = encounter_idx.ok_or("No encounter given")?;
        let session_guard = handle.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let summary = session
            .session_cache
            .as_ref()
            .and_then(|cache| {
                cache
                    .encounter_history
                    .summaries()
                    .iter()
                    .find(|s| s.encounter_id == encounter_idx as u64)
            })
            .ok_or("Encounter not found")?;
        // A PvP match has no boss: it is replayed on the pages of its zone
        if summary.boss_name.is_none() && !is_pvp_area(summary.area_id) {
            return Ok(ready(Vec::new()));
        }
        (summary.area_id, summary.boss_name.clone())
    };

    let user_dir = get_user_encounters_dir();
    let entry = [get_bundled_encounters_dir(&app_handle), user_dir.clone()]
        .into_iter()
        .flatten()
        .find_map(|dir| area_entry(build_area_index(&dir).ok()?, area_id, area_name.as_deref()));
    let area_id = entry.as_ref().map_or(area_id, |e| e.area_id);
    let file = entry.map(|e| e.file_path);
    let mut config = handle.config().await;
    if allow && !config.replay_map_downloads {
        config.replay_map_downloads = true;
        handle.update_config(config.clone()).await?;
    }
    let may_download = config.replay_map_downloads;
    let index_error = match may_download {
        true => map_store::refresh_index().await.err(),
        false => None,
    };

    // The boss's own maps win; otherwise the area's pages it is fought on
    let boss = match file {
        Some(file) => load_bosses_with_custom(&file, user_dir.as_deref())?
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

/// The area of `area_id`, else of `name`: History rows written before area
/// ids were recorded carry 0
fn area_entry(mut index: AreaIndex, area_id: i64, name: Option<&str>) -> Option<AreaIndexEntry> {
    index.remove(&area_id).or_else(|| {
        let name = name?;
        index.into_values().find(|e| e.name == name)
    })
}

/// An area's pages narrowed to the ones a boss is fought on (`map_pages`).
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

/// What the replay draws a boss on, for the editor's Maps tab: `maps` (the boss's
/// own entries), else the pages the repository has for the area of `file_path`,
/// narrowed to the boss's `pages`. Nothing is downloaded here.
#[tauri::command]
pub async fn get_boss_map_pages(
    file_path: String,
    maps: Vec<MapDefinition>,
    pages: Vec<String>,
) -> Result<BossMapPages, String> {
    let from_area = maps.is_empty();
    let maps = match from_area {
        true => load_area_config(std::path::Path::new(&file_path))?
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

/// A map image as a data URL
#[tauri::command]
pub async fn get_replay_map_image(image: String) -> Result<String, String> {
    let mime = map_store::image_mime(&image)?;
    let path = map_store::find_image(&image).ok_or_else(|| format!("Map image not found: {image}"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Bytes of downloaded maps on disk
#[tauri::command]
pub async fn get_replay_map_storage() -> u64 {
    map_store::stored_bytes()
}

/// Delete the downloaded maps; they are fetched again when next needed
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
            file_path: "dp.toml".into(),
        };
        let index = AreaIndex::from_iter([(5, entry)]);
        assert_eq!(
            area_entry(index.clone(), 0, Some("Dread Palace")).map(|e| e.area_id),
            Some(5)
        );
        assert_eq!(area_entry(index, 5, None).map(|e| e.area_id), Some(5));
    }
}
