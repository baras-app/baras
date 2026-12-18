//! Encounter Builder request and response shapes

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::BossEncounterDefinition;

/// A boss with its file, and which of its items ship with the app or were edited
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossWithPathResponse {
    pub boss: BossEncounterDefinition,
    pub file_path: String,
    pub category: String,
    /// The boss ships with the app: it can be disabled but not deleted
    #[serde(default)]
    pub is_builtin: bool,
    /// Timer IDs that exist in the bundled (shipped) definition, unmodified.
    #[serde(default)]
    pub builtin_timer_ids: Vec<String>,
    /// Timer IDs that exist in the bundled definition but have a structural edit by the user
    /// (pinned to the user's copy)
    #[serde(default)]
    pub modified_timer_ids: Vec<String>,
    /// Per timer ID: the cosmetic fields the player set as preferences (`COSMETIC_FIELDS` names)
    #[serde(default)]
    pub timer_pref_fields: HashMap<String, Vec<String>>,
    /// Phase IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_phase_ids: Vec<String>,
    /// Phase IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_phase_ids: Vec<String>,
    /// Counter IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_counter_ids: Vec<String>,
    /// Counter IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_counter_ids: Vec<String>,
    /// Challenge IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_challenge_ids: Vec<String>,
    /// Challenge IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_challenge_ids: Vec<String>,
}

/// Area summary for the lazily loaded Encounter Builder list
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaListItem {
    pub name: String,
    pub area_id: i64,
    pub file_path: String,
    pub category: String,
    pub boss_count: usize,
    pub timer_count: usize,
    /// A user-created area file with no bundled counterpart: it can be deleted
    #[serde(default)]
    pub is_user: bool,
}

/// Request to create a new area file
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAreaRequest {
    pub name: String,
    pub area_id: i64,
    #[serde(default = "default_operation")]
    pub area_type: String,
}

/// Request to create a new boss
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

/// Export response with TOML content and whether it came from a bundled area's custom overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub toml: String,
    pub is_bundled: bool,
}

/// Preview item for import diff
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemDiff {
    pub item_type: String,
    pub name: String,
    pub id: String,
}

/// Per-boss preview for import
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

/// Full import preview response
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
