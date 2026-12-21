//! Editable parts of a boss encounter and the per-kind lookups the Encounter Builder needs

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{
    BossEncounterDefinition, BossTimerDefinition, ChallengeDefinition, CounterDefinition, EntityDefinition,
    PhaseDefinition,
};

/// One editable part of a boss encounter, as the Encounter Builder sends it
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "item_type", rename_all = "snake_case")]
pub enum EncounterItem {
    Timer(BossTimerDefinition),
    Phase(PhaseDefinition),
    Counter(CounterDefinition),
    Challenge(ChallengeDefinition),
    Entity(EntityDefinition),
}

/// The `item_type` tag of an [`EncounterItem`], also the snippet's table name
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncounterItemKind {
    Timer,
    Phase,
    Counter,
    Challenge,
    Entity,
}

impl EncounterItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timer => "timer",
            Self::Phase => "phase",
            Self::Counter => "counter",
            Self::Challenge => "challenge",
            Self::Entity => "entity",
        }
    }

    /// Capitalized name for messages
    pub fn label(self) -> &'static str {
        match self {
            Self::Timer => "Timer",
            Self::Phase => "Phase",
            Self::Counter => "Counter",
            Self::Challenge => "Challenge",
            Self::Entity => "Entity",
        }
    }
}

impl fmt::Display for EncounterItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EncounterItemKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "timer" => Ok(Self::Timer),
            "phase" => Ok(Self::Phase),
            "counter" => Ok(Self::Counter),
            "challenge" => Ok(Self::Challenge),
            "entity" => Ok(Self::Entity),
            _ => Err(format!("Unknown item type: {s}")),
        }
    }
}

impl EncounterItem {
    /// Get the unique identifier for this item.
    /// Most types use `id` field, Entity uses `name`.
    pub fn id(&self) -> &str {
        match self {
            Self::Timer(t) => &t.id,
            Self::Phase(p) => &p.id,
            Self::Counter(c) => &c.id,
            Self::Challenge(c) => &c.id,
            Self::Entity(e) => &e.name,
        }
    }

    pub fn kind(&self) -> EncounterItemKind {
        match self {
            Self::Timer(_) => EncounterItemKind::Timer,
            Self::Phase(_) => EncounterItemKind::Phase,
            Self::Counter(_) => EncounterItemKind::Counter,
            Self::Challenge(_) => EncounterItemKind::Challenge,
            Self::Entity(_) => EncounterItemKind::Entity,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Item Access on a Boss
// ═══════════════════════════════════════════════════════════════════════════

fn retain_changed<T>(items: &mut Vec<T>, keep: impl FnMut(&T) -> bool) -> bool {
    let before = items.len();
    items.retain(keep);
    before != items.len()
}

fn replace_first<T>(items: &mut [T], new: T, is_target: impl Fn(&T) -> bool) -> bool {
    match items.iter_mut().find(|x| is_target(x)) {
        Some(slot) => {
            *slot = new;
            true
        }
        None => false,
    }
}

impl BossEncounterDefinition {
    pub fn has_item(&self, kind: EncounterItemKind, id: &str) -> bool {
        match kind {
            EncounterItemKind::Timer => self.timers.iter().any(|t| t.id == id),
            EncounterItemKind::Phase => self.phases.iter().any(|p| p.id == id),
            EncounterItemKind::Counter => self.counters.iter().any(|c| c.id == id),
            EncounterItemKind::Challenge => self.challenges.iter().any(|c| c.id == id),
            EncounterItemKind::Entity => self.entities.iter().any(|e| e.name == id),
        }
    }

    /// Whether the boss holds an item equal to `item`
    pub fn contains_item(&self, item: &EncounterItem) -> bool {
        match item {
            EncounterItem::Timer(t) => self.timers.contains(t),
            EncounterItem::Phase(p) => self.phases.contains(p),
            EncounterItem::Counter(c) => self.counters.contains(c),
            EncounterItem::Challenge(c) => self.challenges.contains(c),
            EncounterItem::Entity(e) => self.entities.contains(e),
        }
    }

    /// Removes every item of `kind` with this ID; false when none was there
    pub fn remove_item(&mut self, kind: EncounterItemKind, id: &str) -> bool {
        match kind {
            EncounterItemKind::Timer => retain_changed(&mut self.timers, |t| t.id != id),
            EncounterItemKind::Phase => retain_changed(&mut self.phases, |p| p.id != id),
            EncounterItemKind::Counter => retain_changed(&mut self.counters, |c| c.id != id),
            EncounterItemKind::Challenge => retain_changed(&mut self.challenges, |c| c.id != id),
            EncounterItemKind::Entity => retain_changed(&mut self.entities, |e| e.name != id),
        }
    }

    /// Replaces the item stored under `id` (an entity's old name on rename); false when there is none
    pub fn replace_item(&mut self, id: &str, item: EncounterItem) -> bool {
        match item {
            EncounterItem::Timer(t) => replace_first(&mut self.timers, t, |x| x.id == id),
            EncounterItem::Phase(p) => replace_first(&mut self.phases, p, |x| x.id == id),
            EncounterItem::Counter(c) => replace_first(&mut self.counters, c, |x| x.id == id),
            EncounterItem::Challenge(c) => replace_first(&mut self.challenges, c, |x| x.id == id),
            EncounterItem::Entity(e) => replace_first(&mut self.entities, e, |x| x.name == id),
        }
    }

    /// Replaces the item with the same kind and ID, or appends it
    pub fn upsert_item(&mut self, item: EncounterItem) {
        if self.has_item(item.kind(), item.id()) {
            let id = item.id().to_string();
            self.replace_item(&id, item);
            return;
        }
        match item {
            EncounterItem::Timer(t) => self.timers.push(t),
            EncounterItem::Phase(p) => self.phases.push(p),
            EncounterItem::Counter(c) => self.counters.push(c),
            EncounterItem::Challenge(c) => self.challenges.push(c),
            EncounterItem::Entity(e) => self.entities.push(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(name: &str, is_boss: bool) -> EncounterItem {
        serde_json::from_value(serde_json::json!({ "item_type": "entity", "name": name, "is_boss": is_boss }))
            .expect("entity json")
    }

    #[test]
    fn kind_round_trips_through_str() {
        for kind in [
            EncounterItemKind::Timer,
            EncounterItemKind::Phase,
            EncounterItemKind::Counter,
            EncounterItemKind::Challenge,
            EncounterItemKind::Entity,
        ] {
            assert_eq!(kind.as_str().parse::<EncounterItemKind>(), Ok(kind));
        }
        assert!("boss".parse::<EncounterItemKind>().is_err());
    }

    #[test]
    fn upsert_replace_remove() {
        let mut boss = BossEncounterDefinition::default();
        boss.upsert_item(entity("a", false));
        boss.upsert_item(entity("a", true));
        assert_eq!(boss.entities.len(), 1);
        assert!(boss.contains_item(&entity("a", true)));
        assert!(boss.has_item(EncounterItemKind::Entity, "a"));
        assert!(!boss.has_item(EncounterItemKind::Phase, "a"));
        assert!(!boss.replace_item("b", entity("b", false)));
        assert!(boss.remove_item(EncounterItemKind::Entity, "a"));
        assert!(!boss.remove_item(EncounterItemKind::Entity, "a"));
    }
}
