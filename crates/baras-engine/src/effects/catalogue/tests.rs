use std::path::{Path, PathBuf};

use baras_types::DisplayTarget;
use baras_types::catalogue::{PickSource, RowEvidence};

use super::*;
use crate::effects::{DefinitionConfig, DefinitionSet, UserEffects};

/// Holds for every version of the game data; exact values belong in `EFFECTS`
#[test]
fn the_shipped_catalogue_holds_together() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
    let cat = Catalogue::load_snapshot(&root.join("catalogue")).unwrap();
    let mut built_ins = DefinitionSet::new();
    built_ins.add_from_dir(&root.join("effects"));
    for def in &cat.effects {
        let (id, meta) = (&def.id, &cat.meta[&def.id]);
        assert!(
            built_ins.get(id).is_none(),
            "{id} is both built-in and in the catalogue"
        );
        assert!(!def.enabled, "{id} ships enabled: catalogue entries are opt-in");
        if meta.source == "game_data" {
            let ends_with_combat = matches!(meta.category.as_str(), "dot" | "debuff");
            assert_eq!(def.track_outside_combat, !ends_with_combat, "{id}");
        }
    }
    for tree in &cat.trees {
        let d = tree.discipline;
        assert!(cat.effects_for(d).count() > 0, "{d:?} has no effects");
        // Game update 8.0 grants up to level 83: data from before it lacks those abilities
        assert!(tree.talents.iter().any(|t| t.level >= 83), "{d:?} is from before 8.0");
        for t in &tree.talents {
            let empty = |r: &DetectRule| r.ability.is_none() && r.effect.is_none();
            assert!(!t.detect.iter().any(empty), "{}: empty detect rule", t.id);
        }
    }
}

#[test]
fn every_presentation_exception_reaches_its_effect() {
    let (cat, _) = shipped();
    for (id, fields) in facts::OVERRIDES.iter() {
        let def = cat.effects.iter().find(|e| e.id == *id);
        let def = serde_json::to_value(def.unwrap_or_else(|| panic!("no effect {id}"))).unwrap();
        for (key, value) in fields.iter().filter(|(_, value)| *value != "") {
            // A field at the DSL's own default is not written
            assert!(def.get(key).is_none_or(|v| v == value), "{id}: {key} is {}", def[key]);
        }
    }
}

#[test]
fn an_entry_gets_the_defaults_of_its_category_and_class() {
    let mut cat = Catalogue::default();
    let facts = EFFECTS.replace("pair.", "marauder_sentinel.new_");
    cat.add_file("effects", &facts).unwrap();
    let [cooldown, buff] = &cat.effects[..] else {
        panic!("{:?}", cat.effects);
    };
    assert_eq!(cooldown.display_targets, [DisplayTarget::Cooldowns]);
    assert_eq!(cooldown.display_text.as_deref(), Some("Frenzy"));
    assert_eq!((cooldown.cooldown_ready_secs, buff.cooldown_ready_secs), (10.0, 0.0));
    assert_eq!(buff.display_targets, [DisplayTarget::EffectsA]);
    assert_eq!(buff.color, Some([230, 110, 40, 255]));

    cat.add_file(
        "effects",
        &facts.replace(".new_", ".dot_").replace("\"buff\"", "\"dot\""),
    )
    .unwrap();
    assert!(!cat.effects[3].track_outside_combat);
    let twice = cat.add_file("effects", &facts).unwrap_err();
    assert!(twice.contains("duplicate"), "{twice}");
}

const EFFECTS: &str = r#"
version = 1

[[effect]]
id = "pair.frenzy_cd"
name = "Frenzy Cooldown"
trigger = { type = "cast", ids = [807767384260608], source = "self", target = "any" }
duration_secs = 60.0
disciplines = ["Annihilation", "Watchman"]
category = "cooldown"

[[effect]]
id = "pair.juyo_form"
name = "Juyo Form"
trigger = { type = "applied", ids = [3967068017786880], source = "self", target = "any" }
duration_secs = 30.0
disciplines = ["Annihilation"]
category = "buff"
max_stacks = 5
"#;

const TALENTS: &str = r#"
version = 1

[[tree]]
discipline = "Annihilation"
mirror = "Watchman"

