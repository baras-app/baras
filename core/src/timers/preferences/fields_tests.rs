use super::fields::reset_cosmetic;
use super::history::structural_hash;
use super::{TimerPreference, TimerPreferences};
use crate::dsl::{BossTimerDefinition, BossTimerDefinitionExt};

fn timer(extra: &str) -> BossTimerDefinition {
    toml::from_str(&format!(
        "id = \"t\"\nname = \"T\"\nduration_secs = 10.0\ntrigger = {{ type = \"combat_start\" }}\n{extra}"
    ))
    .unwrap()
}

#[test]
fn from_diff_picks_only_changed_cosmetic_fields() {
    let base = timer("color = [255, 0, 0, 255]\naudio = { file = \"a.mp3\" }");
    let mut edited = base.clone();
    edited.color = [0, 0, 255, 255];
    edited.audio.file = Some("b.mp3".into());
    edited.duration_secs = 20.0;
    let pref = TimerPreference::from_diff(&base, &edited);
    assert_eq!(pref.color, Some([0, 0, 255, 255]));
    assert_eq!(pref.audio_file.as_deref(), Some("b.mp3"));
    assert_eq!(pref.show_at_secs, None);
    assert_eq!(pref.alert_text, None);
}

#[test]
fn unchanged_edit_gives_empty_preference() {
    let base = timer("color = [255, 0, 0, 255]");
    assert!(TimerPreference::from_diff(&base, &base.clone()).is_empty());
}

#[test]
fn explicit_none_round_trips() {
    let base = timer("icon_ability_id = 42\naudio = { file = \"a.mp3\" }\nalert_countdown_secs = 3.0");
    let mut edited = base.clone();
    edited.audio.file = None;
    edited.icon_ability_id = None;
    edited.alert_countdown_secs = None;
    let pref = TimerPreference::from_diff(&base, &edited);
    assert_eq!(pref.audio_file.as_deref(), Some(""));
    assert_eq!(pref.icon_ability_id, Some(0));
    assert_eq!(pref.alert_countdown_secs, Some(0.0));

    let pref: TimerPreference = toml::from_str(&toml::to_string(&pref).unwrap()).unwrap();
    let mut applied = base.clone();
    pref.apply_to(&mut applied);
    assert_eq!(applied.audio.file, None);
    assert_eq!(applied.icon_ability_id, None);
    assert_eq!(applied.alert_countdown_secs, None);
}

#[test]
fn apply_to_reproduces_the_edit() {
    let base = timer("show_at_secs = 20.0");
    let mut edited = base.clone();
    edited.show_at_secs = 5.0;
    edited.alert_text = Some("Move".into());
    edited.audio.countdown_start = 3;
    edited.audio.countdown_voice = Some("Bob".into());
    edited.display_targets = vec![crate::timers::TimerDisplayTarget::TimersB];
    edited.display_text = Some("Short".into());
    edited.alert_on = baras_types::AlertTrigger::OnExpire;
    edited.audio.offset = 4;
    edited.note = Some("mine".into());
    let pref = TimerPreference::from_diff(&base, &edited);
    let mut applied = base.clone();
    pref.apply_to(&mut applied);
    assert_eq!(applied, edited);
}

#[test]
fn reset_cosmetic_restores_base() {
    let base = timer("color = [255, 0, 0, 255]\nshow_at_secs = 20.0");
    let mut edited = base.clone();
    edited.color = [1, 2, 3, 255];
    edited.show_at_secs = 0.0;
    edited.enabled = false;
    edited.duration_secs = 30.0;
    reset_cosmetic(&mut edited, &base);
    assert_eq!(edited.color, base.color);
    assert_eq!(edited.show_at_secs, 20.0);
    assert!(edited.enabled);
    assert_eq!(edited.duration_secs, 30.0, "structure is not reset");
}

