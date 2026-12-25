use std::sync::Arc;

use crate::dsl::{AreaBosses, OperationTimerStart, TrashCombatEnd};

/// What an area's definitions say. An area without any keeps those of the one before, so both rules ask for the area
#[derive(Debug, Clone, Default)]
pub(super) struct AreaRules {
    pub area_id: i64,
    pub bosses: Arc<AreaBosses>,
    pub timer_start: Option<OperationTimerStart>,
    pub combat_end: Option<TrashCombatEnd>,
}

impl AreaRules {
    pub fn timer_start(&self, area_id: i64) -> Option<&OperationTimerStart> {
        self.timer_start.as_ref().filter(|_| self.area_id == area_id)
    }

    pub fn combat_end(&self, area_id: i64) -> Option<&TrashCombatEnd> {
        self.combat_end.as_ref().filter(|_| self.area_id == area_id)
    }
}