[[tree.talent]]
id = "short_fuse"
name = "Short Fuse"
level = 60
kind = "core"
modifies = [{ effect = "pair.frenzy_cd", add = { duration_secs = -30.0 } }]

[[tree.talent]]
id = "onslaught"
name = "Indefatigable Onslaught"
level = 73
column = 4
kind = "passive"
modifies = [{ effect = "pair.juyo_form", add = { catalogue = { max_stacks = 1 } } }]

[[tree.talent]]
id = "a"
name = "A"
level = 23
column = 1
kind = "choice"
detect = [{ ability = 111 }]

[[tree.talent]]
id = "b"
name = "B"
level = 23
column = 2
kind = "choice"
default = true

[[tree.talent]]
id = "c"
name = "C"
level = 23
column = 3
kind = "choice"
detect = [{ effect = 222, charges_at_least = 3 }]
"#;

fn sample() -> Catalogue {
    let mut cat = Catalogue::default();
    cat.add_file("effects", EFFECTS).unwrap();
    cat.add_file("talents", TALENTS).unwrap();
    cat
}

fn taken(cat: &Catalogue, state: &CatalogueState) -> Vec<(String, PickSource)> {
    resolve_tree(&cat.trees[0], state)
        .into_iter()
        .filter(|r| r.taken)
        .map(|r| (r.talent.id.clone(), r.origin))
        .collect()
}

fn evidence(talent: &str, seen: &str) -> RowEvidence {
    RowEvidence {
        talent: talent.into(),
        seen: seen.into(),
        character: String::new(),
        file: String::new(),
        count: 1,
    }
}

#[test]
fn manual_beats_log_beats_default() {
    use crate::game_data::Discipline::Annihilation;
    let cat = sample();
    let mut state = CatalogueState::default();
    assert!(taken(&cat, &state).contains(&("b".into(), PickSource::Default)));

    state
        .detected
        .entry(disc_key(Annihilation))
        .or_default()
        .insert("23".into(), evidence("a", "2026-12-01 10:00:00"));
    assert!(taken(&cat, &state).contains(&("a".into(), PickSource::Log)));

    state.set_pick(Annihilation, 23, Some("c".into()));
    let t = taken(&cat, &state);
    assert!(t.contains(&("c".into(), PickSource::Manual)));
    assert!(!t.iter().any(|(id, _)| id == "a" || id == "b"));
    assert!(t.contains(&("short_fuse".into(), PickSource::Granted)));

    // A pick that names no talent of the row is ignored
    state.set_pick(Annihilation, 23, Some("short_fuse".into()));
    assert!(taken(&cat, &state).contains(&("a".into(), PickSource::Log)));
}

fn enabled_set(cat: &Catalogue) -> DefinitionSet {
    let mut set = DefinitionSet::new();
    let defs = cat.effects.iter().cloned().map(|mut d| {
        d.enabled = true;
        d
    });
    set.add_definitions(defs.collect(), false);
    set
}

#[test]
fn patch_splits_the_discipline_off() {
    let cat = sample();
    let set = enabled_set(&cat);
    let out = apply_talents(&set, &cat, &CatalogueState::default(), &UserEffects::default());

    let rest = out.get("pair.frenzy_cd").expect("Watchman keeps the original");
    assert_eq!(rest.disciplines, vec![crate::game_data::Discipline::Watchman]);
    assert_eq!(rest.duration_secs, Some(60.0));
    let anni = out.get("pair.frenzy_cd@Annihilation").expect("Annihilation copy");
    assert_eq!(anni.duration_secs, Some(30.0));
    assert_eq!(anni.disciplines, vec![crate::game_data::Discipline::Annihilation]);

    // Only catalogue facts change: no copy, the definition stays whole
    assert!(out.get("pair.juyo_form@Annihilation").is_none());
    let onslaught = &cat.trees[0].talents[1];
    let patches = [(onslaught, &onslaught.modifies[0])];
    assert_eq!(patched_stacks(&cat.meta["pair.juyo_form"], &patches), Some(6));
}

