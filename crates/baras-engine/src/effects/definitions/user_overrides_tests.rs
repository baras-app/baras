use super::*;
use crate::effects::parse_effect_definitions;

fn bundled() -> DefinitionSet {
    let src = r#"
        version = 1
        [[effect]]
        id = "probe"
        name = "Probe"
        color = [1, 2, 3, 255]
        duration_secs = 20.0
        [effect.trigger]
        type = "effect_applied"
        effects = [42]
    "#;
    let cfg: super::super::DefinitionConfig = toml::from_str(src).unwrap();
    let mut set = DefinitionSet::new();
    set.add_definitions(cfg.effects, false);
    set
}

#[test]
fn toggle_and_reset_round_trip() {
    let set = bundled();
    let mut def = set.get("probe").unwrap().clone();
    def.enabled = false;
    def.color = None;

    let mut user = UserEffects::default();
    user.upsert(&def, set.get("probe")).unwrap();
    let entry = &user.entries[0];
    assert_eq!(entry.len(), 3, "{entry:?}"); // id, enabled, reset
    assert_eq!(entry["reset"].as_array().unwrap(), &vec![Value::from("color")]);

    let resolved = &user.resolve(&set)[0];
    assert!(!resolved.enabled && resolved.color.is_none());
    assert_eq!(resolved.duration_secs, Some(20.0));
    assert!(!resolved.is_duration_from_player);

    let mut longer = resolved.clone();
    longer.duration_secs = Some(25.0);
    user.upsert(&longer, set.get("probe")).unwrap();
    assert!(user.resolve(&set)[0].is_duration_from_player);

    let mut back = resolved.clone();
    back.enabled = true;
    back.color = Some([1, 2, 3, 255]);
    user.upsert(&back, set.get("probe")).unwrap();
    assert!(user.is_empty());
}

#[test]
fn one_old_alert_becomes_the_list() {
    use baras_types::{AlertMoment, EffectAlert, SPEAK_TEXT};

    let mut set = bundled();
    let mut probe = set.get("probe").unwrap().clone();
    let ours = EffectAlert::new(AlertMoment::StacksReach);
    probe.alerts = vec![ours.clone()];
    set.add_definitions(vec![probe.clone()], true);
    let alert = |on, text: Option<&str>, secs, sound: Option<&str>| EffectAlert {
        text: text.map(str::to_string),
        secs,
        sound: sound.map(str::to_string),
        ..EffectAlert::new(on)
    };
    let changed = |fields: &str| {
        let entry: Table = toml::from_str(&format!("id = \"probe\"\n{fields}")).unwrap();
        let effect = merge(&entry, set.get("probe")).unwrap();
        (effect.alerts, effect.audio.enabled)
    };

    assert_eq!(changed("alert_text = \"Mine\""), (vec![ours.clone()], false));
    assert_eq!(changed("audio = { enabled = true }"), (vec![ours], true));
    assert_eq!(
        changed("alert_on = \"on_apply\"\nalert_text = \"Mine\""),
        (vec![alert(AlertMoment::Start, Some("Mine"), None, None)], false)
    );
    assert_eq!(
        changed("alert_on = \"on_expire\"\nalert_text = \"Mine\"\naudio = { enabled = true }"),
        (
            vec![alert(AlertMoment::End, Some("Mine"), None, Some(SPEAK_TEXT))],
            true
        )
    );
    let voiced = EffectAlert {
        countdown_voice: Some("Jim".to_string()),
        ..alert(AlertMoment::Countdown, None, Some(5.0), None)
    };
    let list = vec![
        alert(AlertMoment::Countdown, Some("Soon"), Some(4.0), None),
        alert(AlertMoment::Countdown, None, Some(3.0), Some("a.mp3")),
        voiced,
    ];
    let old = r#"alert_on = "countdown"
alert_text = "Soon"
alert_countdown_secs = 4.0
audio = { enabled = true, file = "a.mp3", offset = 3, countdown_start = 5, countdown_voice = "Jim" }
"#;
    assert_eq!(changed(old), (list.clone(), true));

    // A whole effect, as a custom one, an import or a version 1 file has it
    let whole = format!(
        "[[effect]]\nid = \"own\"\nname = \"Own\"\ntrigger = {{ type = \"effect_applied\", effects = [1] }}\n{old}"
    );
    let own = parse_effect_definitions(&whole).unwrap().effects.remove(0);
    assert_eq!((&own.alerts, own.audio.enabled), (&list, true));

    // Saved, it holds only the list
    let mut user = UserEffects::default();
    user.upsert(&own, None).unwrap();
    assert!(!user.entries[0].contains_key("alert_text"));
    assert_eq!(user.resolve(&set)[0].alerts, list);
}

