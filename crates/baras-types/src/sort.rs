use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Desc,
    Asc,
}

impl SortDirection {
    pub fn sql(&self) -> &'static str {
        match self {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatLogSortColumn {
    #[default]
    Time,
    Source,
    Target,
    Type,
    Ability,
    Effect,
    Value,
    Absorbed,
    Overheal,
    Threat,
}

impl CombatLogSortColumn {
    pub fn sql_column(&self) -> &'static str {
        match self {
            CombatLogSortColumn::Time => "combat_time_secs",
            CombatLogSortColumn::Source => "source_name",
            CombatLogSortColumn::Target => "target_name",
            CombatLogSortColumn::Type => "effect_type_id",
            CombatLogSortColumn::Ability => "ability_name",
            CombatLogSortColumn::Effect => "effect_name",
            CombatLogSortColumn::Value => "COALESCE(damage_effective, 0) + COALESCE(heal_effective, 0)",
            CombatLogSortColumn::Absorbed => "COALESCE(damage_absorbed, 0)",
            CombatLogSortColumn::Overheal => "GREATEST(COALESCE(heal_amount, 0) - COALESCE(heal_effective, 0), 0)",
            CombatLogSortColumn::Threat => "COALESCE(threat, 0.0)",
        }
    }
}