#[test]
fn user_values_win_over_patches() {
    let cat = sample();
    let set = enabled_set(&cat);
    let mut user = UserEffects::default();
    let mut def = set.get("pair.frenzy_cd").unwrap().clone();
    def.duration_secs = Some(45.0);
    user.upsert(&def, set.get("pair.frenzy_cd")).unwrap();
    let merged = user.apply(&set);
    let out = apply_talents(&merged, &cat, &CatalogueState::default(), &user);
    // The duration is pinned, nothing else changes: no split
    assert_eq!(out.get("pair.frenzy_cd").unwrap().duration_secs, Some(45.0));
    assert!(out.get("pair.frenzy_cd@Annihilation").is_none());

    // Disabled effects are not split either
    let mut disabled = DefinitionSet::new();
    disabled.add_definitions(cat.effects.clone(), false);
    let out = apply_talents(&disabled, &cat, &CatalogueState::default(), &user);
    assert_eq!(out.len(), cat.effects.len());
    assert!(out.iter().all(|d| !d.id.contains('@')));
}

#[test]
fn overlap_needs_same_trigger_kind() {
    let cat = sample();
    let cd = &cat.effects[0];
    let mut buff = cd.clone();
    buff.trigger = crate::dsl::Trigger::EffectApplied {
        effects: vec![crate::effects::EffectSelector::Id(807767384260608)],
        source: Default::default(),
        target: Default::default(),
        position: vec![],
    };
    assert!(same_effect(cd, cd));
    assert!(
        !same_effect(cd, &buff),
        "a buff and a cooldown on one id are different effects"
    );
}

#[test]
fn overlap_includes_effect_removals_and_healing() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
    let cat = Catalogue::load_snapshot(&dir.join("catalogue")).unwrap();
    let mut bundled = DefinitionSet::new();
    bundled.add_from_dir(&dir.join("effects"));
    let entry = cat
        .effects
        .iter()
        .find(|e| e.id == "bounty_hunter_trooper.kolto_overload_cd_2")
        .unwrap();
    assert!(same_effect(entry, bundled.get("kolto_overload_cd").unwrap()));
    assert!(!same_effect(entry, bundled.get("kolto_overload_buff").unwrap()));

    let heal = cat
        .effects
        .iter()
        .find(|e| e.id == "operative_scoundrel.curative_jolt_timer")
        .unwrap();
    assert!(same_effect(heal, heal));
    let mut cast = heal.clone();
    cast.trigger = crate::dsl::Trigger::AbilityCast {
        abilities: vec![crate::effects::AbilitySelector::Id(1014376786034688)],
        source: Default::default(),
        target: Default::default(),
        position: vec![],
    };
    assert!(!same_effect(heal, &cast));
}

