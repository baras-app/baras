use std::collections::HashSet;
use std::path::Path;

use super::*;
use crate::effects::{DefinitionConfig, DefinitionSet, UserEffects};

#[test]
fn bundled_catalogue_files_load_and_reference_valid_ids() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/catalogue");
    let cat = Catalogue::load_snapshot(&dir).unwrap();
    // Catalogue ids never collide with bundled effects (the set keeps the first)
    let effects_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects");
    for entry in std::fs::read_dir(effects_dir).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let config: DefinitionConfig = toml::from_str(&text).unwrap();
        for def in config.effects {
            assert!(
                !cat.contains(&def.id),
                "{} is both bundled and in the catalogue",
                def.id
            );
        }
    }

    assert_eq!(
        cat.trees.len(),
        crate::game_data::Discipline::all().len(),
        "one tree per discipline"
    );
    for tree in &cat.trees {
        let ids: HashSet<&str> = tree.talents.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids.len(),
            tree.talents.len(),
            "{:?}: talent ids are unique",
            tree.discipline
        );
        for level in tree.choice_levels() {
            let row: Vec<_> = tree.row(level).collect();
            assert_eq!(row.len(), 3, "{:?} {level}: three picks", tree.discipline);
            assert!(
                row.iter().filter(|t| t.default).count() <= 1,
                "{:?} {level}: one default",
                tree.discipline
            );
        }
        for t in &tree.talents {
            for p in &t.modifies {
                assert!(
                    cat.contains(&p.effect),
                    "{:?} {}: patches unknown effect {}",
                    tree.discipline,
                    t.id,
                    p.effect
                );
            }
            for r in &t.detect {
                assert!(r.ability.is_some() || r.effect.is_some(), "{}: empty detect rule", t.id);
            }
        }
    }
    for def in &cat.effects {
        assert!(!def.enabled, "{} ships enabled: catalogue entries are opt-in", def.id);
        let requirements = &cat.meta[&def.id].requires_talent;
        if !requirements.is_empty() {
            assert_eq!(requirements.len(), def.disciplines.len(), "{}", def.id);
            for &d in &def.disciplines {
                let talent = requirements.get(&disc_key(d)).and_then(|id| cat.tree(d)?.talent(id));
                assert!(
                    talent.is_some_and(|t| t.kind == TalentKind::Choice),
                    "{} has an invalid requirement for {d:?}",
                    def.id
                );
            }
        }
    }
    assert_eq!(
        cat.meta["assassin_shadow.overcharge_saber_cd"].requires_talent["KineticCombat"],
        "battle_readiness"
    );
    assert_eq!(
        cat.meta["sniper_gunslinger.trauma_physical"].requires_talent["DirtyFighting"],
        "flourish_burst"
    );
    let curated = cat
        .effects
        .iter()
        .find(|e| e.id == "bounty_hunter_trooper.kolto_overload_cd_2")
        .unwrap();
    assert_eq!(curated.color, Some([252, 186, 3, 255]));
    assert_eq!(curated.cooldown_ready_secs, 10.0);
    assert_eq!(curated.duration_secs, Some(180.0));
    let generated = cat
        .effects
        .iter()
        .find(|e| e.id == "assassin_shadow.overcharge_saber_cd")
        .unwrap();
    assert_eq!(generated.color, Some([120, 60, 160, 255]));
    assert_eq!(generated.cooldown_ready_secs, 10.0);
    for def in cat.effects.iter().filter(|e| cat.meta[&e.id].source == "game_data") {
        let ends_with_combat = matches!(cat.meta[&def.id].category.as_str(), "dot" | "debuff");
        assert_eq!(def.track_outside_combat, !ends_with_combat, "{}", def.id);
    }
}

const EFFECTS: &str = r#"
version = 1

[[effect]]
id = "pair.frenzy_cd"
name = "Frenzy Cooldown"
trigger = { type = "ability_cast", abilities = [807767384260608], source = "local_player", target = "any" }
duration_secs = 60.0
display_targets = ["cooldowns"]
disciplines = ["Annihilation", "Watchman"]
catalogue = { category = "cooldown", source = "game_data" }

[[effect]]
id = "pair.juyo_form"
name = "Juyo Form"
trigger = { type = "effect_applied", effects = [3967068017786880], source = "local_player", target = "any" }
duration_secs = 30.0
disciplines = ["Annihilation"]
catalogue = { category = "buff", source = "game_data", max_stacks = 5, log = { Annihilation = { duration_secs = 30.0, max_stacks = 6, seen = 104, verdict = "ok" } } }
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
modifies = [{ effect = "pair.frenzy_cd", set = { color = [1, 2, 3, 255] } }]
"#;

fn sample() -> Catalogue {
    let mut cat = Catalogue::default();
    cat.add_effects_toml(EFFECTS).unwrap();
    cat.add_talents_toml(TALENTS).unwrap();
    cat
}

