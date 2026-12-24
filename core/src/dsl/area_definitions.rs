use std::path::Path;

use super::loader::{bosses_in_area, load_area_bosses, refuse_dynamic_state};
use super::{
    AreaIndex, DslError, LoadedBoss, OperationTimerStart, TrashCombatEnd, load_area_config, parse_boss_config,
};

#[derive(Debug, Clone, Default)]
pub struct AreaDefinitions {
    pub bosses: Vec<LoadedBoss>,
    pub timer_start: Option<OperationTimerStart>,
    pub combat_end: Option<TrashCombatEnd>,
}

impl AreaDefinitions {
    /// One definition file's text, with the area it is for (0 when it names none)
    pub(crate) fn parse(text: &str) -> Result<(i64, Self), DslError> {
        let config = parse_boss_config(text)?;
        let bosses = bosses_in_area(config.bosses, config.area.as_ref());
        refuse_dynamic_state(&bosses)?;
        let area = config.area.unwrap_or_default();
        let definitions = Self {
            bosses: bosses.into_iter().map(LoadedBoss::new).collect(),
            timer_start: area.timer_start,
            combat_end: area.combat_end,
        };
        Ok((area.area_id, definitions))
    }
}

impl From<Vec<LoadedBoss>> for AreaDefinitions {
    fn from(bosses: Vec<LoadedBoss>) -> Self {
        Self {
            bosses,
            ..Self::default()
        }
    }
}

/// The rules come only from the area's own file, never the training dummy fallback.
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