#[test]
fn a_file_from_a_newer_version_is_refused_and_left_alone() {
    let dir = std::env::temp_dir().join(format!("baras-newer-effects-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("effects.toml");
    for content in [
        format!("version = {}\n[[effect]]\nid = \"probe\"\n", FILE_VERSION + 1),
        format!("version = {}\n[effect]\nprobe = {{}}\n", FILE_VERSION + 1),
        format!("version = {FILE_VERSION}\ndsl_version = {}\n", EFFECTS_DSL_VERSION + 1),
    ] {
        std::fs::write(&path, &content).unwrap();
        assert!(matches!(
            UserEffects::load(&path, &bundled()),
            Err(UserEffectsError::Newer(..))
        ));
        assert!(UserEffects::default().save(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_with_a_mistake_is_an_error_and_never_touched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let mut mine = UserEffects::default();
    let mut def = bundled().get("probe").unwrap().clone();
    def.enabled = false;
    mine.upsert(&def, bundled().get("probe")).unwrap();
    for content in [
        "version = 2\n[[effect]]\nid = \"probe\"\ncolor = [1, 2\n",
        "version = 1\n[[effect]]\nid = \n",
        "version = 2\n[[effects]]\nid = \"probe\"\nenabled = false\n",
        "version = 2\neffect = \"probe\"\n",
    ] {
        std::fs::write(&path, content).unwrap();
        assert!(matches!(
            UserEffects::load(&path, &bundled()),
            Err(UserEffectsError::Parse(..))
        ));
        assert!(mine.save(&path).is_err());
        assert!(UserEffects::default().save(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no backup, no rename"
        );
    }
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    assert!(UserEffects::load(&path, &bundled()).is_err());
    assert!(mine.save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe]);
}

#[test]
fn reading_an_old_file_gives_what_loading_it_does_and_leaves_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = r#"version = 1
[[effect]]
id = "probe"
name = "Mine"
duration_secs = 20.0
trigger = { type = "effect_applied", effects = [42] }
"#;
    std::fs::write(&path, content).unwrap();
    let read = UserEffects::read(&path, &bundled()).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

    let loaded = UserEffects::load(&path, &bundled()).unwrap();
    assert_eq!(read.entries, loaded.entries);
    let backup = path.with_extension("toml.v1.bak");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
    let effects = UserEffects::load(&path, &bundled()).unwrap().apply(&bundled());
    assert!(!effects.get("probe").unwrap().enabled);
    let effect = effects.get("probe_custom").unwrap();
    assert_eq!((effect.name.as_str(), effect.color), ("Mine", None));
}

#[test]
fn a_number_no_effect_can_use_is_not_saved_and_not_used() {
    let mut def = bundled().get("probe").unwrap().clone();
    def.duration_secs = Some(f32::INFINITY);
    let mut user = UserEffects::default();
    assert!(user.upsert(&def, bundled().get("probe")).is_err());
    assert!(user.is_empty());

    user.entries = vec![toml::from_str("id = \"probe\"\nduration_secs = -5.0").unwrap()];
    let (effects, skipped) = user.resolve_with_skipped(&bundled());
    assert!(effects.is_empty());
    assert!(skipped[0].1.contains("duration_secs = -5"), "{skipped:?}");
}

#[test]
fn toggles_are_not_material() {
    let set = bundled();
    let base = set.get("probe").unwrap();
    let mut def = base.clone();
    def.enabled = false;
    def.audio.enabled = true;
    assert!(eq_ignoring_toggles(&def, base));
    def.duration_secs = Some(5.0);
    assert!(!eq_ignoring_toggles(&def, base));
}

// ═══════════════════════════════════════════════════════════════════════════
// Migration from version 2
// ═══════════════════════════════════════════════════════════════════════════

fn kit() -> DefinitionSet {
    let mut set = bundled();
    let src = r#"
        version = 3
        [[effect]]
        id = "shield"
        name = "Shield"
        duration_secs = 12.0
        display_targets = ["effects_a"]
        trigger = { type = "effect_applied", effects = [43], source = "local_player" }
        modifiers = [
            { adjust_duration_secs = 3.0, conditions = [{ type = "discipline", disciplines = ["Pyrotech"] }] },
            { adjust_duration_secs = 1.0, trigger = { type = "effect_applied", effects = [7] } },
        ]
        [[effect]]
        id = "fuel"
        name = "Shipped Fuel"
        enabled = false
        duration_secs = 15.0
        display_targets = ["effects_a"]
        trigger = { type = "effect_applied", effects = [44] }
    "#;
    set.add_definitions(parse_effect_definitions(src).unwrap().effects, false);
    set
}

/// What is on, whatever its id
fn visible(set: &DefinitionSet) -> Vec<String> {
    let mut shown: Vec<String> = set
        .enabled()
        .map(|def| {
            let mut def = def.clone();
            def.id.clear();
            if def.is_duration_from_player {
                def.modifiers.retain(|m| m.trigger.is_some());
            }
            toml::to_string(&def).unwrap()
        })
        .collect();
    shown.sort();
    shown
}

fn as_it_was(content: &str) -> UserEffects {
    let file: UserEffectsFile = toml::from_str(content).unwrap();
    UserEffects::from_entries(file.entries)
}

/// Loads `content` as a player's file and checks what holds for every migration from version 2
fn migrated(content: &str) -> UserEffects {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, content).unwrap();
    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(visible(&user.apply(&kit())), visible(&as_it_was(content).apply(&kit())));

    let backup = path.with_extension("toml.v2.bak");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
    let written = std::fs::read_to_string(&path).unwrap();
    let again = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(again.entries, user.entries);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), written, "once");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "one backup");
    user
}