#[test]
fn catalogue_state_refuses_invalid_or_future_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catalogue.toml");
    assert_eq!(CatalogueState::load(&path).unwrap(), CatalogueState::default());
    CatalogueState::default().save(&path).unwrap();
    assert_eq!(CatalogueState::load(&path).unwrap().version, CATALOGUE_VERSION);
    for invalid in ["version = [", "version = 100000"] {
        std::fs::write(&path, invalid).unwrap();
        assert!(CatalogueState::load(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
    }
}

#[test]
fn merging_scan_evidence_preserves_picks_and_newer_sightings() {
    use crate::game_data::Discipline::Annihilation;
    let d = disc_key(Annihilation);
    let scanned = [
        ("23".to_string(), evidence("old", "2026-12-01 10:00:00")),
        ("27".to_string(), evidence("new", "2026-12-01 10:00:00")),
    ];
    let found = Evidence::from([(d.clone(), scanned.into())]);

    let mut current = CatalogueState::default();
    current.set_pick(Annihilation, 27, Some("manual".to_string()));
    current
        .detected
        .entry(d)
        .or_default()
        .insert("23".to_string(), evidence("recent", "2026-12-01 11:00:00"));
    let result = current.merge_evidence(1, found);
    assert_eq!((result.rows, result.updated), (1, 1));
    assert_eq!(current.pick(Annihilation, 27), Some("manual"));
    assert_eq!(current.evidence(Annihilation, 23).unwrap().talent, "recent");
    assert_eq!(current.evidence(Annihilation, 27).unwrap().talent, "new");
}

#[test]
fn log_scan_reads_only_the_local_player() {
    use crate::game_data::Discipline::Annihilation;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("combat_2026-12-01_10_00_00_000000.txt");
    let me = "@Syd#1|(0.00,0.00,0.00,0.00)|(1/1)";
    let other = "@Mate#2|(0.00,0.00,0.00,0.00)|(1/1)";
    let anni = Annihilation.guid();
    let lines = [
        format!("[10:00:00.000] [{me}] [] [] [AreaEntered {{836045448953664}}: The Fleet {{1}}] (he3000) <v7.0.0b>"),
        format!(
            "[10:00:01.000] [{me}] [] [] [DisciplineChanged {{836045448953665}}: Marauder {{16141010271067846579}}/Annihilation {{{anni}}}]"
        ),
        // Someone else casting the talent proves nothing about mine
        format!(
            "[10:00:02.000] [{other}] [=] [A {{111}}] [Event {{836045448945472}}: AbilityActivate {{836045448945479}}]"
        ),
        format!(
            "[10:00:03.000] [{me}] [=] [C {{222}}] [ApplyEffect {{836045448945477}}: C {{222}}] (2 charges {{836045448953667}})"
        ),
        format!(
            "[10:00:04.000] [{me}] [=] [A {{111}}] [Event {{836045448945472}}: AbilityActivate {{836045448945479}}]"
        ),
    ];
    std::fs::write(&path, lines.join("\r\n")).unwrap();

    let cat = sample();
    let mut state = CatalogueState::default();
    let scan = |files: &[PathBuf], state: &mut CatalogueState| {
        let (read, found) = scan_logs(files, &cat.trees);
        state.merge_evidence(read, found)
    };
    assert_eq!(scan(std::slice::from_ref(&path), &mut state).files, 1);
    let ev = state.evidence(Annihilation, 23).expect("row 23 seen");
    assert_eq!(ev.talent, "a", "C needs 3 stacks, only had 2");
    assert_eq!(ev.character, "Syd");
    assert_eq!(ev.seen, "2026-12-01 10:00:04");

    // A later fight showing another pick of the row wins
    let later = dir.path().join("combat_2026-12-01_11_00_00_000000.txt");
    let more = [
        format!("[11:00:00.000] [{me}] [] [] [AreaEntered {{836045448953664}}: The Fleet {{1}}] (he3000) <v7.0.0b>"),
        format!(
            "[11:00:01.000] [{me}] [] [] [DisciplineChanged {{836045448953665}}: Marauder {{16141010271067846579}}/Annihilation {{{anni}}}]"
        ),
        format!(
            "[11:00:05.000] [{me}] [=] [C {{222}}] [ApplyEffect {{836045448945477}}: C {{222}}] (3 charges {{836045448953667}})"
        ),
    ];
    std::fs::write(&later, more.join("\r\n")).unwrap();
    let files = [path.clone(), later];
    assert_eq!(scan(&files, &mut state).rows, 1);
    let ev = state.evidence(Annihilation, 23).unwrap();
    assert_eq!((ev.talent.as_str(), ev.count), ("c", 1));

    // Scanning the same logs again changes nothing, counts included
    assert_eq!(scan(&files, &mut state).rows, 0);
    assert_eq!(state.evidence(Annihilation, 23).unwrap().count, 1);

    // An older log scanned on its own cannot override newer evidence
    scan(std::slice::from_ref(&path), &mut state);
    assert_eq!(state.evidence(Annihilation, 23).unwrap().talent, "c");

    // Another character in the same log: nothing counts until its discipline is known
    let alt = "@Alt#3|(0.00,0.00,0.00,0.00)|(1/1)";
    let switched = [
        more.join("\r\n"),
        format!("[12:00:00.000] [{alt}] [] [] [AreaEntered {{836045448953664}}: The Fleet {{1}}] (he3000) <v7.0.0b>"),
        format!(
            "[12:00:01.000] [{alt}] [=] [A {{111}}] [Event {{836045448945472}}: AbilityActivate {{836045448945479}}]"
        ),
    ];
    std::fs::write(&files[1], switched.join("\r\n")).unwrap();
    scan(&files, &mut state);
    assert_eq!(state.evidence(Annihilation, 23).unwrap().talent, "c");
}

/// The shipped effects with the shipped catalogue, as the app merges them
fn shipped() -> (Catalogue, DefinitionSet) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
    let cat = Catalogue::load_snapshot(&root.join("catalogue")).unwrap();
    let mut set = DefinitionSet::new();
    let fixed: DefinitionConfig = toml::from_str(include_str!("test_built_ins.toml")).unwrap();
    set.add_definitions(fixed.effects, false);
    for entry in std::fs::read_dir(root.join("effects")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        set.add_definitions(toml::from_str::<DefinitionConfig>(&text).unwrap().effects, false);
    }
    set.add_definitions(cat.effects.clone(), false);
    (cat, set)
}

