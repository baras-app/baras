use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::Discipline;

/// The choices of one discipline, from `definitions/talents/`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentTree {
    pub discipline: Discipline,
    #[serde(rename = "talent")]
    pub talents: Vec<Talent>,
}

/// Mirror talents share one id
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talent {
    pub id: String,
    pub name: String,
    /// File name in icons.zip without `.png`
    pub icon: String,
    pub description: String,
    /// One talent per level is picked
    pub level: u8,
    /// 1 to 3
    pub column: u8,
    /// In the build we assume until the player picks their own
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_default: bool,
}

impl TalentTree {
    /// The talent picked on every level. A level without a known pick has the default
    pub fn resolve(&self, picks: &[String]) -> HashSet<String> {
        let is_picked = |t: &Talent| picks.contains(&t.id);
        let has_pick = |level| self.talents.iter().any(|t| t.level == level && is_picked(t));
        (self.talents.iter())
            .filter(|t| if has_pick(t.level) { is_picked(t) } else { t.is_default })
            .map(|t| t.id.clone())
            .collect()
    }
}
