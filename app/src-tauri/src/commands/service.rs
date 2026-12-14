//! Service Tauri commands
//!
//! Commands for log files, tailing, configuration, session info, and profiles.

use std::path::PathBuf;
use tauri::{AppHandle, State};

use baras_core::EncounterSummary;
use baras_core::context::{AppConfig, AppConfigExt, OverlayAppearanceConfig};
use baras_types::SoundCategory;

use crate::audio::{AudioEvent, AudioSender, resolve_bundled_definitions_dir, resolve_sound_path};
use crate::overlay::{MetricType, OverlayManager, OverlayType, SharedOverlayState};
use crate::service::{LogFileInfo, ServiceHandle, SessionInfo};
use crate::state::MutexExt;

// ─────────────────────────────────────────────────────────────────────────────
// Log File Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_log_files(handle: State<'_, ServiceHandle>) -> Result<Vec<LogFileInfo>, String> {
    Ok(handle.log_files().await)
}

#[tauri::command]
pub async fn refresh_log_index(handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.refresh_index().await
}

#[tauri::command]
pub async fn restart_watcher(handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.restart_watcher().await
}

#[tauri::command]
pub async fn get_log_directory_size(handle: State<'_, ServiceHandle>) -> Result<u64, String> {
    Ok(handle.log_directory_size().await)
}

#[tauri::command]
pub async fn get_log_file_count(handle: State<'_, ServiceHandle>) -> Result<usize, String> {
    Ok(handle.log_file_count().await)
}

#[tauri::command]
pub async fn refresh_file_sizes(handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.refresh_file_sizes().await;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Tailing Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_watching_status(handle: State<'_, ServiceHandle>) -> Result<bool, String> {
    Ok(handle.is_watching())
}

#[tauri::command]
pub async fn get_active_file(handle: State<'_, ServiceHandle>) -> Result<Option<String>, String> {
    Ok(handle.active_file().await)
}

// ─────────────────────────────────────────────────────────────────────────────
// File Browser Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn open_historical_file(
    path: PathBuf,
    select_encounter: Option<u64>,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::OpenOutcome, String> {
    handle.open_historical_file(path, select_encounter).await
}

#[tauri::command]
pub async fn resume_live_tailing(handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.resume_live_tailing().await
}

#[tauri::command]
pub fn is_live_tailing(handle: State<'_, ServiceHandle>) -> Result<bool, String> {
    Ok(handle.is_live_tailing())
}
/// Preview (play) a sound file so the user can hear it in the editor.
///
/// `filename` may be a folder-relative reference like `"mechanic-sounds/Acid Deluge.mp3"`,
/// a legacy bare filename (resolved against the General sounds folder), or an absolute path.
#[tauri::command]
pub async fn preview_sound(
    filename: String,
    app: tauri::AppHandle,
    handle: State<'_, ServiceHandle>,
) -> Result<(), String> {
    if filename.is_empty() {
        return Err("No sound file specified".into());
    }

    let volume = handle.config().await.audio.volume;

    let user_sounds_dir = baras_core::paths::config_dir()
        .map(|p| p.join("sounds"))
        .unwrap_or_else(|| PathBuf::from("."));
    let bundled_root = resolve_bundled_definitions_dir(&app);

    let path = resolve_sound_path(&filename, &user_sounds_dir, &bundled_root)
        .ok_or_else(|| format!("Sound file not found: {}", filename))?;

    crate::audio::play_file(path, volume);

    Ok(())
}

/// Speak a test phrase through the audio service so the user can hear TTS
/// at the configured volume. Respects the master and TTS toggles.
#[tauri::command]
pub async fn preview_tts(audio_tx: State<'_, AudioSender>) -> Result<(), String> {
    audio_tx
        .try_send(AudioEvent::Speak {
            text: "This is a test alert".to_string(),
        })
        .map_err(|e| format!("Failed to queue TTS preview: {}", e))
}

/// List available sound files grouped by category for the picker UI.
///
/// Returns:
/// - "General": bundled `sounds/` + user `~/.config/baras/sounds/`
/// - "Mechanic Names": bundled `mechanic-sounds/` (bundled-only, no user override)
#[tauri::command]
pub async fn list_sound_files(app: tauri::AppHandle) -> Result<Vec<SoundCategory>, String> {
    use std::collections::BTreeSet;

    fn collect_audio(dir: &std::path::Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !(ext.eq_ignore_ascii_case("mp3") || ext.eq_ignore_ascii_case("wav")) {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                out.insert(name.to_string());
            }
        }
    }

    let bundled_root = resolve_bundled_definitions_dir(&app);
    let user_sounds_dir = baras_core::paths::config_dir()
        .map(|p| p.join("sounds"))
        .unwrap_or_else(|| PathBuf::from("."));

    let mut general = BTreeSet::new();
    collect_audio(&bundled_root.join("sounds"), &mut general);
    collect_audio(&user_sounds_dir, &mut general);

    let mut mechanics = BTreeSet::new();
    collect_audio(&bundled_root.join("mechanic-sounds"), &mut mechanics);

    Ok(vec![
        SoundCategory {
            name: "General".to_string(),
            folder: "sounds".to_string(),
            files: general.into_iter().collect(),
        },
        SoundCategory {
            name: "Mechanic Names".to_string(),
            folder: "mechanic-sounds".to_string(),
            files: mechanics.into_iter().collect(),
        },
    ])
}