fn plan(cat: &Catalogue, set: &DefinitionSet, user: &UserEffects) -> Vec<Move> {
    plan_moves(cat, set, &user.apply(set), user)
}

fn move_of<'a>(moves: &'a [Move], id: &str) -> &'a Move {
    moves.iter().find(|m| m.from.iter().any(|f| f == id)).unwrap()
}

#[test]
fn most_built_ins_move_unseen() {
    let (cat, set) = shipped();
    let moves = plan(&cat, &set, &UserEffects::default());
    let safe = moves.iter().filter(|m| m.notes.is_empty()).count();
    assert!(safe * 10 >= moves.len() * 8, "{safe} of {} are safe", moves.len());

    // Both factions' names of one DoT go to its one entry
    let dot = move_of(&moves, "affliction");
    assert_eq!(dot.from, ["affliction", "weaken_mind"]);
    assert_eq!(dot.to.keys().collect::<Vec<_>>(), ["sorcerer_sage.affliction"]);
    // The buff and the cooldown behind it share a trigger but not an entry
    assert_eq!(
        move_of(&moves, "deflection_cd").to.keys().collect::<Vec<_>>(),
        ["assassin_shadow.deflection_cd_2"]
    );
    // On no overlay: nobody sees it, so nothing to take over
    assert!(moves.iter().all(|m| !m.from.contains(&"deflection_buff".to_string())));
    // One effect for all, an entry with its own duration per class
    let ward = move_of(&moves, "saber_ward_cd");
    assert!(ward.to.len() > 1 && !ward.notes.is_empty(), "{ward:?}");
}

#[test]
fn a_move_keeps_the_users_settings_and_can_be_undone() {
    let (cat, set) = shipped();
    let mut user = UserEffects::default();
    let mut mine = set.get("weaken_mind").unwrap().clone();
    mine.color = Some([1, 2, 3, 255]);
    mine.audio.enabled = true;
    mine.audio.file = Some("ding.mp3".into());
    mine.duration_secs = Some(17.0);
    user.upsert(&mine, set.get("weaken_mind")).unwrap();
    let before = user.apply(&set);

    let m = move_of(&plan(&cat, &set, &user), "weaken_mind").clone();
    assert_eq!(
        m.to["sorcerer_sage.affliction"], "weaken_mind",
        "the edited one decides the look"
    );
    let record = apply_move(&m, &set, &mut user).unwrap();

    let after = user.apply(&set);
    let entry = after.get("sorcerer_sage.affliction").unwrap();
    let shipped_entry = set.get("sorcerer_sage.affliction").unwrap();
    assert!(entry.enabled);
    assert_eq!((entry.color, entry.duration_secs), (mine.color, mine.duration_secs));
    assert_eq!(entry.audio.file, mine.audio.file);
    assert_eq!(
        entry.display_text, shipped_entry.display_text,
        "built-in names stay per faction"
    );
    assert_eq!(
        serde_json::to_value((&entry.trigger, &entry.refresh_abilities)).unwrap(),
        serde_json::to_value((&shipped_entry.trigger, &shipped_entry.refresh_abilities)).unwrap()
    );
    assert!(
        ["affliction", "weaken_mind"]
            .iter()
            .all(|id| !after.get(id).unwrap().enabled)
    );
    assert!(
        plan(&cat, &set, &user)
            .iter()
            .all(|m| !m.from.contains(&"weaken_mind".to_string())),
        "a moved effect is not offered again"
    );

    undo_move(&record, &set, &mut user).unwrap();
    let undone = user.apply(&set);
    for def in before.iter() {
        assert_eq!(
            serde_json::to_value(def).unwrap(),
            serde_json::to_value(undone.get(&def.id).unwrap()).unwrap()
        );
    }
}