#[test]
fn look_prefers_preference_over_definition() {
    let mut prefs = TimerPreferences::new();
    let def = timer("color = [255, 0, 0, 255]\nshow_at_secs = 20.0\naudio = { file = \"a.mp3\" }")
        .to_timer_definition(1, "Area", "Boss", "boss");
    assert!(!prefs.look(&def).show_at_from_pref);
    assert_eq!(prefs.look(&def).audio_file.as_deref(), Some("a.mp3"));

    let key = TimerPreferences::key_for_definition(&def);
    prefs.set(
        key,
        TimerPreference {
            color: Some([0, 0, 255, 255]),
            show_at_secs: Some(5.0),
            audio_file: Some(String::new()),
            ..Default::default()
        },
    );
    let look = prefs.look(&def);
    assert_eq!(look.color, [0, 0, 255, 255]);
    assert_eq!(look.show_at_secs, 5.0);
    assert!(look.show_at_from_pref);
    assert_eq!(look.audio_file, None, "an explicit empty sound means no sound");
}

#[test]
fn cleared_display_text_round_trips() {
    let base = timer("display_text = \"Short\"");
    let mut edited = base.clone();
    edited.display_text = None;
    let pref = TimerPreference::from_diff(&base, &edited);
    assert_eq!(pref.display_text.as_deref(), Some(""));
    let mut applied = base.clone();
    pref.apply_to(&mut applied);
    assert_eq!(applied.display_text, None);
}

#[test]
fn display_text_compared_as_shown() {
    // a renamed copy showing what the built-in shows sets no preference
    let mut base = timer("display_text = \"T\"");
    base.name = "T 1st NiM".into();
    let mut edited = base.clone();
    edited.name = "T".into();
    edited.display_text = None;
    assert_eq!(TimerPreference::from_diff(&base, &edited).display_text, None);

    // a renamed copy showing other text keeps that text after the copy is gone
    edited.name = "Mine".into();
    let pref = TimerPreference::from_diff(&base, &edited);
    assert_eq!(pref.display_text.as_deref(), Some("Mine"));
    let mut applied = base.clone();
    pref.apply_to(&mut applied);
    assert_eq!(applied.display_text.as_deref(), Some("Mine"));
}

#[test]
fn look_carries_name_alert_on_and_audio_offset() {
    let mut prefs = TimerPreferences::new();
    let def = timer("display_text = \"Short\"\nalert_on = \"on_apply\"\naudio = { offset = 2 }")
        .to_timer_definition(1, "Area", "Boss", "boss");
    let look = prefs.look(&def);
    assert_eq!(look.name, "Short");
    assert_eq!(look.alert_on, baras_types::AlertTrigger::OnApply);
    assert_eq!(look.audio_offset, 2);

    let key = TimerPreferences::key_for_definition(&def);
    let pref = |text: &str| TimerPreference {
        display_text: Some(text.into()),
        alert_on: Some(baras_types::AlertTrigger::Countdown),
        audio_offset: Some(5),
        ..Default::default()
    };
    prefs.set(key.clone(), pref("Mine"));
    let look = prefs.look(&def);
    assert_eq!(look.name, "Mine");
    assert_eq!(look.alert_on, baras_types::AlertTrigger::Countdown);
    assert_eq!(look.audio_offset, 5);

    prefs.set(key, pref(""));
    assert_eq!(
        prefs.look(&def).name,
        "T",
        "a cleared display text shows the timer's own name"
    );
}

#[test]
fn focus_choice_is_a_preference() {
    let base = timer("");
    let mut edited = base.clone();
    edited.focus = baras_types::FocusMode::Never;
    let pref = TimerPreference::from_diff(&base, &edited);
    assert_eq!(pref.cosmetic_fields(), ["focus"]);
    let mut back = base.clone();
    pref.apply_to(&mut back);
    assert_eq!(back, edited);
    assert_eq!(structural_hash(&base), structural_hash(&edited));
    assert!(!toml::to_string(&base).unwrap().contains("focus"));
}
