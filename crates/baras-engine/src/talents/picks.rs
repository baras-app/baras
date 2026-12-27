//! The talents, tactical and implants a player picked by hand (`definitions/talents.toml`), kept under the Imperial
//! discipline for both sides. One they never changed is not in it: it has the build we ship. A file that cannot be read is an error and stays as it is, never an empty one.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use baras_types::{BuildPicks, Discipline};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::shown;

const FILE_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum TalentPicksError {
    #[error("could not read or write {}: {}", shown(.0), .1)]
    Io(PathBuf, #[source] std::io::Error),
    #[error("{} has a mistake. It is left as it is, and your talents in it are not used until it is fixed: {}", shown(.0), .1.message())]
    Parse(PathBuf, #[source] toml::de::Error),
    #[error("{} was saved by a newer version of BARAS (format {}); update to edit it", shown(.0), .1)]
    Newer(PathBuf, u32),
    #[error("serialization error")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Deserialize)]
struct FileVersion {
    version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalentPicks {
    version: u32,
    #[serde(default, rename = "build")]
    builds: Vec<PickedBuild>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PickedBuild {
    discipline: Discipline,
    #[serde(default)]
    talents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gear: Option<Vec<String>>,
}

impl Default for TalentPicks {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            builds: Vec::new(),
        }
    }
}

impl TalentPicks {
    pub fn load(path: &Path) -> Result<Self, TalentPicksError> {
        let content = match std::fs::read_to_string(path) {
            Ok(content) => content,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(TalentPicksError::Io(path.to_path_buf(), e)),
        };
        // On its own: a newer file may not parse as this version's shape
        if let Ok(FileVersion { version }) = toml::from_str(&content)
            && version > FILE_VERSION
        {
            return Err(TalentPicksError::Newer(path.to_path_buf(), version));
        }
        toml::from_str(&content).map_err(|e| TalentPicksError::Parse(path.to_path_buf(), e))
    }

    /// Refuses to replace a file it cannot read
    pub fn save(&self, path: &Path) -> Result<(), TalentPicksError> {
        Self::load(path)?;
        let content = toml::to_string_pretty(self)?;
        crate::atomic_write::write_atomic(path, content.as_bytes())
            .map_err(|e| TalentPicksError::Io(path.to_path_buf(), e))
    }

    /// The default when the player never changed them
    pub fn get(&self, discipline: Discipline) -> BuildPicks {
        (self.builds.iter())
            .find(|build| build.discipline == discipline.imperial())
            .map(|build| BuildPicks {
                talents: build.talents.clone(),
                gear: build.gear.clone(),
            })
            .unwrap_or_default()
    }

    /// The default = back to the build we ship
    pub fn set(&mut self, discipline: Discipline, picks: BuildPicks) {
        let discipline = discipline.imperial();
        self.builds.retain(|build| build.discipline != discipline);
        if picks != BuildPicks::default() {
            let BuildPicks { talents, gear } = picks;
            self.builds.push(PickedBuild {
                discipline,
                talents,
                gear,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_are_kept_per_discipline_until_they_are_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("definitions/talents.toml");
        let picked = |talents: &[&str], gear: Option<&[&str]>| BuildPicks {
            talents: talents.iter().map(|id| id.to_string()).collect(),
            gear: gear.map(|ids| ids.iter().map(|id| id.to_string()).collect()),
        };
        let mut picks = TalentPicks::load(&path).unwrap();
        assert_eq!(picks.get(Discipline::Pyrotech), BuildPicks::default());

        picks.set(Discipline::Pyrotech, picked(&["open_flame", "heatstroke"], None));
        picks.set(Discipline::Tactics, picked(&["manhunter"], None));
        // No gear at all is a pick too
        picks.set(Discipline::Pyrotech, picked(&[], Some(&[])));
        picks.save(&path).unwrap();
        let mut read = TalentPicks::load(&path).unwrap();
        assert_eq!(read, picks);
        assert_eq!(read.get(Discipline::AdvancedPrototype), read.get(Discipline::Tactics));
        assert_eq!(read.get(Discipline::Pyrotech), picked(&[], Some(&[])));

        read.set(Discipline::Pyrotech, BuildPicks::default());
        read.save(&path).unwrap();
        let read = TalentPicks::load(&path).unwrap();
        assert_eq!(read.get(Discipline::Pyrotech), BuildPicks::default());
        assert_eq!(read.get(Discipline::Tactics), picked(&["manhunter"], None));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("talents.toml");
        for content in [
            "version = 1\n[[build]]\ndiscipline = \n",
            "version = 1\n[[builds]]\ndiscipline = \"Pyrotech\"\ntalents = []\n",
            "version = 1\n[[build]]\ndiscipline = \"Nobody\"\ntalents = []\n",
            "",
        ] {
            std::fs::write(&path, content).unwrap();
            assert!(matches!(TalentPicks::load(&path), Err(TalentPicksError::Parse(..))));
            assert!(TalentPicks::default().save(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        }

        let newer = "version = 2\nbuild = \"another shape\"\n";
        std::fs::write(&path, newer).unwrap();
        assert!(matches!(TalentPicks::load(&path), Err(TalentPicksError::Newer(_, 2))));
        assert!(TalentPicks::default().save(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
