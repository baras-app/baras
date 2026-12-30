use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};

use baras_types::ParselyUploadResponse;
use flate2::Compression;
use flate2::write::GzEncoder;
use reqwest::multipart::{Form, Part};
use tauri::State;

use crate::service::ServiceHandle;

const PARSELY_URL: &str = "https://parsely.io/api/upload2";
pub(crate) const USER_AGENT: &str = "BARAS v0.1.0";
const REFERER: &str = "baras-app";

/// Catches late-arriving damage/death events from SWTOR's log buffering for accurate classification.
const PARSELY_TRAILING_SECS: u32 = 5;

/// Uploads take only combat logs (by name), so the webview cannot send any other file
fn ensure_combat_log(path: &Path) -> Result<(), String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(baras_core::log_folder::parse_log_filename)
        .map(|_| ())
        .ok_or_else(|| format!("Not a combat log: {}", path.display()))
}

#[tauri::command]
pub async fn upload_to_parsely(
    path: PathBuf,
    visibility: u8,
    notes: Option<String>,
    guild_log: bool,
    guild: Option<String>,
    no_guild: bool,
    handle: State<'_, ServiceHandle>,
) -> Result<ParselyUploadResponse, String> {
    ensure_combat_log(&path)?;
    let metadata = std::fs::metadata(&path).map_err(|e| format!("Failed to read file: {}", e))?;
    if metadata.len() == 0 {
        return Ok(ParselyUploadResponse {
            success: false,
            link: None,
            error: Some("File is empty".to_string()),
        });
    }

    let compressed = gzip_compress_file(&path).map_err(|e| format!("Failed to compress: {}", e))?;

    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("combat.txt")
        .to_string();

    let file_part = Part::bytes(compressed)
        .file_name(filename)
        .mime_str("text/html")
        .map_err(|e| format!("Failed to create file part: {}", e))?;

    let mut form = Form::new()
        .part("file", file_part)
        .text("public", visibility.to_string());

    if let Some(ref note) = notes
        && !note.is_empty()
    {
        form = form.text("notes", note.clone());
    }

    let config = handle.config().await;
    if !config.parsely.username.is_empty() && !config.parsely.password.is_empty() {
        form = form.text("username", config.parsely.username.clone());
        form = form.text("password", config.parsely.password.clone());
        let resolved_guild = resolve_upload_guild(&config.parsely, guild.as_deref(), no_guild);
        if let Some(g) = resolved_guild.as_deref() {
            form = form.text("guild", g.to_string());
        }

        remember_guild(&handle, guild.as_deref()).await;
    }

    if guild_log && !no_guild {
        form = form.text("guild-log", "1");
    }

    let client = reqwest::Client::new();
    let response = client
        .post(PARSELY_URL)
        .header("User-Agent", USER_AGENT)
        .header("Referer", REFERER)
        .multipart(form)
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| format!("Upload failed: {}", e))?;

    let response_text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    parse_parsely_response(&response_text)
}

async fn remember_guild(handle: &ServiceHandle, picked: Option<&str>) {
    let Some(picked) = picked.filter(|p| !p.is_empty()) else {
        return;
    };
    let saved = handle
        .set_config(|config| {
            let parsely = &mut config.parsely;
            if parsely.guilds.iter().any(|g| g == picked) {
                parsely.selected_guild = Some(picked.to_string());
            }
        })
        .await;
    if let Err(e) = saved {
        tracing::warn!(error = %e, "Failed to remember the Parsely guild");
    }
}

/// `no_guild` → None; else the upload modal's choice (if non-empty and configured); else
/// `selected_guild` (last picked).
fn resolve_upload_guild(
    parsely: &baras_types::ParselySettings,
    picked: Option<&str>,
    no_guild: bool,
) -> Option<String> {
    if no_guild {
        return None;
    }
    if let Some(p) = picked
        && !p.is_empty()
        && parsely.guilds.iter().any(|g| g == p)
    {
        return Some(p.to_string());
    }
    parsely.active_guild().map(str::to_string)
}