fn taken(cat: &Catalogue, state: &CatalogueState) -> Vec<(String, PickOrigin)> {
    resolve_tree(&cat.trees[0], state)
        .into_iter()
        .filter(|r| r.taken)
        .map(|r| (r.id, r.origin))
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
    assert!(taken(&cat, &state).contains(&("b".into(), PickOrigin::Default)));

    state
        .detected
        .entry(disc_key(Annihilation))
        .or_default()
        .insert("23".into(), evidence("a", "2026-12-01 10:00:00"));
    assert!(taken(&cat, &state).contains(&("a".into(), PickOrigin::Log)));

    state.set_pick(Annihilation, 23, Some("c".into()));
    let t = taken(&cat, &state);
    assert!(t.contains(&("c".into(), PickOrigin::Manual)));
    assert!(!t.iter().any(|(id, _)| id == "a" || id == "b"));
    assert!(t.contains(&("short_fuse".into(), PickOrigin::Granted)));

    // A pick that names no talent of the row is ignored
    state.set_pick(Annihilation, 23, Some("short_fuse".into()));
    assert!(taken(&cat, &state).contains(&("a".into(), PickOrigin::Log)));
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
    let out = apply_talents(set, &cat, &CatalogueState::default(), &UserEffects::default());

    let rest = out.get("pair.frenzy_cd").expect("Watchman keeps the original");
    assert_eq!(rest.disciplines, vec![crate::game_data::Discipline::Watchman]);
    assert_eq!(rest.duration_secs, Some(60.0));
    let anni = out.get("pair.frenzy_cd@Annihilation").expect("Annihilation copy");
    assert_eq!(anni.duration_secs, Some(30.0));
    assert_eq!(anni.disciplines, vec![crate::game_data::Discipline::Annihilation]);

    // Only catalogue facts change: no copy, the definition stays whole
    assert!(out.get("pair.juyo_form@Annihilation").is_none());
    let meta = patched_meta(&cat.meta["pair.juyo_form"], &[&cat.trees[0].talents[1].modifies[0]]);
    assert_eq!(meta.max_stacks, Some(6));
    assert_eq!(
        meta.log["Annihilation"].max_stacks,
        Some(6),
        "log facts survive a patch"
    );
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
    let out = apply_talents(merged, &cat, &CatalogueState::default(), &user);
    // The duration is pinned, nothing else changes: no split
    assert_eq!(out.get("pair.frenzy_cd").unwrap().duration_secs, Some(45.0));
    assert!(out.get("pair.frenzy_cd@Annihilation").is_none());

    // Disabled effects are not split either
    let mut disabled = DefinitionSet::new();
    disabled.add_definitions(cat.effects.clone(), false);
    let out = apply_talents(disabled, &cat, &CatalogueState::default(), &user);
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
    let mut scanned = CatalogueState::default();
    scanned.detected.entry(d.clone()).or_default().extend([
        ("23".to_string(), evidence("old", "2026-12-01 10:00:00")),
        ("27".to_string(), evidence("new", "2026-12-01 10:00:00")),
    ]);

    let mut current = CatalogueState::default();
    current.set_pick(Annihilation, 27, Some("manual".to_string()));
    current
        .detected
        .entry(d)
        .or_default()
        .insert("23".to_string(), evidence("recent", "2026-12-01 11:00:00"));
    let mut result = LogScan::default();
    current.merge_evidence(scanned, &mut result);
    assert_eq!((result.rows, result.updated), (1, 1));
    assert_eq!(current.pick(Annihilation, 27), Some("manual"));
    assert_eq!(current.evidence(Annihilation, 23).unwrap().talent, "recent");
    assert_eq!(current.evidence(Annihilation, 27).unwrap().talent, "new");
}

#[test]
fn log_scan_reads_only_the_local_player() {
    use crate::game_data::Discipline::Annihilation;
    let dir = std::env::temp_dir().join(format!("baras-catalogue-scan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("combat_2026-12-01_10_00_00_000000.txt");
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
    let scan = scan_logs(std::slice::from_ref(&path), &cat.trees, &mut state);
    assert_eq!(scan.files, 1);
    let ev = state.evidence(Annihilation, 23).expect("row 23 seen");
    assert_eq!(ev.talent, "a", "C needs 3 stacks, only had 2");
    assert_eq!(ev.character, "Syd");
    assert_eq!(ev.seen, "2026-12-01 10:00:04");

    // A later fight showing another pick of the row wins
    let later = dir.join("combat_2026-12-01_11_00_00_000000.txt");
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
    assert_eq!(scan_logs(&files, &cat.trees, &mut state).rows, 1);
    let ev = state.evidence(Annihilation, 23).unwrap();
    assert_eq!((ev.talent.as_str(), ev.count), ("c", 1));

    // Scanning the same logs again changes nothing, counts included
    assert_eq!(scan_logs(&files, &cat.trees, &mut state).rows, 0);
    assert_eq!(state.evidence(Annihilation, 23).unwrap().count, 1);

    // An older log scanned on its own cannot override newer evidence
    scan_logs(std::slice::from_ref(&path), &cat.trees, &mut state);
    assert_eq!(state.evidence(Annihilation, 23).unwrap().talent, "c");
    let _ = std::fs::remove_dir_all(&dir);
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
            trigger_ids(set.get("assassin_shadow.deflection").unwrap())
                .unwrap()
                .1
                .iter()
                .min()
                .unwrap()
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

#[test]
fn downloads_without_tooltips_take_the_shipped_ones() {
    let (cat, _) = shipped();
    let mut bare = cat.clone();
    bare.meta.values_mut().for_each(|m| m.description = None);
    bare.trees
        .iter_mut()
        .flat_map(|t| &mut t.talents)
        .for_each(|t| t.description = None);
    bare.fill_descriptions(&cat);
    assert_eq!((bare.meta, bare.trees), (cat.meta, cat.trees));
}