#[tauri::command]
pub async fn pick_audio_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let file = app
        .dialog()
        .file()
        .add_filter("Audio Files", &["mp3", "wav"])
        .blocking_pick_file();

    Ok(file.map(|f| f.to_string()))
}

#[tauri::command]
pub async fn pick_log_directory(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let folder = app
        .dialog()
        .file()
        .set_title("Select Combat Log Directory")
        .blocking_pick_folder();

    Ok(folder.map(|f| f.to_string()))
}

// ─────────────────────────────────────────────────────────────────────────────
// Config Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_config(handle: State<'_, ServiceHandle>) -> Result<AppConfig, String> {
    let mut config = handle.config().await;

    // Populate default appearances for each overlay type
    for metric_type in MetricType::all() {
        let key = metric_type.config_key();
        config
            .overlay_settings
            .default_appearances
            .insert(key.to_string(), OverlayAppearanceConfig::default_for_type(key));
    }

    Ok(config)
}

#[tauri::command]
pub async fn update_config(config: AppConfig, handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.update_config(config).await
}

/// Whether the app is running in a Wayland session (always false off Linux)
#[tauri::command]
pub fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    return crate::hotkeys::is_wayland();
    #[cfg(not(target_os = "linux"))]
    false
}

// ─────────────────────────────────────────────────────────────────────────────
// Session Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_session_info(handle: State<'_, ServiceHandle>) -> Result<Option<SessionInfo>, String> {
    Ok(handle.session_info().await)
}

#[tauri::command]
pub async fn get_pull_history_overview(
    filter: baras_types::history::PullFilter,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::PullHistoryOverview, String> {
    Ok(handle.pull_history_overview(filter).await)
}

#[tauri::command]
pub async fn start_history_backfill(stale_only: bool, handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.start_history_backfill(stale_only).await
}

#[tauri::command]
pub async fn cancel_history_backfill(handle: State<'_, ServiceHandle>) -> Result<(), String> {
    handle.cancel_history_backfill();
    Ok(())
}

#[tauri::command]
pub async fn get_history_status(
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::HistoryStatus, String> {
    Ok(handle.history_status().await)
}

#[tauri::command]
pub async fn get_library(handle: State<'_, ServiceHandle>) -> Result<Vec<baras_types::history::LibraryRow>, String> {
    Ok(handle.library().await)
}

#[tauri::command]
pub async fn set_log_favorite(
    filename: String,
    favorite: bool,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_log_favorite(filename, favorite).await)
}

#[tauri::command]
pub fn set_log_meta(
    filename: String,
    tags: Vec<String>,
    note: String,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_log_meta(&filename, tags, &note))
}

#[tauri::command]
pub fn set_pull_hidden(
    filename: String,
    start_ms: i64,
    hidden: bool,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_pull_hidden(&filename, start_ms, hidden))
}

#[tauri::command]
pub fn remove_run_tag_for_log(filename: String, tag: String, handle: State<'_, ServiceHandle>) -> Result<bool, String> {
    Ok(handle.remove_run_tag_for_log(&filename, &tag))
}

#[tauri::command]
pub async fn get_retained_content(
    handle: State<'_, ServiceHandle>,
) -> Result<Vec<baras_types::history::ContentTag>, String> {
    Ok(handle.retained_content().await)
}

