use std::path::{Path, PathBuf};

use toml::Table;
use toml::de::DeTable;

use super::finding::{Finding, Spot};
use super::suggest::hint;
use crate::dsl::{BossConfig, BossEncounterDefinition, merge_boss_definition};

/// The bundled file name an overlay is merged into, `None` for any other file
pub(super) fn base_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    [(".legacy_custom.toml", ".legacy.toml"), ("_custom.toml", ".toml")]
        .iter()
        .find_map(|(suffix, base)| Some(format!("{}{base}", name.strip_suffix(suffix)?)))
}

/// As `find_user_file` pairs them: the folder of the same name first
pub(super) fn find_base<'a>(overlay: &Path, files: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let name = base_name(overlay)?;
    let folder = |p: &Path| p.parent().and_then(|p| p.file_name()).map(|n| n.to_os_string());
    let mut named = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| *n == *name))
        .peekable();
    let first = named.peek().copied();
    named.find(|f| folder(f) == folder(overlay)).or(first)
}

pub(super) struct Merged {
    /// The boss with the overlay applied; itself when the bundled file has no such boss
    pub boss: BossEncounterDefinition,
    pub note: String,
}

pub(super) fn merge(
    boss: &BossEncounterDefinition,
    index: usize,
    raw: Option<&DeTable>,
    base: &BossConfig,
    out: &mut Vec<Finding>,
) -> Merged {
    let spot = Spot::new(&boss.id, "boss", index);
    let Some(bundled) = base.bosses.iter().find(|b| b.id == boss.id) else {
        let message = format!(
            "the bundled file has no such boss, so this adds a new one{}",
            hint(&boss.id, base.bosses.iter().map(|b| b.id.as_str()))
        );
        out.push(spot.key("id").warning("unknown-boss", message));
        return Merged {
            boss: boss.clone(),
            note: format!("added {} as a new boss", boss.id),
        };
    };

    if let Some(raw) = raw {
        ignored_fields(boss, bundled, raw, &spot, out);
    }

    let mut merged = bundled.clone();
    merge_boss_definition(&mut merged, boss.clone());
    let fixed = merged.dynamic_timer_conflicts();
    if !fixed.is_empty() {
        let message = format!(
            "something here depends on a dynamic timer, which makes it a fixed one: {}",
            fixed.join(", ")
        );
        out.push(spot.warning("dynamic-timer", message));
    }
    let note = format!("merged into {}: {}", boss.id, changes(boss, bundled));
    Merged { boss: merged, note }
}

fn changes(boss: &BossEncounterDefinition, bundled: &BossEncounterDefinition) -> String {
    let mut parts = Vec::new();
    let mut count = |kind: &str, plural: &str, ids: Vec<&str>, known: Vec<&str>| {
        let replaced = ids.iter().filter(|id| known.contains(*id)).count();
        let added = ids.len() - replaced;
        let name = |n: usize| if n == 1 { kind.to_string() } else { plural.to_string() };
        if added > 0 {
            parts.push(format!("+{added} {}", name(added)));
        }
        if replaced > 0 {
            parts.push(format!("{replaced} {} replaced", name(replaced)));
        }
    };
    macro_rules! compare {
        ($list:ident, $id:ident, $kind:literal, $plural:literal) => {
            count(
                $kind,
                $plural,
                boss.$list.iter().map(|x| x.$id.as_str()).collect(),
                bundled.$list.iter().map(|x| x.$id.as_str()).collect(),
            )
        };
    }
    compare!(entities, name, "entity", "entities");
    compare!(phases, id, "phase", "phases");
    compare!(counters, id, "counter", "counters");
    compare!(timers, id, "timer", "timers");
    compare!(challenges, id, "challenge", "challenges");
    if !boss.maps.is_empty() {
        parts.push("maps replaced".to_string());
    }
    if boss.notes.is_some() {
        parts.push("notes replaced".to_string());
    }
    if !boss.enabled {
        parts.push("turned off".to_string());
    }
    match parts.is_empty() {
        true => "nothing changed".to_string(),
        false => parts.join(", "),
    }
}

// ───────────────────────────────────────────────────────────────────────────
// Fields the merge drops
// ───────────────────────────────────────────────────────────────────────────

const MERGED: &[&str] = &["entities", "phases", "counters", "timer", "challenges", "maps", "notes"];
/// The editor writes these along
const HEADER: &[&str] = &["id", "area_name", "area_id", "area_type"];

fn ignored_fields(
    boss: &BossEncounterDefinition,
    bundled: &BossEncounterDefinition,
    raw: &DeTable,
    spot: &Spot,
    out: &mut Vec<Finding>,
) {
    if raw.contains_key("enabled") && boss.enabled && !bundled.enabled {
        let message = "a `_custom` file cannot turn a bundled boss back on";
        out.push(spot.key("enabled").warning("ignored-field", message));
    }
    for (field, mine, theirs) in [
        ("is_final_boss", boss.is_final_boss, bundled.is_final_boss),
        ("is_optional_boss", boss.is_optional_boss, bundled.is_optional_boss),
    ] {
        if raw.contains_key(field) && !mine && theirs {
            let message = "a `_custom` file can only set this, not clear it";
            out.push(spot.key(field).warning("ignored-field", message));
        }
    }

    let (Ok(mine), Ok(theirs)) = (Table::try_from(boss), Table::try_from(bundled)) else {
        return;
    };
    let handled = |name: &str| {
        MERGED.contains(&name)
            || HEADER.contains(&name)
            || ["enabled", "is_final_boss", "is_optional_boss"].contains(&name)
    };
    for field in super::fields::BOSS.iter().filter(|f| !handled(f.name)) {
        if raw.iter().any(|(key, _)| field.is_named(key.get_ref())) && mine.get(field.name) != theirs.get(field.name) {
            let message = "ignored in a `_custom` file, the bundled value stays";
            out.push(spot.key(field.name).warning("ignored-field", message));
        }
    }
}
