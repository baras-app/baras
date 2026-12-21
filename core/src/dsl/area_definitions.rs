//! What entering an area installs: its bosses and its `[area]` rules

use std::path::Path;

use super::{AreaIndex, LoadedBoss, OperationTimerStart, TrashCombatEnd, load_area_bosses, load_area_config};

#[derive(Debug, Clone, Default)]
pub struct AreaDefinitions {
    pub bosses: Vec<LoadedBoss>,
    pub timer_start: Option<OperationTimerStart>,
    pub combat_end: Option<TrashCombatEnd>,
}

impl From<Vec<LoadedBoss>> for AreaDefinitions {
    fn from(bosses: Vec<LoadedBoss>) -> Self {
        Self {
            bosses,
            ..Self::default()
        }
    }
}

/// An area's definitions (see `load_area_bosses`). The rules come only from
/// the area's own file, never the training dummy fallback.
pub fn load_area_definitions(
    index: &AreaIndex,
    area_id: i64,
    user_dir: Option<&Path>,
    legacy: bool,
) -> Option<AreaDefinitions> {
    let bosses = load_area_bosses(index, area_id, user_dir, legacy)?;
    let area = index
        .get(&area_id)
        .and_then(|entry| load_area_config(&entry.file_path).ok().flatten())
        .unwrap_or_default();
    Some(AreaDefinitions {
        bosses,
        timer_start: area.timer_start,
        combat_end: area.combat_end,
    })
}