fn ids(user: &UserEffects) -> Vec<&str> {
    user.entries.iter().filter_map(entry_id).collect()
}

#[test]
fn a_changed_effect_becomes_the_players_own() {
    let user =
        migrated("version = 2\n[[effect]]\nid = \"shield\"\nname = \"Mine\"\naudio = { enabled = true }\nreset = []\n");
    assert_eq!(ids(&user), ["shield", "shield_custom"]);
    assert_eq!(user.entries[0].len(), 3, "{:?}", user.entries[0]);
    let effects = user.apply(&kit());
    assert!(!effects.get("shield").unwrap().enabled);
    let own = effects.get("shield_custom").unwrap();
    assert!(own.enabled && own.audio.enabled);
    assert_eq!((own.name.as_str(), own.duration_secs), ("Mine", Some(12.0)));
    assert_eq!(own.modifiers.len(), 2);
}

#[test]
fn an_effect_only_switched_on_or_off_stays_an_override() {
    let content = "version = 2\n[[effect]]\nid = \"shield\"\nenabled = false\nreset = []\n\
                   [[effect]]\nid = \"fuel\"\nreset = [\"enabled\"]\n";
    assert_eq!(migrated(content).entries, as_it_was(content).entries);
}

#[test]
fn a_changed_effect_that_was_off_stays_off() {
    let user = migrated("version = 2\n[[effect]]\nid = \"shield\"\nname = \"Mine\"\nenabled = false\nreset = []\n");
    let effects = user.apply(&kit());
    assert!(!effects.get("shield").unwrap().enabled);
    assert!(!effects.get("shield_custom").unwrap().enabled);
}

#[test]
fn a_duration_the_player_set_is_final_in_the_copy() {
    let user = migrated("version = 2\n[[effect]]\nid = \"shield\"\nduration_secs = 20.0\nreset = []\n");
    let effects = user.apply(&kit());
    let own = effects.get("shield_custom").unwrap();
    assert_eq!(own.duration_secs, Some(20.0));
    assert_eq!(own.modifiers.len(), 1);
    assert!(own.modifiers[0].trigger.is_some());
}

#[test]
fn own_effects_and_overrides_of_what_is_gone_stay_as_they_are() {
    let content = r#"version = 2
[[effect]]
id = "mine"
name = "Mine"
icd_secs = 3.0
trigger = { type = "effect_applied", effects = [99] }
[[effect]]
id = "vanished"
color = [1, 2, 3, 4]
reset = []
[[effect]]
id = "shield"
duration_secs = -5.0
reset = []
"#;
    assert_eq!(migrated(content).entries, as_it_was(content).entries);
}

#[test]
fn a_taken_id_is_not_used_again() {
    let user = migrated(
        r#"version = 2
[[effect]]
id = "probe"
name = "Changed"
reset = []
[[effect]]
id = "probe_custom"
name = "Mine"
trigger = { type = "effect_applied", effects = [99] }
"#,
    );
    assert_eq!(ids(&user), ["probe", "probe_custom_2", "probe_custom"]);
    let effects = user.apply(&kit());
    assert_eq!(effects.get("probe_custom").unwrap().name, "Mine");
    assert_eq!(effects.get("probe_custom_2").unwrap().name, "Changed");
}

