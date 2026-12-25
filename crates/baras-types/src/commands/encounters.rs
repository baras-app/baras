use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::BossEncounterDefinition;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossWithPathResponse {
    pub boss: BossEncounterDefinition,
    pub file_path: String,
    pub category: String,
    /// Can be disabled but not deleted
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default)]
    pub builtin_timer_ids: Vec<String>,
    /// Structurally edited by the user (pinned to the user's copy)
    #[serde(default)]
    pub modified_timer_ids: Vec<String>,
    /// `COSMETIC_FIELDS` names the player set as preferences
    #[serde(default)]
    pub timer_pref_fields: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub builtin_phase_ids: Vec<String>,
    #[serde(default)]
    pub modified_phase_ids: Vec<String>,
    #[serde(default)]
    pub builtin_counter_ids: Vec<String>,
    #[serde(default)]
    pub modified_counter_ids: Vec<String>,
    #[serde(default)]
    pub builtin_challenge_ids: Vec<String>,
    #[serde(default)]
    pub modified_challenge_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaListItem {
    pub name: String,
    pub area_id: i64,
    pub file_path: String,
    pub category: String,
    pub boss_count: usize,
    pub timer_count: usize,
    /// No bundled counterpart, so it can be deleted
    #[serde(default)]
    pub is_user: bool,
}

/// Something in the player's definition files that is not used, and why
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionProblem {
    pub file: String,
    #[serde(default)]
    pub line: Option<usize>,
    #[serde(default)]
    pub boss: Option<String>,
    /// None when it is the whole file
    #[serde(default)]
    pub item: Option<String>,
    /// It names a phase, counter, timer or entity that does not exist
    #[serde(default)]
    pub is_reference: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAreaRequest {
    pub name: String,
    pub area_id: i64,
    #[serde(default = "default_operation")]
    pub area_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossEditItem {
    pub id: String,
    pub name: String,
    pub area_name: String,
    pub area_id: i64,
    pub file_path: String,
    #[serde(default)]
    pub difficulties: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub toml: String,
    pub is_bundled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemDiff {
    pub item_type: String,
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBossPreview {
    pub boss_id: String,
    pub boss_name: String,
    pub is_new_boss: bool,
    pub items_to_replace: Vec<ImportItemDiff>,
    pub items_to_add: Vec<ImportItemDiff>,
    pub items_unchanged: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub source_area_name: Option<String>,
    pub bosses: Vec<ImportBossPreview>,
    pub is_new_area: bool,
    pub errors: Vec<String>,
}

fn default_operation() -> String {
    "operation".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossNotesInfo {
    pub id: String,
    pub name: String,
    pub has_notes: bool,
}
