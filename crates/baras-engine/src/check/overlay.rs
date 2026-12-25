use toml::Table;
use toml::de::DeTable;

use crate::dsl::rules::{Finding, Spot};
use crate::dsl::{Applied, BossEncounterDefinition};

/// The boss's own fields, neither its items nor what says which boss it is
pub(super) fn is_own_field(key: &str) -> bool {
    !HEADER.contains(&key) && !LISTS.contains(&key)
}

const LISTS: &[&str] = &[
    "entities",
    "entity",
    "phases",
    "phase",
    "counters",
    "counter",
    "timer",
    "challenges",
    "challenge",
];
/// The app writes these along
const HEADER: &[&str] = &["id", "name", "area_name", "area_id", "area_type"];

pub(super) fn changes(applied: &Applied, base: &BossEncounterDefinition) -> String {
    let mut parts = Vec::new();
    let mut count = |kind: &str, plural: &str, ids: Vec<&str>, known: Vec<&str>| {
        let changed = ids.iter().filter(|id| known.contains(*id)).count();
        let added = ids.len() - changed;
        let name = |n: usize| if n == 1 { kind.to_string() } else { plural.to_string() };
        if added > 0 {
            parts.push(format!("+{added} {}", name(added)));
        }
        if changed > 0 {
            parts.push(format!("{changed} {} changed", name(changed)));
        }
    };
    macro_rules! compare {
        ($list:ident, $id:ident, $kind:literal, $plural:literal) => {
            count(
                $kind,
                $plural,
                (applied.boss.$list.iter().filter(|x| !base.$list.contains(x)))
                    .map(|x| x.$id.as_str())
                    .collect(),
                base.$list.iter().map(|x| x.$id.as_str()).collect(),
            )
        };
    }
    compare!(entities, name, "entity", "entities");
    compare!(phases, id, "phase", "phases");
    compare!(counters, id, "counter", "counters");
    compare!(timers, id, "timer", "timers");
    compare!(challenges, id, "challenge", "challenges");
    let own = |boss: &BossEncounterDefinition| {
        let mut table = Table::try_from(boss).unwrap_or_default();
        table.retain(|key, _| is_own_field(key));
        table
    };
    let (mine, theirs) = (own(&applied.boss), own(base));
    let keys = mine.keys().chain(theirs.keys().filter(|key| !mine.contains_key(*key)));
    parts.extend(
        keys.filter(|key| mine.get(*key) != theirs.get(*key))
            .map(|key| format!("{key} changed")),
    );
    match parts.is_empty() {
        true => "nothing changed".to_string(),
        false => parts.join(", "),
    }
}

/// A boss keeps its name: fights in the history and the player's preferences are kept under it
pub(super) fn ignored_fields(
    base: &BossEncounterDefinition,
    raw: Option<&DeTable>,
    index: usize,
    out: &mut Vec<Finding>,
) {
    let name = raw.and_then(|raw| raw.get("name")?.get_ref().as_str());
    if name.is_some_and(|name| name != base.name) {
        let spot = Spot::new(&base.id, "boss", index).key("name");
        out.push(spot.warning("ignored-field", format!("ignored, this boss stays `{}`", base.name)));
    }
}
