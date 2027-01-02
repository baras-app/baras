use baras_core::paths::talent_picks_file;
use baras_engine::talents::{TalentPicks, picked_talents};
use baras_types::{BuildPicks, ContentBuilds, Discipline, InstanceKind, TalentTree};
use tauri::{AppHandle, State};

use crate::service::{ServiceHandle, talent_trees};
use crate::state::MutexExt;

#[tauri::command]
pub async fn get_talent_tree(app_handle: AppHandle, discipline: Discipline) -> Option<TalentTree> {
    (talent_trees(&app_handle).iter())
        .find(|tree| tree.discipline == discipline.imperial())
        .cloned()
}

#[tauri::command]
pub async fn get_talent_picks(discipline: Discipline) -> Result<ContentBuilds, String> {
    let path = talent_picks_file().ok_or("Cannot determine the talents path")?;
    let picks = TalentPicks::load(&path).map_err(|e| e.to_string())?;
    Ok(ContentBuilds {
        default: picks.get(discipline, None).unwrap_or_default(),
        own: (InstanceKind::ALL.into_iter())
            .filter_map(|content| Some((content, picks.get(discipline, Some(content))?)))
            .collect(),
    })
}

#[tauri::command]
pub async fn set_talent_picks(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    discipline: Discipline,
    content: Option<InstanceKind>,
    picks: Option<BuildPicks>,
) -> Result<(), String> {
    let path = talent_picks_file().ok_or("Cannot determine the talents path")?;
    {
        let mut talents = service.shared.talents.locked();
        let mut saved = TalentPicks::load(&path).map_err(|e| e.to_string())?;
        saved.set(discipline, content, picks);
        saved.save(&path).map_err(|e| e.to_string())?;
        *talents = picked_talents(talent_trees(&app_handle), &saved);
    }
    service.shared.apply_engine_settings(None).await;
    Ok(())
}