#[test]
fn of_two_entries_with_one_id_the_last_one_counts() {
    let user = migrated(
        "version = 2\n[[effect]]\nid = \"probe\"\nname = \"First\"\nreset = []\n\
         [[effect]]\nid = \"probe\"\nname = \"Last\"\nreset = []\n",
    );
    assert_eq!(ids(&user), ["probe", "probe", "probe_custom"]);
    assert_eq!(user.apply(&kit()).get("probe_custom").unwrap().name, "Last");
}

#[test]
fn an_own_effect_whose_id_we_ship_now_stays_whole_and_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = r#"version = 2
[[effect]]
id = "fuel"
name = "My Fuel"
trigger = { type = "effect_applied", effects = [99] }
"#;
    std::fs::write(&path, content).unwrap();
    let effects = UserEffects::load(&path, &kit()).unwrap().apply(&kit());
    let own = effects.get("fuel_custom").unwrap();
    assert!(own.enabled);
    assert_eq!((own.name.as_str(), own.duration_secs), ("My Fuel", None));
    assert!(own.display_targets.is_empty());
    let shipped = effects.get("fuel").unwrap();
    assert_eq!((shipped.name.as_str(), shipped.enabled), ("Shipped Fuel", false));
}

#[test]
fn a_version_1_file_goes_through_both_migrations_with_one_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = r#"version = 1
[[effect]]
id = "probe"
name = "Mine"
enabled = false
duration_secs = 20.0
trigger = { type = "effect_applied", effects = [42] }
[[effect]]
id = "own"
name = "Own"
trigger = { type = "effect_applied", effects = [99] }
"#;
    std::fs::write(&path, content).unwrap();
    let older = path.with_extension("toml.v1.bak");
    std::fs::write(&older, "from before").unwrap();

    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(ids(&user), ["probe", "probe_custom", "own"]);
    let effects = user.apply(&kit());
    let own = effects.get("probe_custom").unwrap();
    assert_eq!((own.name.as_str(), own.enabled, own.color), ("Mine", false, None));
    assert_eq!(std::fs::read_to_string(&older).unwrap(), "from before");
    let backup = path.with_extension("toml.v1.2.bak");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
    assert_eq!(UserEffects::load(&path, &kit()).unwrap().entries, user.entries);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn an_edit_after_the_migration_stays_an_override() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(
        &path,
        "version = 2\n[[effect]]\nid = \"probe\"\nname = \"Mine\"\nreset = []\n",
    )
    .unwrap();
    let mut user = UserEffects::load(&path, &kit()).unwrap();
    let mut def = kit().get("shield").unwrap().clone();
    def.color = Some([9, 9, 9, 255]);
    user.upsert(&def, kit().get("shield")).unwrap();
    user.save(&path).unwrap();

    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(ids(&user), ["probe", "probe_custom", "shield"]);
    assert_eq!(user.apply(&kit()).get("shield").unwrap().color, Some([9, 9, 9, 255]));
}

#[test]
fn without_bundled_effects_the_migration_waits_also_when_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = "version = 2\n[[effect]]\nid = \"probe\"\nname = \"Mine\"\nreset = []\n";
    std::fs::write(&path, content).unwrap();
    let user = UserEffects::load(&path, &DefinitionSet::new()).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

    user.save(&path).unwrap();
    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(ids(&user), ["probe", "probe_custom"]);
}

#[test]
fn an_unreadable_bundled_file_makes_the_migration_wait() {
    let bundled_dir = tempfile::tempdir().unwrap();
    std::fs::write(bundled_dir.path().join("broken.toml"), "[[effect").unwrap();
    let mut bundled = kit();
    assert_eq!(bundled.add_from_dir(bundled_dir.path()).len(), 1);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = "version = 2\n[[effect]]\nid = \"probe\"\nenabled = false\nreset = []\n";
    std::fs::write(&path, content).unwrap();
    UserEffects::load(&path, &bundled).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
}

#[test]
fn without_a_backup_the_file_stays_and_its_effects_are_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = "version = 2\n[[effect]]\nid = \"probe\"\nname = \"Mine\"\nreset = []\n";
    std::fs::write(&path, content).unwrap();
    // A folder in its place cannot be read as a copy
    std::fs::create_dir(path.with_extension("toml.v2.bak")).unwrap();
    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(user.apply(&kit()).get("probe").unwrap().name, "Mine");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
}

