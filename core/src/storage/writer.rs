//! What `ParsingSession` records with. Goes with it: `PullRecorder` does this for the `Engine`.

use std::path::Path;

use super::StorageError;
use super::pull_rows::{LiveRows, PullRows};
use super::recorder::write_parquet;
use super::row_context::RowContext;
use crate::combat_log::CombatEvent;
use crate::encounter::ShieldCredit;

#[derive(Debug, Clone, Default)]
pub struct EventMetadata {
    pub encounter_idx: u32,
    pub combat_time_secs: Option<f32>,
    pub phase_id: Option<String>,
    pub phase_name: Option<String>,
    pub area_name: String,
    pub boss_name: Option<String>,
    pub difficulty: Option<String>,
    pub shield_credits: Option<Vec<ShieldCredit>>,
    pub target_is_boss: bool,
}

impl EventMetadata {
    /// Without the shield credits, which the session adds
    pub(crate) fn from_cache(cache: &crate::state::SessionCache, encounter_idx: u32, event: &CombatEvent) -> Self {
        let row = RowContext::of(event, cache, encounter_idx);
        Self {
            encounter_idx,
            combat_time_secs: row.combat_time_secs,
            phase_id: row.phase_id.map(str::to_owned),
            phase_name: row.phase_name.map(str::to_owned),
            area_name: row.area_name.to_owned(),
            boss_name: row.boss_name.map(str::to_owned),
            difficulty: row.difficulty.map(str::to_owned),
            shield_credits: None,
            target_is_boss: row.target_is_boss,
        }
    }

    fn row(&self) -> RowContext<'_> {
        RowContext {
            encounter_idx: self.encounter_idx,
            combat_time_secs: self.combat_time_secs,
            phase_id: self.phase_id.as_deref(),
            phase_name: self.phase_name.as_deref(),
            area_name: &self.area_name,
            boss_name: self.boss_name.as_deref(),
            difficulty: self.difficulty.as_deref(),
            target_is_boss: self.target_is_boss,
            shield_credits: self.shield_credits.as_deref().unwrap_or_default(),
        }
    }
}

pub struct EncounterWriter {
    rows: PullRows,
}

impl EncounterWriter {
    pub(crate) fn with_capacity(chunk_rows: usize) -> Self {
        Self {
            rows: PullRows::new(chunk_rows),
        }
    }

    pub fn push_event(&mut self, event: &CombatEvent, metadata: &EventMetadata) {
        self.rows.append(event, &metadata.row());
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        self.rows.take();
    }

    pub fn live(&self) -> LiveRows<'_> {
        self.rows.live()
    }

    pub(crate) fn write_to_file(&self, path: &Path) -> Result<(), StorageError> {
        let rows = self.live();
        write_parquet(path, rows.sealed.iter().chain(&rows.open))
    }
}
