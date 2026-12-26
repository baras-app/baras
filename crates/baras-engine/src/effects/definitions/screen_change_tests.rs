//! An update changes nothing on a player's screen but what is listed here

use std::collections::BTreeSet;
use std::path::Path;

use super::*;
use crate::effects::parse_effect_definitions;

/// Republic halves of a mirror pair, which have the Imperial color since
const COLORS: &[&str] = &[
    "battle_readiness_cd",
    "burning_blade",
    "burning_purpose",
    "focused_defense_cd",
    "force_breach",
    "incendiary_round",
    "plasma_brand",
    "plasmatize",
    "reactive_shield_cd",
    "rejuvenate",
    "resilience_cd",
    "sever_force",
    "shrap_bomb_gs",
    "shrap_bomb_ruffian",
    "vital_shot",
    "warding_call_cd",
    "weaken_mind",
    "weaken_mind_tk",
];
const OTHERS: &[&str] = &[
    "burning_slash: gone",
    "cloak_of_pain_others: new and on",
    "endure_pain_others: new and on",
    "energy_shield_others: new and on",
    "invincible_cd: length 180 -> 150",
    "marked: gone",
    "responsive_safeguards_others: new and on",
    "saber_ward_cd: length 90 -> 180",
    "thermal_yield_others: new and on",
    "undying_rage_others: new and on",
    "warding_call_cd: length 180 -> 150",
];

/// What an update changes on a player's screen: every effect of version 2 with the files we ship, untouched and with the
/// changes players make most
fn screen_changes() -> BTreeSet<String> {
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let mut shipped = DefinitionSet::new();
    shipped.add_definitions(parse_effect_definitions(SHIPPED_V2).unwrap().effects, false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let after = |entry: &str| {
        std::fs::write(&path, format!("version = 2\n{entry}")).unwrap();
        UserEffects::read(&path, &now).unwrap().apply(&now)
    };
    let successors = |id: &str| -> Vec<String> {
        let moved = MERGED
            .iter()
            .chain(&MIRRORED)
            .filter(|(old, _)| *old == id)
            .map(|(_, new)| *new);
        [format!("{id}_custom"), id.to_string()]
            .into_iter()
            .chain(moved.map(str::to_string))
            .collect()
    };
    let is_seen =
        |e: &EffectDefinition| e.enabled && (!e.display_targets.is_empty() || !e.alerts.is_empty() || e.audio.enabled);
    let mut changes = BTreeSet::new();
    let mut known: HashSet<String> = HashSet::new();
    for before in shipped.iter() {
        let id = before.id.as_str();
        known.extend(successors(id));
        for (state, change) in [
            ("untouched", ""),
            ("switched off", "enabled = false"),
            ("switched on", "enabled = true"),
            ("sound on", "audio = { enabled = true }"),
            ("recolored", "color = [1, 2, 3, 255]"),
        ] {
            let entry = match change {
                "" => String::new(),
                change => format!("[[effect]]\nid = \"{id}\"\n{change}\nreset = []\n"),
            };
            let mut had = before.clone();
            match state {
                "switched off" => had.enabled = false,
                "switched on" => had.enabled = true,
                "sound on" => had.audio.enabled = true,
                "recolored" => had.color = Some([1, 2, 3, 255]),
                _ => {}
            }
            let set = after(&entry);
            let found: Vec<&EffectDefinition> = successors(id).iter().filter_map(|id| set.get(id)).collect();
            let got = found.iter().find(|e| is_seen(e));
            let looks = |e: &EffectDefinition| {
                let mut targets: Vec<String> = e.display_targets.iter().map(|t| format!("{t:?}")).collect();
                targets.sort();
                [
                    ("overlays", targets.join("+")),
                    ("color", format!("{:02x?}", e.effective_color())),
                    ("length", format!("{}", e.duration_secs.unwrap_or(0.0))),
                    ("sound", format!("{}", e.audio.enabled)),
                ]
            };
            match (is_seen(&had), got) {
                (true, None) => {
                    changes.insert(format!("{id}: gone"));
                }
                (false, Some(got)) if got.id != id && shipped.get(&got.id).is_some_and(is_seen) => {}
                (false, Some(_)) => {
                    changes.insert(format!("{id}: came on"));
                }
                (true, Some(got)) => {
                    for ((what, old), (_, new)) in looks(&had).into_iter().zip(looks(got)) {
                        if old != new {
                            changes.insert(match what {
                                "color" => format!("{id}: color"),
                                _ => format!("{id}: {what} {old} -> {new}"),
                            });
                        }
                    }
                }
                (false, None) => {}
            }
        }
    }
    for effect in now.enabled().filter(|e| !known.contains(&e.id)) {
        changes.insert(format!("{}: new and on", effect.id));
    }
    changes
}

#[test]
fn an_update_changes_only_what_is_listed_on_screen() {
    let colors = COLORS.iter().map(|id| format!("{id}: color"));
    let listed: BTreeSet<String> = colors.chain(OTHERS.iter().map(|s| s.to_string())).collect();
    let changes = screen_changes();
    let new: Vec<_> = changes.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&changes).collect();
    assert!(new.is_empty(), "players would see: {new:#?}");
    assert!(stale.is_empty(), "no longer true: {stale:#?}");
}
