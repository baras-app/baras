use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::Discipline;

/// The choices of a discipline and its mirror, from `definitions/talents/`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentTree {
    /// The Imperial one
    pub discipline: Discipline,
    #[serde(rename = "talent")]
    pub talents: Vec<Talent>,
    /// Only what changes an effect we ship
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<Gear>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talent {
    pub id: String,
    /// One talent per level is picked
    pub level: u8,
    /// In the build we assume until the player picks their own
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_default: bool,
    pub imperial: TalentFace,
    pub republic: TalentFace,
}

/// What one faction sees of a talent
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentFace {
    pub name: String,
    /// File name in icons.zip without `.png`
    pub icon: String,
    pub description: String,
    /// 1 to 3
    pub column: u8,
}

impl Talent {
    pub fn face(&self, is_republic: bool) -> &TalentFace {
        if is_republic { &self.republic } else { &self.imperial }
    }
}

/// A tactical or legendary implant. No id is also a talent's
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    pub id: String,
    pub name: String,
    pub slot: GearSlot,
    /// Implants share one per color, so only tacticals have it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearSlot {
    Tactical,
    Implant,
}

impl GearSlot {
    pub const ALL: [Self; 2] = [Self::Tactical, Self::Implant];

    /// How many are worn at once
    pub fn limit(self) -> usize {
        match self {
            Self::Tactical => 1,
            Self::Implant => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Tactical => "Tactical",
            Self::Implant => "Implants",
        }
    }

    pub fn none_label(self) -> &'static str {
        match self {
            Self::Tactical => "No Relevant Tacticals",
            Self::Implant => "No Relevant Implants",
        }
    }
}

/// What a player picked for a discipline and its mirror. The default is the build we ship
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BuildPicks {
    #[serde(default)]
    pub talents: Vec<String>,
    /// None = the gear of the build we ship, empty = none of what we list
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear: Option<Vec<String>>,
}

impl TalentTree {
    /// The talent of every level and the gear. A level without a known pick has the default
    pub fn resolve(&self, picks: &BuildPicks) -> HashSet<String> {
        let is_picked = |t: &Talent| picks.talents.contains(&t.id);
        let has_pick = |level| self.talents.iter().any(|t| t.level == level && is_picked(t));
        (self.talents.iter())
            .filter(|t| if has_pick(t.level) { is_picked(t) } else { t.is_default })
            .map(|t| &t.id)
            .chain(
                (self.gear.iter())
                    .filter(|g| picks.gear.as_ref().map_or(g.is_default, |ids| ids.contains(&g.id)))
                    .map(|g| &g.id),
            )
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_is_the_shipped_build_until_it_is_picked() {
        let gear = |id: &str, is_default| Gear {
            id: id.into(),
            name: id.into(),
            slot: GearSlot::Implant,
            icon: None,
            is_default,
        };
        let tree = TalentTree {
            discipline: Discipline::Pyrotech,
            talents: Vec::new(),
            gear: vec![gear("worn", true), gear("other", false)],
        };
        let resolved = |gear: Option<&[&str]>| {
            let gear = gear.map(|ids| ids.iter().map(|id| id.to_string()).collect());
            let picks = BuildPicks {
                talents: Vec::new(),
                gear,
            };
            tree.resolve(&picks)
        };
        assert_eq!(resolved(None), HashSet::from(["worn".to_string()]));
        assert_eq!(resolved(Some(&["other"])), HashSet::from(["other".to_string()]));
        assert!(resolved(Some(&[])).is_empty());
    }
}