#[test]
fn moving_leaves_entries_that_are_on_alone_and_undo_keeps_later_edits() {
    let (cat, set) = shipped();
    let id = "sorcerer_sage.affliction";
    let mut user = UserEffects::default();
    let mut on = set.get(id).unwrap().clone();
    on.enabled = true;
    on.color = Some([9, 9, 9, 255]);
    user.upsert(&on, set.get(id)).unwrap();
    let m = move_of(&plan(&cat, &set, &user), "affliction").clone();
    let record = apply_move(&m, &set, &mut user).unwrap();
    assert!(record.to.is_empty(), "it was on before the move");
    assert_eq!(user.apply(&set).get(id).unwrap().color, on.color);

    let mut user = UserEffects::default();
    let record = apply_move(&m, &set, &mut user).unwrap();
    let mut edited = user.apply(&set).get(id).unwrap().clone();
    edited.show_at_secs = 4.0;
    user.upsert(&edited, set.get(id)).unwrap();
    undo_move(&record, &set, &mut user).unwrap();
    let entry = user.apply(&set).get(id).unwrap().clone();
    assert!(!entry.enabled && entry.show_at_secs == 4.0);
}

#[test]
fn undo_keeps_the_entry_when_the_old_effect_is_gone() {
    let (cat, set) = shipped();
    let id = "sorcerer_sage.affliction";
    let mut user = UserEffects::default();
    let record = apply_move(move_of(&plan(&cat, &set, &user), "affliction"), &set, &mut user).unwrap();
    // An app update that ships neither old effect any more
    let mut updated = DefinitionSet::new();
    updated.add_definitions(
        set.iter()
            .filter(|d| !record.from.contains(&d.id))
            .cloned()
            .collect::<Vec<_>>(),
        false,
    );
    assert!(!record.can_undo(&user.apply(&updated)));
    undo_move(&record, &updated, &mut user).unwrap();
    assert!(user.apply(&updated).get(id).unwrap().enabled);
}

#[test]
fn a_move_that_would_lose_something_says_so() {
    let (cat, set) = shipped();
    let with_built_in = |scope: &str, extra: &str, built_in_on: bool| -> UserEffects {
        let text = format!(
            "id = \"mine\"\nname = \"My Deflection\"\nduration_secs = 12.0\ndisplay_targets = [\"effects_b\"]\n{extra}\n\
             trigger = {{ type = \"effect_applied\", effects = [{}], {scope} }}",
            super::overlap::trigger_ids(set.get("assassin_shadow.deflection").unwrap())[0]
        );
        let mut user = UserEffects::default();
        user.upsert(&toml::from_str(&text).unwrap(), None).unwrap();
        let mut built_in = set.get("deflection_buff").unwrap().clone();
        built_in.enabled = built_in_on;
        built_in.display_targets = vec![crate::effects::DisplayTarget::EffectsA];
        user.upsert(&built_in, set.get("deflection_buff")).unwrap();
        user
    };
    let custom = |scope: &str, extra: &str| with_built_in(scope, extra, false);
    let notes = |user: &UserEffects| move_of(&plan(&cat, &set, user), "mine").notes.clone();
    let own = "source = \"local_player\", target = \"any\"";
    assert_eq!(notes(&custom(own, "")), Vec::<String>::new());
    let twice = notes(&with_built_in(own, "", true));
    assert!(twice.iter().any(|n| n.contains("same thing")), "{twice:?}");
    let anyone = notes(&custom(
        "source = \"any\", target = \"any\"",
        "disciplines = [\"Darkness\"]",
    ));
    assert!(anyone.iter().any(|n| n.contains("others")), "{anyone:?}");
    let refreshed = notes(&custom(own, "refresh_abilities = [42]"));
    assert!(
        refreshed.iter().any(|n| n.contains("refresh abilities")),
        "{refreshed:?}"
    );

    // Your own text moves, and an alert on the same trigger is not a duplicate
    let mut user = custom(own, "");
    let m = move_of(&plan(&cat, &set, &user), "mine").clone();
    apply_move(&m, &set, &mut user).unwrap();
    let entry = user.apply(&set).get("assassin_shadow.deflection").unwrap().clone();
    assert_eq!(entry.display_text.as_deref(), Some("My Deflection"));
    let alert = custom(own, "is_alert = true");
    assert!(
        plan(&cat, &set, &alert)
            .iter()
            .all(|m| !m.from.contains(&"mine".to_string()))
    );
}