#[test]
fn an_own_effect_with_an_id_we_ship_later_gets_another_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let content = "version = 3\n[[effect]]\nid = \"shield\"\ncolor = [9, 9, 9, 255]\nreset = []\n\
                   [[effect]]\nid = \"fuel\"\nname = \"My Fuel\"\n\
                   trigger = { type = \"effect_applied\", effects = [99] }\n";
    std::fs::write(&path, content).unwrap();

    let user = UserEffects::load(&path, &kit()).unwrap();
    assert_eq!(ids(&user), ["shield", "fuel", "fuel_custom"]);
    let effects = user.apply(&kit());
    let own = effects.get("fuel_custom").unwrap();
    assert_eq!(
        (own.name.as_str(), own.enabled, own.duration_secs),
        ("My Fuel", true, None)
    );
    let shipped = effects.get("fuel").unwrap();
    assert_eq!((shipped.name.as_str(), shipped.enabled), ("Shipped Fuel", false));

    let backup = path.with_extension("toml.v3.bak");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
    assert_eq!(UserEffects::load(&path, &kit()).unwrap().entries, user.entries);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

/// Against the definitions we ship: what was on in version 2 is still there when we merged it or turned it off since
#[test]
fn effects_merged_or_turned_off_since_keep_what_the_player_had() {
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let on = |content: &str| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, content).unwrap();
        let effects = UserEffects::load(&path, &now).unwrap().apply(&now);
        let mut ids: Vec<String> = (effects.enabled().map(|e| e.id.clone()))
            .filter(|id| {
                ["incendiary_missile", "incendiary_round", "kolto_overload_buff"]
                    .iter()
                    .any(|n| id.starts_with(n))
            })
            .collect();
        ids.sort();
        ids
    };
    let file = |entries: &str| format!("version = 2\n{entries}");
    let toggle = |id: &str, on: bool| format!("[[effect]]\nid = \"{id}\"\nenabled = {on}\nreset = []\n");
    let whole = "incendiary_missile_continuous_fire";

    assert_eq!(on(&file(&toggle("scorch", false))), [whole]);
    assert_eq!(on(&file(&toggle(whole, false))), ["incendiary_round_custom"]);
    let both_off = toggle(whole, false) + &toggle("incendiary_round", false);
    assert!(on(&file(&both_off)).is_empty());
    let plain = both_off + &toggle("incendiary_missile", true);
    assert_eq!(on(&file(&plain)), ["incendiary_missile_custom"]);

    let shown = "[[effect]]\nid = \"kolto_overload_buff\"\ndisplay_targets = [\"effects_b\"]\nreset = []\n";
    assert_eq!(on(&file(shown)), [whole, "kolto_overload_buff_custom"]);
}

/// Mirrored halves became one entry: what the player set for one of them stays with that one
#[test]
fn mirrored_effects_keep_what_the_player_set_for_each_side() {
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let load = |entries: &str| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, format!("version = 2\n{entries}")).unwrap();
        UserEffects::load(&path, &now).unwrap().apply(&now)
    };
    let on = |entries: &str| {
        let mut ids: Vec<String> = (load(entries).enabled().map(|e| e.id.clone()))
            .filter(|id| id.starts_with("scorch") || id.starts_with("plasmatize"))
            .collect();
        ids.sort();
        ids
    };
    let off = |id: &str| format!("[[effect]]\nid = \"{id}\"\nenabled = false\nreset = []\n");
    let colored = |id: &str| format!("[[effect]]\nid = \"{id}\"\ncolor = [1, 2, 3, 255]\nreset = []\n");

    assert_eq!(on(""), ["scorch"]);
    assert_eq!(on(&off("scorch")), ["plasmatize_custom"]);
    assert_eq!(on(&off("plasmatize")), ["scorch_custom"]);
    assert!(on(&(off("scorch") + &off("plasmatize"))).is_empty());
    assert_eq!(on(&colored("plasmatize")), ["plasmatize_custom", "scorch_custom"]);

    let both = "[[effect]]\nid = \"scorch\"\nreset = []\n\
                trigger = { type = \"effect_applied\", effects = [3384812186370048, 3391666954174464], source = \"local_player\", target = \"any\" }\n";
    assert_eq!(on(both), ["scorch_custom"], "one bar for a Republic character too");
    let each = load(&(both.to_string() + &colored("plasmatize")));
    let starts_on = |id: &str| toml::Value::try_from(&each.get(id).unwrap().trigger).unwrap()["effects"].clone();
    assert_eq!(starts_on("scorch_custom").as_array().unwrap().len(), 1);
    assert_ne!(starts_on("scorch_custom"), starts_on("plasmatize_custom"));

    let effects = load(&colored("plasmatize"));
    let color = |id: &str| effects.get(id).unwrap().color;
    assert_eq!(color("plasmatize_custom"), Some([1, 2, 3, 255]));
    assert_ne!(color("scorch_custom"), color("plasmatize_custom"));
}

