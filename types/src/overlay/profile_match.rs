//! Conditions under which an overlay profile loads automatically

use crate::Role;
use serde::{Deserialize, Serialize};

/// Kind of content the local player is in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceKind {
    Operation,
    Flashpoint,
    Pvp,
    OpenWorld,
}

/// What the local player is doing right now, as far as the log tells
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileContext {
    pub character: String,
    pub instance: InstanceKind,
    /// 4/8/16 inside instanced PvE, otherwise unknown
    pub group_size: Option<u8>,
    pub role: Role,
}

/// Match conditions of a profile. Each condition is a set; empty = any.
/// A profile with no conditions at all is never picked by them.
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

    /// Specificity: character 8, instance 4, group size 2, role 1. Each weight
    /// exceeds the sum of those below it, so a higher condition always wins.
    pub fn score(&self) -> u8 {
        let w = |set: bool, weight: u8| if set { weight } else { 0 };
        w(!self.characters.is_empty(), 8)
            + w(!self.instances.is_empty(), 4)
            + w(!self.group_sizes.is_empty(), 2)
            + w(!self.roles.is_empty(), 1)
    }

    /// Every non-empty condition holds the context's value; an unknown group size fails a size condition.
    pub fn matches(&self, ctx: &ProfileContext) -> bool {
        (self.characters.is_empty() || self.characters.iter().any(|c| c.eq_ignore_ascii_case(&ctx.character)))
            && (self.instances.is_empty() || self.instances.contains(&ctx.instance))
            && (self.group_sizes.is_empty() || ctx.group_size.is_some_and(|s| self.group_sizes.contains(&s)))
            && (self.roles.is_empty() || self.roles.contains(&ctx.role))
    }

    /// Some context matches both with the same score: same conditions set, and every one overlaps.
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
