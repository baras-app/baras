//! What is wrong with the player's files, for the screens where they edit them

use baras_core::paths::{user_effects_file, user_encounters_dir};
use baras_engine::check::check_path;
use baras_engine::dsl::{Level, Problem};
use baras_engine::{DefinitionsError, Effects};
use baras_types::{DefinitionProblem, EncounterItemKind};
use tauri::AppHandle;

use super::encounters::load_timer_preferences;
use crate::paths::{bundled_effects_dir, bundled_encounters_dir};
use crate::service::load_catalogue;

/// A TOML error quotes the line it is about, which only reads right in a fixed-width font
pub(super) fn without_quote(message: &str) -> String {
    message
        .lines()
        .map(str::trim)
        .filter(|line| {
            let quoted = line.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start();
            !line.is_empty() && !quoted.starts_with('|')
        })
        .collect::<Vec<_>>()
        .join(": ")
}

fn shown(problem: &Problem) -> DefinitionProblem {
    let file = problem.file.display().to_string();
    let is_reference = ["unknown-reference", "misspelled-entity"].contains(&problem.code);
    let mut message = without_quote(&problem.message)
        .replace(&format!("Failed to parse {file}: "), "")
        .replace(&format!("{file}: "), "");
    // The name that is missing says enough; the path to it in the file does not help a player
    if is_reference
        && let Some((path, rest)) = message.split_once(": ")
        && !path.contains(['`', ' '])
    {
        message = rest.to_string();
    }
    let (boss, item) = named(&problem.item);
    DefinitionProblem {
        file,
        line: problem.line,
        boss,
        item,
        is_reference,
        message: sentence(&message.replace('`', "\"")),
    }
}

/// `<boss> <kind> <id>` as (boss, "Kind id"); anything else stays whole
fn named(item: &str) -> (Option<String>, Option<String>) {
    let mut parts = item.splitn(3, ' ');
    if let (Some(boss), Some(kind), Some(id)) = (parts.next(), parts.next(), parts.next())
        && let Ok(kind) = kind.parse::<EncounterItemKind>()
    {
        return (Some(boss.to_string()), Some(format!("{} {id}", kind.label())));
    }
    (None, Some(item.to_string()).filter(|item| item != "file"))
}

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn whole_failure(error: &DefinitionsError) -> DefinitionProblem {
    DefinitionProblem {
        file: String::new(),
        line: None,
        boss: None,
        item: None,
        is_reference: false,
        message: error.to_string(),
    }
}

/// What a player can act on: a warning says that something is old or odd, not that it does nothing
fn is_shown(problem: &Problem) -> bool {
    problem.level == Level::Error || ["ignored-field", "never-fires", "misspelled-entity"].contains(&problem.code)
}

/// Read anew each time, so a file fixed by hand is seen without a restart
#[tauri::command]
pub async fn get_encounter_problems(app_handle: AppHandle) -> Result<Vec<DefinitionProblem>, String> {
    let bundled = bundled_encounters_dir(&app_handle).ok_or("Could not find bundled encounter definitions")?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(own) = user_encounters_dir().filter(|dir| dir.is_dir()) else {
            return Ok(Vec::new());
        };
        let report = check_path(&own, Some(&bundled)).map_err(|e| e.to_string())?;
        Ok(report.problems.iter().filter(|p| is_shown(p)).map(shown).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_effect_problems(app_handle: AppHandle) -> Result<Vec<DefinitionProblem>, String> {
    let bundled = bundled_effects_dir(&app_handle).ok_or("Could not find bundled effect definitions")?;
    let catalogue = load_catalogue(&app_handle).effects.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let effects = Effects::from_folder(bundled).map(|effects| effects.and_fallback_definitions(catalogue));
        match (effects, user_effects_file()) {
            (Ok(effects), Some(file)) => effects.and_user_file(&file).problems().iter().map(shown).collect(),
            (Ok(effects), None) => effects.problems().iter().map(shown).collect(),
            (Err(e), _) => vec![whole_failure(&e)],
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// One message for each settings file that could not be read
#[tauri::command]
pub async fn get_unreadable_files() -> Vec<String> {
    let mut messages: Vec<String> = baras_core::user_files::unreadable()
        .into_iter()
        .map(|(told, reason)| format!("{told}. {}", without_quote(&reason)))
        .collect();
    messages.extend(load_timer_preferences().err());
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_reference_reads_as_a_sentence() {
        let told = shown(&Problem {
            file: "x_custom.toml".into(),
            line: Some(16),
            level: Level::Error,
            code: "unknown-reference",
            item: "boss_a timer boss_a_blast".to_string(),
            message: "conditions[0].counter_id: no counter `hits` in this boss".to_string(),
        });
        assert_eq!(told.boss.as_deref(), Some("boss_a"));
        assert_eq!(told.item.as_deref(), Some("Timer boss_a_blast"));
        assert_eq!(told.message, "No counter \"hits\" in this boss");
    }

    #[test]
    fn a_toml_error_loses_its_quote() {
        let error = toml::from_str::<toml::Table>("a = 1\nb = \n").unwrap_err().to_string();
        let told = without_quote(&error);
        assert!(told.starts_with("TOML parse error at line 2"), "{told}");
        assert!(!told.contains('|') && !told.contains('\n'), "{told}");
    }
}