fn gzip_compress_file(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    std::io::copy(&mut reader, &mut encoder)?;
    encoder.finish()
}

#[tauri::command]
pub async fn upload_encounter_to_parsely(
    path: PathBuf,
    start_line: u64,
    end_line: u64,
    area_entered_line: Option<u64>,
    visibility: u8,
    notes: Option<String>,
    guild_log: bool,
    guild: Option<String>,
    no_guild: bool,
    handle: State<'_, ServiceHandle>,
) -> Result<ParselyUploadResponse, String> {
    ensure_combat_log(&path)?;
    let compressed = extract_and_compress_lines(&path, start_line, end_line, area_entered_line)
        .map_err(|e| format!("Failed to extract lines: {}", e))?;

    if compressed.is_empty() {
        return Ok(ParselyUploadResponse {
            success: false,
            link: None,
            error: Some("No lines extracted".to_string()),
        });
    }

    let base_filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("combat.txt");
    let filename = format!("{}_lines_{}-{}.txt", base_filename, start_line, end_line);

    let file_part = Part::bytes(compressed)
        .file_name(filename)
        .mime_str("text/html")
        .map_err(|e| format!("Failed to create file part: {}", e))?;

    let mut form = Form::new()
        .part("file", file_part)
        .text("public", visibility.to_string());

    if let Some(ref note) = notes
        && !note.is_empty()
    {
        form = form.text("notes", note.clone());
    }

    let config = handle.config().await;
    if !config.parsely.username.is_empty() && !config.parsely.password.is_empty() {
        form = form.text("username", config.parsely.username.clone());
        form = form.text("password", config.parsely.password.clone());
        let resolved_guild = resolve_upload_guild(&config.parsely, guild.as_deref(), no_guild);
        if let Some(g) = resolved_guild.as_deref() {
            form = form.text("guild", g.to_string());
        }

        remember_guild(&handle, guild.as_deref()).await;
    }

    if guild_log && !no_guild {
        form = form.text("guild-log", "1");
    }

    let client = reqwest::Client::new();
    let response = client
        .post(PARSELY_URL)
        .header("User-Agent", USER_AGENT)
        .header("Referer", REFERER)
        .multipart(form)
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| format!("Upload failed: {}", e))?;

    let response_text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    parse_parsely_response(&response_text)
}

/// Includes [`PARSELY_TRAILING_SECS`] past `end_line` for late-arriving damage/death events.
fn extract_and_compress_lines(
    path: &Path,
    start_line: u64,
    end_line: u64,
    area_entered_line: Option<u64>,
) -> std::io::Result<Vec<u8>> {
    let log = std::fs::read(path)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    for line in encounter_lines(&log, start_line, end_line, area_entered_line) {
        encoder.write_all(baras_engine::log::without_ending(line))?;
        encoder.write_all(b"\n")?;
    }
    encoder.finish()
}

/// The `AreaEntered` line always comes first. A fight's lines start right after the fight before it, so when the player
/// zoned in between, that line is among them and the ones above it belong to the previous area.
fn encounter_lines(log: &[u8], start_line: u64, end_line: u64, area_entered_line: Option<u64>) -> Vec<&[u8]> {
    let start_line = area_entered_line
        .filter(|area| (start_line..=end_line).contains(area))
        .unwrap_or(start_line);

    let mut found = Vec::new();
    let mut end_secs = None;
    for (number, line) in (1u64..).zip(baras_engine::log::lines(log)) {
        if number > end_line {
            let in_time = end_secs
                .zip(extract_timestamp_secs(line))
                // Past midnight the time is lower: stop there
                .is_some_and(|(end, now)| (end..=end + PARSELY_TRAILING_SECS).contains(&now));
            if !in_time {
                break;
            }
            found.push(line);
        } else if number >= start_line || Some(number) == area_entered_line {
            found.push(line);
            end_secs = extract_timestamp_secs(line);
        }
    }
    found
}

