use crate::Role;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceKind {
    Operation,
    Flashpoint,
    Pvp,
    #[default]
    OpenWorld,
}

impl InstanceKind {
    pub const ALL: [Self; 4] = [Self::Operation, Self::Flashpoint, Self::OpenWorld, Self::Pvp];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Operation => "Operations",
            Self::Flashpoint => "Flashpoints",
            Self::Pvp => "PvP",
            Self::OpenWorld => "Open World",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileContext {
    pub character: String,
    pub instance: InstanceKind,
    /// 4/8/16 inside instanced PvE, otherwise unknown
    pub group_size: Option<u8>,
    pub role: Role,
}

/// Each condition is a set; empty = any. A profile with no conditions is never picked by them
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileMatch {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<InstanceKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group_sizes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<Role>,
}

impl ProfileMatch {
    pub fn is_empty(&self) -> bool {
        self.score() == 0
    }

    /// Character 8, instance 4, group size 2, role 1: each outweighs all below it combined
    pub fn score(&self) -> u8 {
        let w = |set: bool, weight: u8| if set { weight } else { 0 };
        w(!self.characters.is_empty(), 8)
            + w(!self.instances.is_empty(), 4)
            + w(!self.group_sizes.is_empty(), 2)
            + w(!self.roles.is_empty(), 1)
    }

    /// An unknown group size fails a size condition
    pub fn matches(&self, ctx: &ProfileContext) -> bool {
        (self.characters.is_empty() || self.characters.iter().any(|c| c.eq_ignore_ascii_case(&ctx.character)))
            && (self.instances.is_empty() || self.instances.contains(&ctx.instance))
            && (self.group_sizes.is_empty() || ctx.group_size.is_some_and(|s| self.group_sizes.contains(&s)))
            && (self.roles.is_empty() || self.roles.contains(&ctx.role))
    }

    /// Same conditions set, and every one overlaps
    pub fn can_tie(&self, other: &ProfileMatch) -> bool {
        fn overlap<T: PartialEq>(a: &[T], b: &[T]) -> bool {
            a.is_empty() == b.is_empty() && (a.is_empty() || a.iter().any(|x| b.contains(x)))
        }
        !self.is_empty()
            && overlap(&self.characters, &other.characters)
            && overlap(&self.instances, &other.instances)
            && overlap(&self.group_sizes, &other.group_sizes)
            && overlap(&self.roles, &other.roles)
    }
}
