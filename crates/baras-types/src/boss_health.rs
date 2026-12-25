use crate::{HpMarker, Role};

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveShield {
    pub label: String,
    pub remaining: i64,
    pub total: i64,
    /// See `ShieldDefinition::icon_id`
    pub icon_ability_id: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OverlayHealthEntry {
    /// NPC `log_id`: disambiguates same-named entities
    pub entity_id: i64,
    pub name: String,
    pub target_name: Option<String>,
    /// From their discipline, when known
    #[serde(skip)]
    pub target_role: Option<Role>,
    pub current: i32,
    pub max: i32,
    #[serde(skip)]
    pub hp_markers: Vec<HpMarker>,
    #[serde(skip)]
    pub active_shields: Vec<ActiveShield>,
    /// HP% at which this entity is "pushed" out of combat
    #[serde(skip)]
    pub pushes_at: Option<f32>,
}

impl OverlayHealthEntry {
    pub fn percent(&self) -> f32 {
        if self.max > 0 {
            (self.current as f32 / self.max as f32) * 100.0
        } else {
            0.0
        }
    }

    pub fn is_pushed(&self) -> bool {
        self.pushes_at.is_some_and(|threshold| self.percent() <= threshold)
    }
}