#[tauri::command]
pub async fn set_retained_content(
    retain: Vec<baras_types::history::ContentTag>,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_retained_content(retain).await)
}

#[tauri::command]
pub async fn preview_log_cleanup(
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::CleanupPlan, String> {
    Ok(handle.preview_log_cleanup().await)
}

#[tauri::command]
pub async fn run_log_cleanup(handle: State<'_, ServiceHandle>) -> Result<baras_types::history::CleanupReport, String> {
    Ok(handle.run_log_cleanup().await)
}

#[tauri::command]
pub async fn restore_log(filename: String, handle: State<'_, ServiceHandle>) -> Result<String, String> {
    handle
        .restore_log(filename)
        .await
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn delete_logs(
    paths: Vec<std::path::PathBuf>,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::DeleteReport, String> {
    Ok(handle.delete_logs(paths).await)
}

#[tauri::command]
pub async fn archive_logs(
    paths: Vec<std::path::PathBuf>,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::CleanupReport, String> {
    Ok(handle.archive_logs(paths).await)
}

#[tauri::command]
pub async fn set_log_parsely_link(
    path: std::path::PathBuf,
    link: String,
    visibility: u8,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_log_parsely_link(path, link, visibility).await)
}

#[tauri::command]
pub async fn get_operation_runs(
    filter: baras_types::history::PullFilter,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::history::RunList, String> {
    Ok(handle.operation_runs(filter).await)
}

#[tauri::command]
pub async fn get_session_run_links(
    handle: State<'_, ServiceHandle>,
) -> Result<Vec<baras_types::history::RunLink>, String> {
    Ok(handle.session_run_links().await)
}

#[tauri::command]
pub async fn get_operation_run(
    filename: String,
    start_ms: i64,
    handle: State<'_, ServiceHandle>,
) -> Result<Option<baras_types::history::RunDetail>, String> {
    Ok(handle.operation_run(filename, start_ms).await)
}

#[tauri::command]
pub fn set_run_meta(
    filename: String,
    start_ms: i64,
    meta: baras_types::history::RunMeta,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_run_meta(&filename, start_ms, meta))
}

#[tauri::command]
pub async fn get_dummy_parses(handle: State<'_, ServiceHandle>) -> Result<Vec<baras_types::history::DummyRow>, String> {
    Ok(handle.dummy_parses().await)
}

#[tauri::command]
pub async fn get_pvp_matches(
    handle: State<'_, ServiceHandle>,
) -> Result<Vec<baras_types::history::PvpMatchRow>, String> {
    Ok(handle.pvp_matches().await)
}

#[tauri::command]
pub async fn get_boss_pulls(
    operation: String,
    boss: String,
    filter: baras_types::history::PullFilter,
    handle: State<'_, ServiceHandle>,
) -> Result<Vec<baras_types::history::PullRow>, String> {
    Ok(handle.boss_pulls(operation, boss, filter).await)
}

#[tauri::command]
pub async fn get_encounter_history(handle: State<'_, ServiceHandle>) -> Result<Vec<EncounterSummary>, String> {
    Ok(handle.encounter_history().await)
}

#[tauri::command]
pub async fn set_encounter_parsely_link(
    encounter_id: u64,
    link: String,
    visibility: u8,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    Ok(handle.set_encounter_parsely_link(encounter_id, link, visibility).await)
}

// ─────────────────────────────────────────────────────────────────────────────
// Profile Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_profile_names(handle: State<'_, ServiceHandle>) -> Result<Vec<String>, String> {
    let config = handle.config().await;
    Ok(config.profile_names())
}

#[tauri::command]
pub async fn get_active_profile(handle: State<'_, ServiceHandle>) -> Result<Option<String>, String> {
    let config = handle.config().await;
    Ok(config.active_profile_name.clone())
}

fn profiles_dir() -> Result<PathBuf, String> {
    baras_core::paths::profiles_dir().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_profile(
    name: String,
    handle: State<'_, ServiceHandle>,
    overlay_state: State<'_, SharedOverlayState>,
) -> Result<(), String> {
    let mut config = handle.config().await;

    // Sync enabled state with actual running overlays before saving,
    // but only when overlays are actually visible and not auto-hidden.
    // When auto-hidden or globally hidden, overlays are temporarily shut down
    // so running state doesn't reflect the user's intent — the config's
    // enabled map is already authoritative from show()/hide() calls.
    if config.overlay_behavior.overlays_visible && !handle.shared.auto_hide.is_auto_hidden() {
        if let Ok(state) = overlay_state.lock() {
            sync_enabled_with_running(&mut config, &state);
        }
        // Flush current overlay positions so the profile captures where
        // overlays actually are on screen, not stale saved positions.
        OverlayManager::flush_positions(&overlay_state, &mut config).await;
    }

    config.save_profile(name, &profiles_dir()?).map_err(|e| e.to_string())?;
    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;
    Ok(())
}

/// Shared logic for loading a profile — used by both the Tauri command and
/// the auto-switch service command so both paths behave identically.
pub async fn apply_profile(
    name: &str,
    handle: &ServiceHandle,
    overlay_state: &SharedOverlayState,
) -> Result<(), String> {
    let old_config = handle.config().await;
    let old_slots = old_config.overlay_settings.raid_overlay.total_slots();

    let mut config = old_config;
    config.load_profile(name).map_err(|e| e.to_string())?;
    let new_slots = config.overlay_settings.raid_overlay.total_slots();

    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;

    // Update raid registry max slots if grid size changed between profiles
    if new_slots != old_slots {
        handle.shared.raid_registry.locked().set_max_slots(new_slots);
    }

    // Reset move mode on profile switch
    if let Ok(mut state) = overlay_state.lock() {
        state.move_mode = false;
        state.placed.clear();
        state.rearrange_mode = false;
    }

    // Apply new profile's overlay settings without flushing old positions —
    // the new profile's positions should be applied as-is.
    OverlayManager::refresh_settings(overlay_state, handle, false).await?;

    Ok(())
}

#[tauri::command]
pub async fn load_profile(
    name: String,
    handle: State<'_, ServiceHandle>,
    overlay_state: State<'_, SharedOverlayState>,
) -> Result<(), String> {
    apply_profile(&name, &handle, &overlay_state).await
}

#[tauri::command]
pub async fn delete_profile(
    name: String,
    handle: State<'_, ServiceHandle>,
    overlay_state: State<'_, SharedOverlayState>,
) -> Result<(), String> {
    let mut config = handle.config().await;
    let was_active = config.active_profile_name.as_deref() == Some(name.as_str());
    config
        .delete_profile(&name, &profiles_dir()?)
        .map_err(|e| e.to_string())?;
    let next_active = config.active_profile_name.clone();
    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;

    // The open profile is gone: switch to the one that took its place, so the
    // live layout (which now saves itself) isn't written over that profile
    if was_active && let Some(next) = next_active {
        apply_profile(&next, &handle, &overlay_state).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn rename_profile(
    old_name: String,
    new_name: String,
    handle: State<'_, ServiceHandle>,
) -> Result<(), String> {
    let mut config = handle.config().await;
    config
        .rename_profile(&old_name, new_name, &profiles_dir()?)
        .map_err(|e| e.to_string())?;
    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Profile Auto-Switch Commands
// ─────────────────────────────────────────────────────────────────────────────

/// Set the conditions that load a profile automatically
#[tauri::command]
pub async fn set_profile_match(
    name: String,
    rule: baras_types::ProfileMatch,
    handle: State<'_, ServiceHandle>,
) -> Result<(), String> {
    let dir = profiles_dir()?;
    let mut config = handle.shared.config.write().await;
    config.set_profile_match(&name, rule).map_err(|e| e.to_string())?;
    config.write_profiles(&dir).map_err(|e| e.to_string())
}

/// Make a profile the one that loads when no conditions match
#[tauri::command]
pub async fn set_default_profile(name: String, handle: State<'_, ServiceHandle>) -> Result<(), String> {
    let dir = profiles_dir()?;
    let mut config = handle.shared.config.write().await;
    config.set_default_profile(&name).map_err(|e| e.to_string())?;
    config.write_profiles(&dir).map_err(|e| e.to_string())
}

// ─────────────────────────────────────────────────────────────────────────────
// Changelog Commands
// ─────────────────────────────────────────────────────────────────────────────

/// Rendered changelog; `should_show` is set when there are unseen versions.
#[derive(serde::Serialize)]
pub struct ChangelogResponse {
    /// No version was ever viewed: a new install, which skips the release notes
    pub first_run: bool,
    pub should_show: bool,
    pub html: Option<String>,
    pub version: String,
}

// `CHANGELOGS: &[(version, markdown)]`, one entry per file in `changelogs/` (see build.rs)
include!(concat!(env!("OUT_DIR"), "/changelogs.rs"));

/// Chronological sort key. Early hotfixes appended 2-3 digits to the day
/// (`2.1501` = Feb 15 hotfix 1, `3.7001` = Mar 7 hotfix 1).
fn version_key(version: &str) -> [u32; 4] {
    let mut parts = version.split('.').map(|p| p.parse().unwrap_or(0));
    let (year, month, patch) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let (day, hotfix) = match patch {
        0..100 => (patch, 0),
        _ if patch / 100 <= 31 => (patch / 100, patch % 100),
        _ => (patch / 1000, patch % 1000),
    };
    [year, month, day, hotfix]
}

/// Changelog for the modal. `history` returns every version; otherwise only the
/// versions released since the last one viewed (just the current one on a fresh install).
#[tauri::command]
pub async fn get_changelog(
    app: AppHandle,
    handle: State<'_, ServiceHandle>,
    history: bool,
) -> Result<ChangelogResponse, String> {
    let config = handle.config().await;
    let current_version = app.config().version.clone().unwrap_or_default();
    let current = version_key(&current_version);
    let viewed = config.last_viewed_changelog_version.as_deref().map(version_key);

    let mut entries: Vec<_> = CHANGELOGS
        .iter()
        .map(|(version, md)| (version_key(version), *md))
        .filter(|(key, _)| history || viewed.map_or(*key == current, |v| *key > v))
        .collect();
    entries.sort_unstable_by_key(|(key, _)| std::cmp::Reverse(*key));

    let first_run = !history && viewed.is_none();
    Ok(ChangelogResponse {
        first_run,
        should_show: !history && !first_run && !entries.is_empty(),
        html: (!entries.is_empty()).then(|| render_changelog_html(&entries)),
        version: current_version,
    })
}

/// Mark the changelog as viewed for the current version.
#[tauri::command]
pub async fn mark_changelog_viewed(app: AppHandle, handle: State<'_, ServiceHandle>) -> Result<(), String> {
    let current_version = app.config().version.clone().unwrap_or_default();
    let mut config = handle.config().await;
    config.last_viewed_changelog_version = Some(current_version);
    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;
    Ok(())
}

/// Render each version as a collapsible `<details>` section titled by its `# ` header;
/// only the first (newest) starts expanded.
fn render_changelog_html(entries: &[([u32; 4], &str)]) -> String {
    use pulldown_cmark::{Options, Parser, html};

    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    let mut out = String::new();
    for (i, (_, md)) in entries.iter().enumerate() {
        let (header, body) = md.split_once('\n').unwrap_or((md, ""));
        let open = if i == 0 { " open" } else { "" };
        out.push_str(&format!(
            "<details{open}><summary>{}</summary>",
            header.trim_start_matches('#').trim()
        ));
        html::push_html(&mut out, Parser::new_ext(body, options));
        out.push_str("</details>");
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Sync the enabled map with actual running overlay state.
/// Only call this when overlays are globally visible and not auto-hidden,
/// otherwise running state doesn't reflect user intent.
fn sync_enabled_with_running(config: &mut AppConfig, overlay_state: &crate::overlay::OverlayState) {
    // Sync all fixed overlay types
    let fixed_types = [
        OverlayType::Personal,
        OverlayType::Raid,
        OverlayType::BossHealth,
        OverlayType::TimersA,
        OverlayType::TimersB,
        OverlayType::Challenges,
        OverlayType::Alerts,
        OverlayType::EffectsA,
        OverlayType::EffectsB,
        OverlayType::EffectsC,
        OverlayType::Cooldowns,
        OverlayType::CooldownsB,
        OverlayType::DotTracker,
        OverlayType::Notes,
        OverlayType::CombatTime,
        OverlayType::AbilityCast,
        OverlayType::PvpScorecard,
        OverlayType::BossPriority,
    ];

    for overlay_type in &fixed_types {
        let running = overlay_state.is_running(*overlay_type);
        config.overlay_settings.set_enabled(overlay_type.config_key(), running);
    }

    // Sync all metric overlay states
    for metric_type in MetricType::all() {
        let running = overlay_state.is_running(OverlayType::Metric(*metric_type));
        config.overlay_settings.set_enabled(metric_type.config_key(), running);
    }
}
