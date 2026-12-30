//! The talent trees and gear of `definitions/talents`, and what the player picked in them

mod picks;

use std::path::Path;

use baras_types::{Class, Gear, InstanceKind, TalentTree};
use tracing::error;

use crate::Talents;

pub use picks::{TalentPicks, TalentPicksError};

pub fn read_trees(dir: &Path) -> Vec<TalentTree> {
    #[derive(serde::Deserialize)]
    struct TreeEntry {
        #[serde(flatten)]
        tree: TalentTree,
        /// Ids of the gear in the build we ship
        default_gear: Vec<String>,
    }
    #[derive(serde::Deserialize)]
    struct GearEntry {
        #[serde(flatten)]
        gear: Gear,
        /// Imperial ones. Empty = everyone
        #[serde(default)]
        classes: Vec<Class>,
    }
    /// The trees of a class, or `gear.toml`
    #[derive(serde::Deserialize)]
    struct TalentFile {
        #[serde(default, rename = "tree")]
        trees: Vec<TreeEntry>,
        #[serde(default)]
        gear: Vec<GearEntry>,
    }

    let (mut trees, mut gear) = (Vec::new(), Vec::new());
    for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let file = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| toml::from_str::<TalentFile>(&text).map_err(|e| e.to_string()));
        match file {
            Ok(file) => {
                trees.extend(file.trees);
                gear.extend(file.gear);
            }
            Err(e) => error!(file = ?path.file_name().unwrap_or_default(), error = %e, "Failed to load talent trees"),
        }
    }
    (trees.into_iter())
        .map(|TreeEntry { mut tree, default_gear }| {
            let class = tree.discipline.class();
            tree.gear = (gear.iter())
                .filter(|g| g.classes.is_empty() || g.classes.contains(&class))
                .map(|g| Gear {
                    is_default: default_gear.contains(&g.gear.id),
                    ..g.gear.clone()
                })
                .collect();
            tree
        })
        .collect()
}

/// Of every discipline with a tree: what the player picked for each content, else the build we ship
pub fn picked_talents(trees: &[TalentTree], picks: &TalentPicks) -> Talents {
    let mut talents = Talents::default();
    for tree in trees {
        let own = InstanceKind::ALL.map(Some).into_iter();
        for content in std::iter::once(None).chain(own) {
            if let Some(build) = picks.get(tree.discipline, content) {
                let picked = tree.resolve(&build);
                talents.insert(tree.discipline.mirror(), content, picked.clone());
                talents.insert(tree.discipline, content, picked);
            }
        }
    }
    talents
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::GearSlot;

    #[test]
    fn shipped_builds_fill_every_gear_slot() {
        let trees = read_trees(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/talents"));
        assert_eq!(trees.len(), 24);
        for tree in &trees {
            for slot in GearSlot::ALL {
                let worn = tree.gear.iter().filter(|g| g.is_default && g.slot == slot).count();
                assert_eq!(worn, slot.limit(), "{:?} {slot:?}", tree.discipline);
            }
        }
    }
}
