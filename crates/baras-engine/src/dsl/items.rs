//! The five kinds of things a boss is made of, as the loader and the editor see them: a list in the file whose entries
//! have an id

use serde::Serialize;
use serde::de::DeserializeOwned;
use toml::Table;

use super::rules::{BadNumber, in_boss};
use super::{
    BossEncounterDefinition, BossTimerDefinition, ChallengeDefinition, CounterDefinition, EncounterItem,
    EncounterItemKind, EntityDefinition, PhaseDefinition,
};

pub(super) const ALL_KINDS: [EncounterItemKind; 5] = [
    EncounterItemKind::Entity,
    EncounterItemKind::Phase,
    EncounterItemKind::Counter,
    EncounterItemKind::Timer,
    EncounterItemKind::Challenge,
];

/// Of a boss: where it is, not what a player can change on one of ours
pub(super) fn is_identity(key: &str) -> bool {
    ["id", "name", "area_name", "area_id", "area_type"].contains(&key)
}

pub(super) fn list_key(kind: EncounterItemKind) -> &'static str {
    match kind {
        EncounterItemKind::Entity => "entities",
        EncounterItemKind::Phase => "phases",
        EncounterItemKind::Counter => "counters",
        EncounterItemKind::Timer => "timer",
        EncounterItemKind::Challenge => "challenges",
    }
}

pub(super) fn id_key(kind: EncounterItemKind) -> &'static str {
    match kind {
        EncounterItemKind::Entity => "name",
        _ => "id",
    }
}

pub(super) fn is_list(key: &str) -> bool {
    ALL_KINDS
        .iter()
        .any(|kind| key == list_key(*kind) || key == super::rules::other_name(list_key(*kind)))
}

pub(super) trait Item: Serialize + DeserializeOwned + Clone {
    const KIND: EncounterItemKind;
    fn id(&self) -> &str;
    fn list(boss: &BossEncounterDefinition) -> &Vec<Self>;
    fn list_mut(boss: &mut BossEncounterDefinition) -> &mut Vec<Self>;

    /// What is wrong with its numbers
    fn bad_number(&self, boss_id: &str) -> Option<BadNumber> {
        let mut alone = BossEncounterDefinition {
            id: boss_id.to_string(),
            ..Default::default()
        };
        Self::list_mut(&mut alone).push(self.clone());
        in_boss(&alone, 0).into_iter().next()
    }
}

macro_rules! item {
    ($type:ty, $kind:ident, $list:ident, $id:ident) => {
        impl Item for $type {
            const KIND: EncounterItemKind = EncounterItemKind::$kind;
            fn id(&self) -> &str {
                &self.$id
            }
            fn list(boss: &BossEncounterDefinition) -> &Vec<Self> {
                &boss.$list
            }
            fn list_mut(boss: &mut BossEncounterDefinition) -> &mut Vec<Self> {
                &mut boss.$list
            }
        }
    };
}
item!(EntityDefinition, Entity, entities, name);
item!(PhaseDefinition, Phase, phases, id);
item!(CounterDefinition, Counter, counters, id);
item!(BossTimerDefinition, Timer, timers, id);
item!(ChallengeDefinition, Challenge, challenges, id);

/// The boss without its items
pub(super) fn own_fields(boss: &BossEncounterDefinition) -> BossEncounterDefinition {
    BossEncounterDefinition {
        entities: Vec::new(),
        phases: Vec::new(),
        counters: Vec::new(),
        timers: Vec::new(),
        challenges: Vec::new(),
        ..boss.clone()
    }
}

pub(super) fn items_of(boss: &BossEncounterDefinition) -> Vec<EncounterItem> {
    let entities = boss.entities.iter().cloned().map(EncounterItem::Entity);
    let phases = boss.phases.iter().cloned().map(EncounterItem::Phase);
    let counters = boss.counters.iter().cloned().map(EncounterItem::Counter);
    let timers = boss.timers.iter().cloned().map(EncounterItem::Timer);
    let challenges = boss.challenges.iter().cloned().map(EncounterItem::Challenge);
    entities
        .chain(phases)
        .chain(counters)
        .chain(timers)
        .chain(challenges)
        .collect()
}

pub(super) fn find_item(boss: &BossEncounterDefinition, kind: EncounterItemKind, id: &str) -> Option<EncounterItem> {
    items_of(boss).into_iter().find(|i| i.kind() == kind && i.id() == id)
}

pub(super) fn item_table(item: &EncounterItem) -> Result<Table, toml::ser::Error> {
    match item {
        EncounterItem::Entity(e) => Table::try_from(e),
        EncounterItem::Phase(p) => Table::try_from(p),
        EncounterItem::Counter(c) => Table::try_from(c),
        EncounterItem::Timer(t) => Table::try_from(t),
        EncounterItem::Challenge(c) => Table::try_from(c),
    }
}

pub(super) fn bad_number(boss_id: &str, item: &EncounterItem) -> Option<BadNumber> {
    match item {
        EncounterItem::Entity(e) => e.bad_number(boss_id),
        EncounterItem::Phase(p) => p.bad_number(boss_id),
        EncounterItem::Counter(c) => c.bad_number(boss_id),
        EncounterItem::Timer(t) => t.bad_number(boss_id),
        EncounterItem::Challenge(c) => c.bad_number(boss_id),
    }
}