/// `[HH:MM:SS.mmm] ...` → HH*3600 + MM*60 + SS
fn extract_timestamp_secs(line: &[u8]) -> Option<u32> {
    if line.len() < 14 || line[0] != b'[' {
        return None;
    }
    let h = digit2(line[1], line[2])?;
    let m = digit2(line[4], line[5])?;
    let s = digit2(line[7], line[8])?;
    Some(h * 3600 + m * 60 + s)
}

#[inline]
fn digit2(a: u8, b: u8) -> Option<u32> {
    if a.is_ascii_digit() && b.is_ascii_digit() {
        Some((a - b'0') as u32 * 10 + (b - b'0') as u32)
    } else {
        None
    }
}

fn parse_parsely_response(xml: &str) -> Result<ParselyUploadResponse, String> {
    if xml.contains("<status>error</status>") {
        let error_msg = extract_xml_element(xml, "error").unwrap_or_else(|| "Unknown error".to_string());
        return Ok(ParselyUploadResponse {
            success: false,
            link: None,
            error: Some(error_msg),
        });
    }

    // Check for legacy error format
    if xml.contains("NOT OK") {
        return Ok(ParselyUploadResponse {
            success: false,
            link: None,
            error: Some("Upload rejected by server".to_string()),
        });
    }

    if let Some(link) = extract_xml_element(xml, "file") {
        let link = reqwest::Url::parse(link.trim())
            .ok()
            .filter(|u| u.scheme() == "https" && u.host_str() == Some("parsely.io"))
            .map(String::from);
        return Ok(ParselyUploadResponse {
            success: true,
            link,
            error: None,
        });
    }

    Ok(ParselyUploadResponse {
        success: false,
        link: None,
        error: Some(format!("Unexpected response: {}", xml)),
    })
}

fn extract_xml_element(xml: &str, tag: &str) -> Option<String> {
    let open_tag = format!("<{}>", tag);
    let close_tag = format!("</{}>", tag);

    if let Some(start) = xml.find(&open_tag)
        && let Some(end) = xml.find(&close_tag)
    {
        let content_start = start + open_tag.len();
        if content_start < end {
            return Some(xml[content_start..end].to_string());
        }
    }
    None
}

/// Pairs: integer map keys don't survive the trip to the frontend.
#[tauri::command]
pub async fn query_parsely_ttk_ratings(
    handle: State<'_, ServiceHandle>,
) -> Result<Vec<(u64, baras_types::TtkRating)>, String> {
    Ok(handle.parsely_ttk_ratings().await)
}

#[tauri::command]
pub async fn query_dummy_parse(
    fight_id: u32,
    source_name: String,
    time_range: Option<baras_types::TimeRange>,
    handle: State<'_, ServiceHandle>,
) -> Result<baras_types::DummyParse, String> {
    handle.dummy_parse(fight_id, source_name, time_range).await
}

/// With `local_only`, None means the table has to be downloaded first (ask again without it).
#[tauri::command]
pub async fn query_parsely_percentiles(
    fight_id: u32,
    local_only: bool,
    handle: State<'_, ServiceHandle>,
) -> Result<Option<baras_types::EncounterRatings>, String> {
    Ok(handle.parsely_percentiles(fight_id, local_only).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encounter_upload_starts_with_its_area_line() {
        let log = b"[10:00:00.000] fleet\r\n\r\n[10:00:01.000] idle\r\n[10:00:02.000] area\r\n[10:00:03.000] pull\r\n\
            [10:00:04.000] end\r\n[10:00:09.000] late\r\n[10:00:10.000] next\r\n";
        let cut = |start, area| {
            encounter_lines(log, start, 5, area)
                .into_iter()
                .map(|line| std::str::from_utf8(&line[15..]).unwrap().trim_end())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            cut(1, Some(3)),
            ["area", "pull", "end", "late"],
            "zoned in after the last fight"
        );
        assert_eq!(cut(4, Some(3)), ["area", "pull", "end", "late"], "entered before it");
        assert_eq!(
            cut(4, Some(1)),
            ["fleet", "pull", "end", "late"],
            "lines between are left out"
        );
        assert_eq!(cut(4, None), ["pull", "end", "late"]);
    }
}
