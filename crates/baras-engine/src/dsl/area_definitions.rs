use hashbrown::HashSet;

use super::loader::{ANY_AREA_ID, bosses_in_area};
use super::{AreaIndex, DslError, Layers, LoadedBoss, OperationTimerStart, Problem, TrashCombatEnd, parse_boss_config};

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

/// The rules come only from the area's own files, never the training dummy fallback.
pub fn load_area_definitions(index: &AreaIndex, area_id: i64) -> Option<AreaDefinitions> {
    let own = index.get(&area_id);
    let entry = own.or_else(|| index.get(&ANY_AREA_ID))?;
    let mut layers = Layers::default();
    // A mistake is of the first file the area has it with
    let mut said = HashSet::new();
    for file in entry.all_files() {
        layers.add_file(file);
        for problem in layers.bosses.iter().flat_map(|boss| LoadedBoss::mistakes(boss, file)) {
            if said.insert((problem.item.clone(), problem.message.clone())) {
                problem.log();
            }
        }
    }
    layers.problems.iter().for_each(Problem::log);
    let area = layers.area.filter(|_| own.is_some()).unwrap_or_default();
    Some(AreaDefinitions {
        bosses: LoadedBoss::checked(layers.bosses, entry.path()),
        timer_start: area.timer_start,
        combat_end: area.combat_end,
    })
}
