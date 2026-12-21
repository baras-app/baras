//! One encounter item as a TOML snippet on the clipboard (`[[timer]]`, `[[phase]]`, …),
//! and such a snippet pasted onto a boss as a new item.

use baras_core::boss::{
    BossTimerDefinition, ChallengeDefinition, CounterDefinition, EntityDefinition, PhaseDefinition,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::clipboard::copy_text;
use super::encounters::{create_encounter_item, load_all_bosses};
use crate::service::ServiceHandle;
use baras_core::boss::EncounterItem;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snippet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    timer: Vec<BossTimerDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    phase: Vec<PhaseDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    counter: Vec<CounterDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    challenge: Vec<ChallengeDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    entity: Vec<EntityDefinition>,
}

impl Snippet {
    fn of(item: EncounterItem) -> Self {
        let mut s = Self::default();
        match item {
            EncounterItem::Timer(t) => s.timer.push(t),
            EncounterItem::Phase(p) => s.phase.push(p),
            EncounterItem::Counter(c) => s.counter.push(c),
            EncounterItem::Challenge(c) => s.challenge.push(c),
            EncounterItem::Entity(e) => s.entity.push(e),
        }
        s
    }

    /// The one item the snippet holds
    fn into_item(self) -> Result<EncounterItem, String> {
        let mut items: Vec<EncounterItem> = (self.timer.into_iter().map(EncounterItem::Timer))
            .chain(self.phase.into_iter().map(EncounterItem::Phase))
            .chain(self.counter.into_iter().map(EncounterItem::Counter))
            .chain(self.challenge.into_iter().map(EncounterItem::Challenge))
            .chain(self.entity.into_iter().map(EncounterItem::Entity))
            .collect();
        match items.len() {
            1 => Ok(items.remove(0)),
            0 => Err("The clipboard holds no timer, phase, counter, challenge or entity".to_string()),
            _ => Err("The clipboard holds more than one item: paste them one at a time".to_string()),
        }
    }
}

/// Copies one item as a TOML snippet
#[tauri::command]
pub async fn copy_encounter_item(item: EncounterItem) -> Result<(), String> {
    let text = toml::to_string(&Snippet::of(item)).map_err(|e| format!("Failed to serialize: {e}"))?;
    copy_text(text).await
}

/// Adds a copied item of the tab's `item_type` to the boss. A taken ID gets a
/// numbered suffix; other IDs it names (phases, counters, timers) are kept as copied.
#[tauri::command]
pub async fn paste_encounter_item(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    item_type: String,
    toml_content: String,
) -> Result<EncounterItem, String> {
    let snippet: Snippet =
        toml::from_str(&toml_content).map_err(|e| format!("The clipboard holds no copied encounter item: {e}"))?;
    let mut item = snippet.into_item()?;
    if item.kind().as_str() != item_type {
        return Err(format!("The clipboard holds a {}, not a {item_type}", item.kind()));
    }

    let bosses = load_all_bosses(&app_handle)?;
    let boss = bosses
        .iter()
        .find(|b| b.boss.id == boss_id && b.file_path.to_string_lossy() == file_path)
        .map(|b| &b.boss)
        .ok_or_else(|| format!("Boss '{boss_id}' not found"))?;
    let slot = match &mut item {
        EncounterItem::Timer(t) => Some((&mut t.id, boss.timers.iter().map(|x| x.id.as_str()).collect::<Vec<_>>())),
        EncounterItem::Phase(p) => Some((&mut p.id, boss.phases.iter().map(|x| x.id.as_str()).collect())),
        EncounterItem::Counter(c) => Some((&mut c.id, boss.counters.iter().map(|x| x.id.as_str()).collect())),
        EncounterItem::Challenge(c) => Some((&mut c.id, boss.challenges.iter().map(|x| x.id.as_str()).collect())),
        // Entities are keyed by name: a clash is refused on create
        EncounterItem::Entity(_) => None,
    };
    if let Some((id, taken)) = slot
        && taken.contains(&id.as_str())
    {
        let base = id.clone();
        *id = (2..)
            .map(|n| format!("{base}_{n}"))
            .find(|c| !taken.contains(&c.as_str()))
            .expect("unbounded");
    }

    create_encounter_item(app_handle, service, boss_id, file_path, item).await
}
