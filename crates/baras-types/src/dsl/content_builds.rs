use serde::{Deserialize, Serialize};

use crate::{BuildPicks, InstanceKind};

/// The builds of one discipline and its mirror
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ContentBuilds {
    pub default: BuildPicks,
    /// Other content follows the default build
    pub own: Vec<(InstanceKind, BuildPicks)>,
}

impl ContentBuilds {
    /// `content`: None = the default build
    pub fn get(&self, content: Option<InstanceKind>) -> &BuildPicks {
        (self.own.iter())
            .find(|(own, _)| Some(*own) == content)
            .map_or(&self.default, |(_, picks)| picks)
    }

    pub fn has_own(&self, content: InstanceKind) -> bool {
        self.own.iter().any(|(own, _)| *own == content)
    }

    /// `picks`: None = the content follows the default build again
    pub fn set(&mut self, content: Option<InstanceKind>, picks: Option<BuildPicks>) {
        let Some(content) = content else {
            self.default = picks.unwrap_or_default();
            return;
        };
        self.own.retain(|(own, _)| *own != content);
        self.own.extend(picks.map(|picks| (content, picks)));
    }
}