#[test]
fn switches_from_version_2_keep_where_the_effect_was_shown() {
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let load = |entries: &str| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, format!("version = 2\n{entries}")).unwrap();
        UserEffects::load(&path, &now).unwrap().apply(&now)
    };
    let shipped = parse_effect_definitions(SHIPPED_V2).unwrap().effects;
    let before = |id: &str| shipped.iter().find(|e| e.id == id).unwrap().display_targets.clone();

    let on = load("[[effect]]\nid = \"raid_debuff_sundered\"\nenabled = true\nreset = []\n");
    let sundered = on.get("raid_debuff_sundered").unwrap();
    assert!(sundered.enabled);
    assert_eq!(sundered.display_targets, before("raid_debuff_sundered"));

    let sound = load("[[effect]]\nid = \"deflection_buff\"\naudio = { enabled = true }\nreset = []\n");
    let deflection = sound.get("deflection_buff").unwrap();
    assert!(deflection.enabled && deflection.audio.enabled);
    assert!(deflection.display_targets.is_empty());

    // The Imperial bar moved to Effects B: the Republic one was on by itself
    let moved = load(
        "[[effect]]\nid = \"incendiary_missile_continuous_fire\"\ndisplay_targets = [\"effects_b\"]\nreset = []\n",
    );
    assert!(moved.get("incendiary_round_custom").is_some_and(|e| e.enabled));
}

#[test]
fn an_old_export_is_migrated_like_an_old_file() {
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let mut export = parse_effect_definitions(SHIPPED_V2).unwrap();
    export.version = 2;
    export.effects.retain(|e| e.id == "plasmatize");
    assert!(upgraded_import(export.clone(), &now).is_empty());

    export.effects[0].color = Some([1, 2, 3, 255]);
    let mut imported = upgraded_import(export, &now);
    imported.sort_by(|a, b| a.id.cmp(&b.id));
    let got: Vec<_> = imported.iter().map(|e| (e.id.as_str(), e.enabled)).collect();
    assert_eq!(
        got,
        [("plasmatize_custom", true), ("scorch", false), ("scorch_custom", true)]
    );
    assert_eq!(imported[0].color, Some([1, 2, 3, 255]));
}

#[test]
fn every_effect_of_version_2_has_a_place() {
    // Dropped on purpose, and tracked by `eviscerate` since
    const REMOVED: [&str; 2] = ["marked", "burning_slash"];
    let mut now = DefinitionSet::new();
    now.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    for effect in parse_effect_definitions(SHIPPED_V2).unwrap().effects {
        let id = effect.id.as_str();
        let is_listed = MERGED.iter().chain(&MIRRORED).any(|(old, _)| *old == id);
        assert!(now.get(id).is_some() || is_listed || REMOVED.contains(&id), "{id}");
    }
}

#[test]
fn a_change_under_an_old_name_lands_on_the_new_one() {
    let mut bundled = DefinitionSet::new();
    let src = "[[effect]]\nid = 'shell'\nname = 'Shell'\ndefault_stacks = 7\ntrigger = { type = 'effect_applied', effects = [42] }";
    bundled.add_definitions(parse_effect_definitions(src).unwrap().effects, false);
    let entry = |src: &str| resolve_entry(&toml::from_str(src).unwrap(), &bundled).unwrap();
    let changed =
        entry("id = 'shell'\nreset = []\ndefault_charges = 5\ntrigger = { type = 'charges_changed', effects = [42] }");
    assert_eq!(changed.default_stacks, Some(5));
    assert!(matches!(changed.trigger, baras_types::Trigger::StacksChanged { .. }));
    assert_eq!(entry("id = 'shell'\nreset = ['default_charges']").default_stacks, None);
    let scoped = entry("id = 'shell'\nreset = []\nrefresh_scope = 'source'");
    assert_eq!(scoped.tracked_per, baras_types::TrackedPer::Source);
}
