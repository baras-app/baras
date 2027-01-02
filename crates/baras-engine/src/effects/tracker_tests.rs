mod conditions;

use crate::game_time::GameTime;
use chrono::Local;

use super::{DefinitionSet, EffectDefinition, EffectTracker};
use crate::cue::{Cue, CueKind};
use crate::dsl::{EffectSelector, EntityFilter, Trigger};
use crate::name::Name;
use crate::signal::{Party, Signal};
use baras_types::{AlertMoment, EffectAlert, RefreshAbility, TrackedPer};

impl EffectTracker {
    fn effects(&self) -> impl Iterator<Item = &super::ActiveEffect> {
        self.active_effects().map(|(_, effect)| effect)
    }

    fn only_id(&self) -> &str {
        let mut ids = self.active_effects().map(|(def, _)| def.id.as_str());
        let id = ids.next().unwrap();
        assert!(ids.next().is_none());
        id
    }

    fn handle_signal(&mut self, signal: &Signal, encounter: &crate::fight::Fight) {
        self.on_signal(signal, encounter);
    }

    /// Log lines read the moment they were written
    fn handle_batch(&mut self, signals: &[Signal], encounter: &crate::fight::Fight) {
        let now = signals.iter().map(Signal::timestamp).max().unwrap();
        self.handle_signals(signals, encounter, self.players.local_id, now);
    }
}

fn now() -> GameTime {
    GameTime::from_log(Local::now().naive_local())
}

fn make_effect(id: &str, name: &str, trigger: Trigger, duration_secs: Option<f32>) -> EffectDefinition {
    EffectDefinition {
        id: id.to_string(),
        name: name.to_string(),
        mirror_name: None,
        display_text: None,
        note: None,
        enabled: true,
        trigger,
        conditions: vec![],
        comes_from: vec![],
        ignore_effect_removed: false,
        refresh_abilities: vec![],
        is_aoe_refresh: false,
        aoe_refresh_immediate: false,
        is_refreshed_on_modify: false,
        single_instance_per_target: false,
        default_stacks: None,
        max_charges: None,
        duration_secs,
        is_duration_from_player: false,
        is_affected_by_alacrity: false,
        cooldown_ready_secs: 0.0,
        color: None,
        show_at_secs: 0.0,
        display_targets: vec![],
        icon_ability_id: None,
        show_icon: true,
        display_source: false,
        show_target: false,
        track_uptime: false,
        track_uptime_after_first: false,
        stack_priority: false,
        show_countdown: true,
        show_single_stack: false,
        disciplines: vec![],
        source_disciplines: vec![],
        target_disciplines: vec![],
        ignore_refreshes: false,
        retrigger_lockout_secs: None,
        tracked_per: TrackedPer::Both,
        persist_past_death: false,
        track_outside_combat: true,
        content: Default::default(),
        on_apply_trigger_timer: None,
        on_expire_trigger_timer: None,
        is_alert: false,
        alerts: vec![],
        audio: Default::default(),
        modifiers: vec![],
    }
}

fn make_tracker(defs: Vec<EffectDefinition>) -> EffectTracker {
    let mut def_set = DefinitionSet::new();
    def_set.add_definitions(defs, true);
    EffectTracker::new(def_set)
}

fn effect_applied_signal(effect_id: i64, timestamp: GameTime) -> Signal {
    Signal::EffectApplied {
        effect_id,
        effect_name: Name::default(),
        ability_id: 0,
        ability_name: Name::default(),
        source: Party::player(1),
        target: Party::player(2),
        timestamp,
        stacks: None,
    }
}

fn ability_activated_signal(ability_id: i64, timestamp: GameTime) -> Signal {
    Signal::AbilityActivated {
        ability_id,
        ability_name: Name::default(),
        source: Party::player(1),
        target: Party::player(2),
        timestamp,
    }
}

fn says(on: AlertMoment, text: &str) -> EffectAlert {
    EffectAlert {
        text: Some(text.to_string()),
        ..EffectAlert::new(on)
    }
}

/// Speaks without a file
fn plays(on: AlertMoment, file: Option<&str>) -> EffectAlert {
    EffectAlert {
        sound: Some(file.unwrap_or(baras_types::SPEAK_TEXT).to_string()),
        ..EffectAlert::new(on)
    }
}

fn shown(cues: &[Cue]) -> Vec<&str> {
    cues.iter()
        .filter_map(|cue| match &cue.kind {
            CueKind::Text(alert) => Some(alert.text.as_str()),
            _ => None,
        })
        .collect()
}

/// (speech, file) of each sound
fn heard(cues: &[Cue]) -> Vec<(&str, Option<&str>)> {
    cues.iter()
        .filter_map(|cue| match &cue.kind {
            CueKind::Sound { file } => Some((cue.speech.as_str(), file.as_deref())),
            _ => None,
        })
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// Instant Alert: EffectApplied trigger
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_instant_alert_effect_applied_fires_alert_no_active_effect() {
    let mut def = make_effect(
        "test_alert",
        "Test Alert",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    def.is_alert = true;
    def.alerts = vec![says(AlertMoment::Start, "Danger!")];

    let mut tracker = make_tracker(vec![def]);
    let ts = now();

    tracker.handle_signal(&effect_applied_signal(12345, ts), &idle());

    assert_eq!(shown(&tracker.take_cues()), ["Danger!"]);

    let active_count = tracker.effects().count();
    assert_eq!(active_count, 0, "Instant alert should not create active effect");
}

#[test]
fn test_instant_alert_no_text_when_alert_text_is_none() {
    let mut def = make_effect(
        "test_alert",
        "My Alert Name",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    def.is_alert = true;
    def.audio.enabled = true;
    def.alerts = vec![plays(AlertMoment::Start, Some("beep.mp3"))];

    let mut tracker = make_tracker(vec![def]);
    tracker.handle_signal(&effect_applied_signal(12345, now()), &idle());

    let cues = tracker.take_cues();
    assert!(
        shown(&cues).is_empty(),
        "No text overlay when the alert has only a sound"
    );
    assert_eq!(heard(&cues), [("My Alert Name", Some("beep.mp3"))]);
}

#[test]
fn test_instant_alert_carries_audio_config() {
    let mut def = make_effect(
        "test_alert",
        "Test Alert",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    def.is_alert = true;
    def.audio.enabled = true;
    def.alerts = vec![EffectAlert {
        sound: Some("warning.mp3".to_string()),
        ..says(AlertMoment::Start, "Watch out!")
    }];

    let mut tracker = make_tracker(vec![def]);
    tracker.handle_signal(&effect_applied_signal(12345, now()), &idle());

    let cues = tracker.take_cues();
    assert_eq!(shown(&cues), ["Watch out!"]);
    assert_eq!(heard(&cues), [("Watch out!", Some("warning.mp3"))]);
}

// ─────────────────────────────────────────────────────────────────────────────
// Instant Alert: AbilityCast trigger
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_instant_alert_ability_cast_fires_alert_no_active_effect() {
    let mut def = make_effect(
        "test_ability_alert",
        "Ability Alert",
        Trigger::AbilityCast {
            abilities: vec![crate::dsl::AbilitySelector::Id(99999)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    def.is_alert = true;
    def.alerts = vec![says(AlertMoment::Start, "Ability fired!")];

    let mut tracker = make_tracker(vec![def]);
    tracker.handle_signal(&ability_activated_signal(99999, now()), &idle());

    assert_eq!(shown(&tracker.take_cues()), ["Ability fired!"]);

    let active_count = tracker.effects().count();
    assert_eq!(active_count, 0, "Instant alert should not create active effect");
}

// ─────────────────────────────────────────────────────────────────────────────
// Non-instant (is_alert=false) — regression tests
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn a_trigger_checks_target_mitigation_and_position() {
    let fired = |trigger: &str| {
        let mut def = make_effect("alert", "Alert", toml::from_str(trigger).unwrap(), None);
        def.is_alert = true;
        def.alerts = vec![says(AlertMoment::Start, "!")];
        let mut tracker = make_tracker(vec![def]);
        tracker.handle_signal(&ability_activated_signal(7, now()), &idle());
        tracker.handle_signal(&damage_taken_signal(8, 1, 2, now()), &idle());
        !tracker.take_cues().is_empty()
    };
    let cast = |target| format!("type = 'ability_cast'\nabilities = [7]\ntarget = '{target}'");
    assert!(fired(&cast("any_player")));
    assert!(!fired(&cast("any_npc")));
    let hit = |result| format!("type = 'damage_taken'\nabilities = [8]\nmitigation = ['{result}']");
    assert!(fired(&hit("hit")));
    assert!(!fired(&hit("parry")));
    let nowhere = "position = [{ entity = 'target', axis = 'x', op = 'gt', value = 0.0 }]";
    assert!(!fired(&format!("{}\n{nowhere}", hit("hit"))));
}

#[test]
fn any_of_starts_on_whichever_comes_first() {
    let ts = now();
    let at = |ms| ts + chrono::Duration::milliseconds(ms);
    let started = |signals: &[Signal]| -> Vec<(GameTime, u8)> {
        let trigger = "type = 'any_of'
            conditions = [
              { type = 'stacks_changed', effects = [9], direction = 'increased', source = 'local_player' },
              { type = 'ability_cast', abilities = [7], source = 'local_player' },
              { type = 'damage_taken', abilities = [8], source = 'local_player' },
            ]";
        let mut def = make_effect("lockout", "Lockout", toml::from_str(trigger).unwrap(), Some(8.0));
        def.display_targets = vec![baras_types::DisplayTarget::Cooldowns];
        def.tracked_per = TrackedPer::Source;
        def.ignore_refreshes = true;
        let mut tracker = make_tracker(vec![def]);
        tracker.players.local_id = Some(1);
        for signal in signals {
            tracker.handle_batch(std::slice::from_ref(signal), &idle());
        }
        tracker.effects().map(|e| (e.last_refreshed_at, e.stacks)).collect()
    };
    let cast = ability_activated_signal_with_source(7, 1, 0, ts);
    let hit = damage_taken_signal(8, 1, 2, at(400));
    let gained = |player| [1, 3].map(|n: u8| stacks_changed_signal(9, player, player, n, at(n.into())));

    let by_cast = started(&[cast, hit.clone()]);
    assert_eq!(by_cast[0].0, ts);
    let [one, three] = gained(1);
    // The stacks of the game effect are not those of the lockout
    assert_eq!(started(&[one, three, hit.clone()]), [(at(3), by_cast[0].1)]);
    assert_eq!(started(&[hit])[0].0, at(400));
    assert!(started(&gained(2)).is_empty());
}

#[test]
fn test_non_instant_effect_creates_active_effect() {
    let def = make_effect(
        "normal_effect",
        "Normal Effect",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(15.0),
    );

    let mut tracker = make_tracker(vec![def]);
    tracker.handle_signal(&effect_applied_signal(12345, now()), &idle());

    let active_count = tracker.effects().count();
    assert_eq!(active_count, 1, "Normal effect should create an active effect");

    assert!(tracker.take_cues().is_empty(), "No alert expected without alerts");
}

// ─────────────────────────────────────────────────────────────────────────────
// OnApply alert fix for AbilityCast triggers
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_on_apply_alert_fires_for_ability_cast_trigger() {
    let mut def = make_effect(
        "proc_with_alert",
        "Proc Alert",
        Trigger::AbilityCast {
            abilities: vec![crate::dsl::AbilitySelector::Id(99999)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(10.0),
    );
    def.alerts = vec![says(AlertMoment::Start, "Proc activated!")];

    let mut tracker = make_tracker(vec![def]);
    tracker.handle_signal(&ability_activated_signal(99999, now()), &idle());

    let active_count = tracker.effects().count();
    assert_eq!(active_count, 1, "Should create active effect");

    assert_eq!(shown(&tracker.take_cues()), ["Proc activated!"]);
}

fn voiced_effect(name: &str, duration_secs: f32, offset: u8, file: Option<&str>) -> EffectDefinition {
    let mut def = make_effect(
        "voiced",
        name,
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(duration_secs),
    );
    def.audio.enabled = true;
    def.alerts = vec![match offset {
        0 => plays(AlertMoment::End, file),
        _ => EffectAlert {
            secs: Some(f32::from(offset)),
            ..plays(AlertMoment::Countdown, file)
        },
    }];
    def
}

#[test]
fn test_effect_offset_without_file_speaks_the_name() {
    let def = voiced_effect("Kolto Residue", 10.0, 3, None);
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    tracker.handle_signal(&effect_applied_signal(12345, ts), &idle());

    tracker.tick_at(ts + chrono::Duration::seconds(6));
    assert!(
        tracker.take_cues().is_empty(),
        "remaining 4s is still outside a 3s offset"
    );

    tracker.tick_at(ts + chrono::Duration::milliseconds(7500));
    let due = tracker.take_cues();
    assert!(shown(&due).is_empty());
    assert_eq!(heard(&due), [("Kolto Residue", None)]);
    tracker.tick_at(ts + chrono::Duration::milliseconds(7600));
    assert!(tracker.take_cues().is_empty(), "the offset cue plays once");
}

#[test]
fn test_effect_expiration_without_file_speaks_the_name() {
    let def = voiced_effect("Static Barrier", 10.0, 0, None);
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    tracker.handle_signal(&effect_applied_signal(12345, ts), &idle());
    assert!(tracker.take_cues().is_empty());

    tracker.tick_at(ts + chrono::Duration::seconds(10));
    let cues = tracker.take_cues();
    assert!(shown(&cues).is_empty());
    assert_eq!(heard(&cues), [("Static Barrier", None)]);

    tracker.tick_at(ts + chrono::Duration::seconds(11));
    assert!(tracker.take_cues().is_empty(), "expiration audio plays once");
}

#[test]
fn test_effects_from_an_old_log_are_dropped_quietly() {
    let untimed = |effect: u64| Trigger::EffectApplied {
        effects: vec![EffectSelector::Id(effect)],
        source: EntityFilter::Any,
        target: EntityFilter::Any,
        position: vec![],
    };
    let last_line = now() - chrono::Duration::hours(2);
    let open = |age_mins: i64| {
        let mut tracker = make_tracker(vec![
            voiced_effect("Static Barrier", 10.0, 0, None),
            EffectDefinition {
                trigger: untimed(777),
                ..voiced_effect("Long Cooldown", 600.0, 0, None)
            },
            make_effect("guard", "Guard", untimed(888), None),
        ]);
        tracker.set_opened_at(last_line, chrono::Duration::minutes(age_mins));
        for id in [12345, 777, 888] {
            tracker.handle_signal(&effect_applied_signal(id, last_line), &idle());
        }
        tracker.tick_at(last_line + chrono::Duration::minutes(age_mins));
        tracker
    };

    // Reopened within the session: the 10s effect is gone, Guard stays
    let mut tracker = open(4);
    assert_eq!(tracker.effects().count(), 2);
    let now = last_line + chrono::Duration::minutes(4);
    let left = tracker.effects().find_map(|e| e.remaining_secs(now)).unwrap();
    assert!((359.0..=360.0).contains(&left), "4 of 10 minutes are gone, got {left}");
    assert!(tracker.take_cues().is_empty(), "no expiration audio for a stale effect");

    // Session timed out: effects with no duration go too
    let tracker = open(21);
    assert_eq!(tracker.effects().count(), 0);
}

#[test]
fn test_effect_offset_keeps_a_configured_file() {
    let def = voiced_effect("Beep", 10.0, 2, Some("sounds/Alert.mp3"));
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    tracker.handle_signal(&effect_applied_signal(12345, ts), &idle());

    tracker.tick_at(ts + chrono::Duration::seconds(8));
    let due = tracker.take_cues();
    assert!(shown(&due).is_empty());
    assert_eq!(heard(&due), [("Beep", Some("sounds/Alert.mp3"))]);
}

#[test]
fn test_disabled_effect_audio_stays_silent() {
    let mut def = voiced_effect("Silent", 10.0, 3, None);
    def.audio.enabled = false;
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    tracker.handle_signal(&effect_applied_signal(12345, ts), &idle());

    tracker.tick_at(ts + chrono::Duration::seconds(8));
    assert!(tracker.take_cues().is_empty());
    tracker.tick_at(ts + chrono::Duration::seconds(10));
    assert!(tracker.take_cues().is_empty());
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper: build signals with explicit source/target IDs
// ─────────────────────────────────────────────────────────────────────────────

fn effect_applied_signal_with_source(effect_id: i64, source_id: i64, target_id: i64, timestamp: GameTime) -> Signal {
    Signal::EffectApplied {
        effect_id,
        effect_name: Name::default(),
        ability_id: 0,
        ability_name: Name::default(),
        source: Party::player(source_id),
        target: Party::player(target_id),
        timestamp,
        stacks: None,
    }
}

fn effect_removed_signal_with_source(effect_id: i64, source_id: i64, target_id: i64, timestamp: GameTime) -> Signal {
    Signal::EffectRemoved {
        effect_id,
        effect_name: Name::default(),
        ability_id: 0,
        ability_name: Name::default(),
        source: Party::player(source_id),
        target: Party::player(target_id),
        timestamp,
    }
}

fn ability_activated_signal_with_source(
    ability_id: i64,
    source_id: i64,
    target_id: i64,
    timestamp: GameTime,
) -> Signal {
    Signal::AbilityActivated {
        ability_id,
        ability_name: Name::default(),
        source: Party::player(source_id),
        target: Party::player(target_id),
        timestamp,
    }
}

fn stacks_changed_signal(effect_id: i64, source_id: i64, target_id: i64, stacks: u8, timestamp: GameTime) -> Signal {
    Signal::EffectStacksChanged {
        effect_id,
        effect_name: Name::default(),
        ability_id: 0,
        ability_name: Name::default(),
        source: Party::player(source_id),
        target: Party::player(target_id),
        timestamp,
        stacks,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Bug 1: Phantom _others effects from same-class refresh
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_kolto_shell_others_does_not_create_phantom_when_local_active() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let mut kolto_shell = make_effect(
        "kolto_shell",
        "Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell.default_stacks = Some(7);
    kolto_shell.single_instance_per_target = true;
    kolto_shell.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut kolto_shell_others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell_others.single_instance_per_target = true;

    let mut tracker = make_tracker(vec![kolto_shell, kolto_shell_others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Should have 1 effect after local player applies"
    );

    // Another player of the same class recasts on the same target: a refresh in game
    let ts2 = ts + chrono::Duration::seconds(5);
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_player_id, target_id, ts2),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Should still have 1 effect — no phantom _others created"
    );

    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell");
    assert_eq!(effect.source_entity_id, local_player_id);
}

#[test]
fn test_kolto_shell_others_creates_normally_when_no_local_active() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let mut kolto_shell = make_effect(
        "kolto_shell",
        "Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell.single_instance_per_target = true;

    let mut kolto_shell_others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell_others.single_instance_per_target = true;

    let mut tracker = make_tracker(vec![kolto_shell, kolto_shell_others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Should create kolto_shell_others when no local shell active"
    );
    assert_eq!(tracker.only_id(), "kolto_shell_others");
}

// ─────────────────────────────────────────────────────────────────────────────
// Bug 2: Refresh abilities resurrecting removed effects
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_refresh_does_not_resurrect_removed_effect() {
    let effect_id: u64 = 814832605462528;
    let local_player_id: i64 = 1;
    let target_id: i64 = 2;

    let mut kolto_probe = make_effect(
        "kolto_probe",
        "Kolto Probe",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(21.0),
    );
    kolto_probe.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_probe.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut tracker = make_tracker(vec![kolto_probe]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );
    assert_eq!(tracker.effects().count(), 1, "Effect should be active");

    let ts_remove = ts + chrono::Duration::seconds(22);
    tracker.handle_signal(
        &effect_removed_signal_with_source(effect_id as i64, local_player_id, target_id, ts_remove),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert!(effect.is_removed(), "Effect should be marked as removed");

    let ts_recast = ts_remove + chrono::Duration::milliseconds(500);
    tracker.handle_signal(
        &ability_activated_signal_with_source(effect_id as i64, local_player_id, target_id, ts_recast),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert!(
        effect.is_removed(),
        "Removed effect should NOT be resurrected by refresh ability"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Bug 3: Charges from another player updating local effect
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_charges_from_other_player_do_not_update_local_effect() {
    let effect_id: u64 = 814832605462528;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let kolto_probe = make_effect(
        "kolto_probe",
        "Kolto Probe",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(21.0),
    );

    let mut tracker = make_tracker(vec![kolto_probe]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );
    let ts2 = ts + chrono::Duration::seconds(1);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, local_player_id, target_id, 2, ts2),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert_eq!(effect.stacks, 2, "Should have 2 stacks from local player");

    let ts3 = ts + chrono::Duration::seconds(3);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, other_player_id, target_id, 4, ts3),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert_eq!(
        effect.stacks, 2,
        "Charges from other player should NOT update local effect"
    );
}

#[test]
fn test_charges_from_local_player_do_update_local_effect() {
    let effect_id: u64 = 814832605462528;
    let local_player_id: i64 = 1;
    let target_id: i64 = 2;

    let kolto_probe = make_effect(
        "kolto_probe",
        "Kolto Probe",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(21.0),
    );

    let mut tracker = make_tracker(vec![kolto_probe]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );

    let ts2 = ts + chrono::Duration::seconds(1);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, local_player_id, target_id, 2, ts2),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert_eq!(effect.stacks, 2, "Charges from local player should update normally");
}

// ─────────────────────────────────────────────────────────────────────────────
// Source-agnostic refresh: other players' effects refresh via AbilityActivated
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_kolto_shell_others_refreshes_via_ability_activated() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let mut kolto_shell = make_effect(
        "kolto_shell",
        "Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell.single_instance_per_target = true;

    let mut kolto_shell_others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell_others.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell_others.single_instance_per_target = true;
    kolto_shell_others.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut tracker = make_tracker(vec![kolto_shell, kolto_shell_others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(tracker.effects().count(), 1);
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell_others");
    let original_expires = effect.ends_at;

    let ts2 = ts + chrono::Duration::seconds(60);
    tracker.handle_signal(
        &ability_activated_signal_with_source(effect_id as i64, other_player_id, target_id, ts2),
        &idle(),
    );

    assert_eq!(tracker.effects().count(), 1);
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell_others");
    assert!(
        effect.ends_at > original_expires,
        "Timer should be refreshed — ends_at should be later than original"
    );
    assert_eq!(
        effect.last_refreshed_at, ts2,
        "last_refreshed_at should match the recast timestamp"
    );
}

#[test]
fn test_single_instance_activation_does_not_late_register() {
    // A cast with no tracked instance may be refreshing one whose apply predates the log (caster unknown).
    // No instance is fabricated; only the target is registered for raid frames.
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let mut kolto_shell_others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell_others.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell_others.single_instance_per_target = true;
    kolto_shell_others.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut tracker = make_tracker(vec![kolto_shell_others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &ability_activated_signal_with_source(effect_id as i64, other_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        0,
        "Activation alone must not fabricate a single-instance effect"
    );
    let targets = tracker.take_new_targets();
    assert!(
        targets.iter().any(|t| t.id == target_id),
        "Target should still be registered for raid frames"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Single-instance buffs: imperfect information (zoned in after apply)
// ─────────────────────────────────────────────────────────────────────────────

fn make_single_instance_pair(effect_id: u64) -> (EffectDefinition, EffectDefinition) {
    let mut local = make_effect(
        "kolto_shell",
        "Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    local.display_targets = vec![super::DisplayTarget::RaidFrames];
    local.default_stacks = Some(7);
    local.single_instance_per_target = true;
    local.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    others.display_targets = vec![super::DisplayTarget::RaidFrames];
    others.single_instance_per_target = true;
    others.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    (local, others)
}

#[test]
fn test_single_instance_local_apply_refreshes_others_instance() {
    // Another player's instance is active and the local player applies: it refreshes, the original caster keeps credit.
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_player_id, target_id, ts),
        &idle(),
    );
    let original_expires = tracker.effects().next().unwrap().ends_at;

    let ts2 = ts + chrono::Duration::seconds(5);
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts2),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Local apply over other's instance must refresh, not duplicate"
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell_others");
    assert_eq!(effect.source_entity_id, other_player_id, "Original caster keeps credit");
    assert!(effect.ends_at > original_expires, "Timer should refresh");
}

#[test]
fn test_single_instance_refreshes_the_live_instance_beside_an_ended_one() {
    let effect_id: u64 = 985226842996736;
    let (first, second, third, target_id): (i64, i64, i64, i64) = (97, 98, 99, 2);

    // The map's order is random: once could pass by luck
    for _ in 0..20 {
        let (local, others) = make_single_instance_pair(effect_id);
        let mut tracker = make_tracker(vec![local, others]);
        tracker.set_player_context(1, 0);

        let ts = now();
        let applied = |source, secs| {
            let at = ts + chrono::Duration::seconds(secs);
            effect_applied_signal_with_source(effect_id as i64, source, target_id, at)
        };
        let removed =
            effect_removed_signal_with_source(effect_id as i64, first, target_id, ts + chrono::Duration::seconds(5));
        for signal in [applied(first, 0), removed, applied(second, 5), applied(third, 6)] {
            tracker.handle_signal(&signal, &idle());
        }

        let live: Vec<_> = tracker.effects().filter(|e| !e.is_removed()).collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].source_entity_id, second);
    }
}

#[test]
fn test_single_instance_local_activation_registers_target_without_instance() {
    // Cast on a target with no tracked instance (applied before we zoned in): no instance, but
    // registered for raid frames.
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let target_id: i64 = 2;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &ability_activated_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        0,
        "No instance without ApplyEffect/ModifyCharges — credit is unknown"
    );
    let targets = tracker.take_new_targets();
    assert!(
        targets.iter().any(|t| t.id == target_id),
        "Target should be registered for raid frames"
    );
}

#[test]
fn test_non_raid_frame_effect_does_not_register_target() {
    let local_player_id: i64 = 1;

    let mut stim = make_effect(
        "stim",
        "Stim",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(4256329770205184)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    stim.display_targets = vec![super::DisplayTarget::Cooldowns];

    let mut hot = make_effect(
        "hot",
        "HOT",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(814832605462528)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(21.0),
    );
    hot.display_targets = vec![super::DisplayTarget::RaidFrames];

    let mut tracker = make_tracker(vec![stim, hot]);
    tracker.set_player_context(local_player_id, 0);

    tracker.handle_signal(
        &effect_applied_signal_with_source(4256329770205184, local_player_id, local_player_id, now()),
        &idle(),
    );
    assert_eq!(tracker.effects().count(), 1, "Stim is still tracked");
    assert!(
        tracker.take_new_targets().is_empty(),
        "Non-raid-frame effects must not register their target"
    );

    tracker.handle_signal(
        &effect_applied_signal_with_source(814832605462528, local_player_id, local_player_id, now()),
        &idle(),
    );
    assert!(
        tracker.take_new_targets().iter().any(|t| t.id == local_player_id),
        "Raid-frame effects register their target"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// PvP: only classified teammates may register to raid frames
// ─────────────────────────────────────────────────────────────────────────────

fn warzone_encounter() -> crate::fight::Fight {
    let mut enc = crate::fight::Fight::new(1);
    enc.ident.area_id = Some(137438988866);
    enc
}

#[test]
fn test_pvp_other_source_registers_only_classified_teammates() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_healer_id: i64 = 50;
    let target_id: i64 = 51;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);
    let mut enc = warzone_encounter();

    // Another player's shell on an unclassified target: tracked, but no raid-frame slot via the fresh apply...
    let ts = now();
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_healer_id, target_id, ts),
        &enc,
    );
    tracker.handle_signal(
        &effect_applied_signal_with_source(
            effect_id as i64,
            other_healer_id,
            target_id,
            ts + chrono::Duration::seconds(5),
        ),
        &enc,
    );
    tracker.handle_signal(
        &ability_activated_signal_with_source(
            effect_id as i64,
            other_healer_id,
            target_id,
            ts + chrono::Duration::seconds(10),
        ),
        &enc,
    );
    assert!(
        tracker.take_new_targets().is_empty(),
        "A cast with no known-friendly endpoint must not register in PvP"
    );

    // Once the source is classified as a teammate, their next recast proves the target friendly too.
    enc.pvp
        .factions
        .observe_pair(other_healer_id, local_player_id, false, local_player_id);
    tracker.handle_signal(
        &ability_activated_signal_with_source(
            effect_id as i64,
            other_healer_id,
            target_id,
            ts + chrono::Duration::seconds(15),
        ),
        &enc,
    );
    assert!(
        tracker.take_new_targets().iter().any(|t| t.id == target_id),
        "A friendly healer's cast registers its (still unclassified) target"
    );
}

#[test]
fn test_pvp_local_source_registers_unclassified_target() {
    // Local beneficial casts only land on teammates, so they register before faction classification.
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let target_id: i64 = 2;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);
    let enc = warzone_encounter();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, now()),
        &enc,
    );
    assert!(
        tracker.take_new_targets().iter().any(|t| t.id == target_id),
        "Local casts register their target without classification"
    );
}

#[test]
fn test_single_instance_charges_create_missing_instance() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, other_player_id, target_id, 6, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "ModifyCharges should create the missing instance"
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell_others");
    assert_eq!(effect.source_entity_id, other_player_id);
    assert_ne!(Some(effect.source_entity_id), Some(local_player_id));
    assert_eq!(effect.stacks, 6, "Stacks come from the event");
    assert!(
        effect.ends_at > Some(ts + chrono::Duration::seconds(179)),
        "Starts a full duration (real remaining time is unknown)"
    );

    let mut tracker = {
        let (local, others) = make_single_instance_pair(effect_id);
        make_tracker(vec![local, others])
    };
    tracker.set_player_context(local_player_id, 0);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, local_player_id, target_id, 5, ts),
        &idle(),
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell");
    assert_eq!(effect.source_entity_id, local_player_id);
    assert_eq!(effect.stacks, 5);
}

#[test]
fn test_single_instance_merged_charges_update() {
    // Merged instance is keyed under the local source; the other player's ModifyCharges must still update stacks.
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let other_player_id: i64 = 99;
    let target_id: i64 = 2;

    let (local, others) = make_single_instance_pair(effect_id);
    let mut tracker = make_tracker(vec![local, others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );
    let ts2 = ts + chrono::Duration::seconds(5);
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, other_player_id, target_id, ts2),
        &idle(),
    );
    assert_eq!(tracker.effects().count(), 1, "Merged into one instance");

    let ts3 = ts + chrono::Duration::seconds(10);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, other_player_id, target_id, 5, ts3),
        &idle(),
    );

    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell");
    assert_eq!(
        effect.stacks, 5,
        "Charges from the other source must reach the merged instance"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Modifier refill_duration must work without is_refreshed_on_modify
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_charges_modifier_refills_duration_without_refresh_on_modify() {
    // Tactical Advantage style: refills only when charges increase, via a SelfStacksChanged(Increased) modifier.
    let effect_id: u64 = 12345;
    let local_player_id: i64 = 1;

    let mut def = make_effect(
        "tactical_advantage",
        "Tactical Advantage",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::LocalPlayer,
            position: vec![],
        },
        Some(10.0),
    );
    def.modifiers = vec![baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::SelfStacksChanged {
            direction: Some(baras_types::StackDirection::Increased),
        }),
        adjust_duration_secs: 0.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: true,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    }];

    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();
    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, local_player_id, ts),
        &idle(),
    );
    let original_expires = tracker.effects().next().unwrap().ends_at;

    let ts2 = ts + chrono::Duration::seconds(4);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, local_player_id, local_player_id, 2, ts2),
        &idle(),
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(effect.stacks, 2);
    assert!(
        effect.ends_at > original_expires,
        "refill_duration modifier should extend ends_at on charge increase"
    );
    let refilled_expires = effect.ends_at;

    let ts3 = ts + chrono::Duration::seconds(6);
    tracker.handle_signal(
        &stacks_changed_signal(effect_id as i64, local_player_id, local_player_id, 1, ts3),
        &idle(),
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(effect.stacks, 1);
    assert_eq!(
        effect.ends_at, refilled_expires,
        "charge decrease should not refill duration"
    );
}

#[test]
fn test_local_player_cast_does_not_create_phantom_others_via_refresh() {
    let effect_id: u64 = 985226842996736;
    let local_player_id: i64 = 1;
    let target_id: i64 = 2;

    let mut kolto_shell = make_effect(
        "kolto_shell",
        "Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut kolto_shell_others = make_effect(
        "kolto_shell_others",
        "Other's Kolto Shell",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::OtherPlayers,
            target: EntityFilter::AnyPlayer,
            position: vec![],
        },
        Some(180.0),
    );
    kolto_shell_others.display_targets = vec![super::DisplayTarget::RaidFrames];
    kolto_shell_others.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(effect_id))];

    let mut tracker = make_tracker(vec![kolto_shell, kolto_shell_others]);
    tracker.set_player_context(local_player_id, 0);

    let ts = now();

    tracker.handle_signal(
        &effect_applied_signal_with_source(effect_id as i64, local_player_id, target_id, ts),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Should have exactly 1 effect (kolto_shell)"
    );
    assert_eq!(tracker.only_id(), "kolto_shell");

    let ts2 = ts + chrono::Duration::seconds(30);
    tracker.handle_signal(
        &ability_activated_signal_with_source(effect_id as i64, local_player_id, target_id, ts2),
        &idle(),
    );

    assert_eq!(
        tracker.effects().count(),
        1,
        "Should still have exactly 1 effect — no phantom kolto_shell_others"
    );
    let effect = tracker.effects().next().unwrap();
    assert_eq!(tracker.only_id(), "kolto_shell");
    assert_eq!(effect.last_refreshed_at, ts2, "kolto_shell should be refreshed");
}

// ─────────────────────────────────────────────────────────────────────────
// ResourceSpent modifier + cancel
// ─────────────────────────────────────────────────────────────────────────

fn resource_spent_signal(source_id: i64, amount: f32, timestamp: GameTime) -> Signal {
    Signal::ResourceSpent {
        source: Party::player(source_id),
        amount,
        timestamp,
    }
}

fn spend_modifier_def(modifier: baras_types::EffectModifier) -> (u64, i64, EffectTracker) {
    let effect_id: u64 = 4242;
    let local_player_id: i64 = 1;
    let mut def = make_effect(
        "spend_defensive",
        "Spend Defensive",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(effect_id)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::LocalPlayer,
            position: vec![],
        },
        Some(10.0),
    );
    def.modifiers = vec![modifier];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(local_player_id, 0);
    (effect_id, local_player_id, tracker)
}

#[test]
fn test_resource_spent_modifier_scales_by_amount() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::ResourceSpent { per_amount: 10.0 }),
        adjust_duration_secs: 1.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    });

    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    // 44 spent at 1s/10 → +4.4s
    let ts2 = ts + chrono::Duration::seconds(1);
    tracker.handle_batch(&[resource_spent_signal(player, 44.0, ts2)], &idle());
    let extended = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((extended - original).num_milliseconds(), 4400);

    tracker.handle_batch(&[resource_spent_signal(99, 100.0, ts2)], &idle());
    assert_eq!(tracker.effects().next().unwrap().ends_at.unwrap(), extended);
}

#[test]
fn test_resource_spent_modifier_cancels_effect() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::ResourceSpent { per_amount: 0.0 }),
        adjust_duration_secs: 0.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: true,
        conditions: vec![],
    });

    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    assert!(!tracker.effects().next().unwrap().is_removed());

    tracker.handle_batch(
        &[resource_spent_signal(player, 5.0, ts + chrono::Duration::seconds(1))],
        &idle(),
    );
    assert!(
        tracker.effects().next().unwrap().is_removed(),
        "cancel modifier should mark the effect removed"
    );
}

#[test]
fn test_killing_blow_modifier_extends_effect() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::KillingBlow),
        adjust_duration_secs: 3.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    });
    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    let death = |killer_id: i64, t| Signal::EntityDeath {
        entity: Party::npc(500, 123).named("Add"),
        killer_id: Some(killer_id),
        timestamp: t,
    };
    tracker.handle_batch(&[death(99, ts + chrono::Duration::seconds(1))], &idle());
    assert_eq!(tracker.effects().next().unwrap().ends_at.unwrap(), original);
    tracker.handle_batch(&[death(player, ts + chrono::Duration::seconds(2))], &idle());
    let extended = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((extended - original).num_milliseconds(), 3000);
}

#[test]
fn test_any_of_modifier_shares_icd_across_trigger_kinds() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::AnyOf {
            conditions: vec![
                baras_types::Trigger::ResourceSpent { per_amount: 0.0 },
                baras_types::Trigger::KillingBlow,
            ],
        }),
        adjust_duration_secs: 2.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: Some(5.0),
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    });
    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    tracker.handle_batch(
        &[resource_spent_signal(player, 5.0, ts + chrono::Duration::seconds(1))],
        &idle(),
    );
    let after_spend = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((after_spend - original).num_milliseconds(), 2000);

    // Killing blow 1s later is blocked by the ICD shared with the spend
    let death = Signal::EntityDeath {
        entity: Party::npc(500, 123).named("Add"),
        killer_id: Some(player),
        timestamp: ts + chrono::Duration::seconds(2),
    };
    tracker.handle_batch(&[death], &idle());
    assert_eq!(tracker.effects().next().unwrap().ends_at.unwrap(), after_spend);

    let death = Signal::EntityDeath {
        entity: Party::npc(501, 123).named("Add"),
        killer_id: Some(player),
        timestamp: ts + chrono::Duration::seconds(7),
    };
    tracker.handle_batch(&[death], &idle());
    let after_kill = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((after_kill - after_spend).num_milliseconds(), 2000);
}

#[test]
fn test_icd_from_application_gates_first_proc() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::ResourceSpent { per_amount: 0.0 }),
        adjust_duration_secs: 2.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: Some(3.0),
        icd_from_application: true,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    });
    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    tracker.handle_batch(
        &[resource_spent_signal(player, 5.0, ts + chrono::Duration::seconds(1))],
        &idle(),
    );
    assert_eq!(tracker.effects().next().unwrap().ends_at.unwrap(), original);

    tracker.handle_batch(
        &[resource_spent_signal(player, 5.0, ts + chrono::Duration::seconds(3))],
        &idle(),
    );
    let extended = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((extended - original).num_milliseconds(), 2000);
}

#[test]
fn test_modifier_revives_interpolation_expired_effect() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::ResourceSpent { per_amount: 0.0 }),
        adjust_duration_secs: 5.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![],
    });
    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    tracker.active_effects_mut().next().unwrap().mark_timer_expired();

    tracker.handle_batch(
        &[resource_spent_signal(player, 5.0, ts + chrono::Duration::seconds(8))],
        &idle(),
    );
    let e = tracker.effects().next().unwrap();
    assert!(
        !e.is_timer_expired(),
        "modifier should revive an interpolation-expired effect"
    );
    assert_eq!((e.ends_at.unwrap() - original).num_milliseconds(), 5000);

    tracker.active_effects_mut().next().unwrap().mark_timer_expired();
    let late = tracker.effects().next().unwrap().ends_at.unwrap() + chrono::Duration::seconds(1);
    tracker.handle_batch(&[resource_spent_signal(player, 5.0, late)], &idle());
    assert!(tracker.effects().next().unwrap().is_timer_expired());
}

#[test]
fn test_icd_affected_by_alacrity_shortens_cooldown() {
    let (effect_id, player, mut tracker) = spend_modifier_def(baras_types::EffectModifier {
        trigger: Some(baras_types::Trigger::ResourceSpent { per_amount: 0.0 }),
        adjust_duration_secs: 1.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: Some(10.0),
        icd_from_application: true,
        icd_affected_by_alacrity: true,
        max_duration_secs: Some(60.0),
        cancel: false,
        conditions: vec![],
    });
    tracker.set_alacrity(25.0);
    let ts = now();
    tracker.handle_batch(
        &[effect_applied_signal_with_source(effect_id as i64, player, player, ts)],
        &idle(),
    );
    let original = tracker.effects().next().unwrap().ends_at.unwrap();

    tracker.handle_batch(
        &[resource_spent_signal(player, 1.0, ts + chrono::Duration::seconds(7))],
        &idle(),
    );
    assert_eq!(tracker.effects().next().unwrap().ends_at.unwrap(), original);

    tracker.handle_batch(
        &[resource_spent_signal(player, 1.0, ts + chrono::Duration::seconds(8))],
        &idle(),
    );
    let extended = tracker.effects().next().unwrap().ends_at.unwrap();
    assert_eq!((extended - original).num_milliseconds(), 1000);
}

// ─────────────────────────────────────────────────────────────────────────────
// Area change handling
// ─────────────────────────────────────────────────────────────────────────────

fn area_entered_signal(area_id: i64, timestamp: GameTime) -> Signal {
    Signal::AreaEntered {
        area_id,
        area_name: String::new(),
        difficulty_id: None,
        difficulty_name: String::new(),
        timestamp,
    }
}

/// Instanced areas log AreaEntered twice (plain, then difficulty-qualified) with the effect restatement
/// in between; the duplicate must not wipe the restated effects.
#[test]
fn test_duplicate_area_entered_keeps_restated_effects() {
    let def = make_effect(
        "stim",
        "Stim",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(999)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        None,
    );
    let mut tracker = make_tracker(vec![def]);
    let ts = now();

    tracker.handle_signal(&effect_applied_signal(999, ts), &idle());
    assert_eq!(tracker.effects().filter(|e| !e.is_removed()).count(), 1);

    tracker.handle_signal(
        &area_entered_signal(100, ts + chrono::Duration::milliseconds(10)),
        &idle(),
    );
    tracker.handle_signal(
        &effect_applied_signal(999, ts + chrono::Duration::milliseconds(30)),
        &idle(),
    );
    tracker.handle_signal(
        &area_entered_signal(100, ts + chrono::Duration::milliseconds(50)),
        &idle(),
    );

    assert_eq!(
        tracker.effects().filter(|e| !e.is_removed()).count(),
        1,
        "duplicate AreaEntered for the same area must not wipe restated effects"
    );

    tracker.handle_signal(&area_entered_signal(200, ts + chrono::Duration::seconds(5)), &idle());
    assert_eq!(
        tracker.effects().filter(|e| !e.is_removed()).count(),
        0,
        "entering a different area must clear active effects"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Deferred DOT refresh: target snapshot
// ═══════════════════════════════════════════════════════════════════════════

fn target_changed_signal(source_id: i64, target_id: i64, timestamp: GameTime) -> Signal {
    Signal::TargetChanged {
        source: Party::player(source_id),
        target: Party::npc(target_id, 0),
        timestamp,
    }
}

fn damage_taken_signal(ability_id: i64, source_id: i64, target_id: i64, timestamp: GameTime) -> Signal {
    Signal::DamageTaken {
        ability_id,
        ability_name: Name::default(),
        source: Party::player(source_id),
        target: Party::npc(target_id, 0),
        timestamp,
        absorbed: 0,
        defense_type_id: 0,
        is_crit: false,
    }
}

fn dot_tracker_with_two_targets(scorch: u64, local: i64, dummy_a: i64, dummy_b: i64, ts: GameTime) -> EffectTracker {
    let mut def = make_effect(
        "scorch",
        "Scorch",
        Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(scorch)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(30.0),
    );
    def.display_targets = vec![super::DisplayTarget::DotTracker];
    def.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(scorch))];

    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(local, 0);
    tracker.handle_signal(
        &effect_applied_signal_with_source(scorch as i64, local, dummy_a, ts),
        &idle(),
    );
    tracker.handle_signal(
        &effect_applied_signal_with_source(scorch as i64, local, dummy_b, ts + chrono::Duration::seconds(3)),
        &idle(),
    );
    assert_eq!(tracker.effects().count(), 2);
    tracker
}

fn ends_at(tracker: &EffectTracker, target_id: i64) -> GameTime {
    tracker
        .effects()
        .find(|e| e.target_entity_id == target_id)
        .and_then(|e| e.ends_at)
        .expect("effect with expiry")
}

#[test]
fn test_deferred_dot_refresh_ignores_bystander_tick() {
    // Multi-dummy Scorch log: the first damage after a refresh cast is usually another target's tick.
    let (scorch, local, a, b) = (3384812186370048u64, 1i64, 10i64, 20i64);
    let ts = now();
    let mut tracker = dot_tracker_with_two_targets(scorch, local, a, b, ts);
    let b_expiry = ends_at(&tracker, b);

    let s = |secs_x10: i64| ts + chrono::Duration::milliseconds(secs_x10 * 100);
    tracker.handle_signal(&target_changed_signal(local, a, s(100)), &idle());
    tracker.handle_signal(
        &ability_activated_signal_with_source(scorch as i64, local, local, s(110)),
        &idle(),
    );
    tracker.handle_signal(&damage_taken_signal(scorch as i64, local, b, s(113)), &idle());
    assert_eq!(
        ends_at(&tracker, b),
        b_expiry,
        "bystander tick must not claim the refresh"
    );
    tracker.handle_signal(&damage_taken_signal(scorch as i64, local, a, s(121)), &idle());
    assert_eq!(
        ends_at(&tracker, a),
        s(121) + chrono::Duration::seconds(30),
        "A refreshed on its own hit"
    );
    assert_eq!(ends_at(&tracker, b), b_expiry);
}

#[test]
fn test_deferred_dot_refresh_falls_back_when_target_is_self() {
    // A TargetSet on self carries no information: keep legacy first-damage behavior.
    let (scorch, local, a, b) = (3384812186370048u64, 1i64, 10i64, 20i64);
    let ts = now();
    let mut tracker = dot_tracker_with_two_targets(scorch, local, a, b, ts);

    let s = |secs_x10: i64| ts + chrono::Duration::milliseconds(secs_x10 * 100);
    tracker.handle_signal(&target_changed_signal(local, local, s(100)), &idle());
    tracker.handle_signal(
        &ability_activated_signal_with_source(scorch as i64, local, local, s(110)),
        &idle(),
    );
    tracker.handle_signal(&damage_taken_signal(scorch as i64, local, b, s(113)), &idle());
    assert_eq!(ends_at(&tracker, b), s(113) + chrono::Duration::seconds(30));
}

#[test]
fn test_logged_apply_clears_deferred_refresh() {
    let (scorch, local, a, b) = (3384812186370048u64, 1i64, 10i64, 20i64);
    let ts = now();
    let mut tracker = dot_tracker_with_two_targets(scorch, local, a, b, ts);
    let b_expiry = ends_at(&tracker, b);

    let s = |secs_x10: i64| ts + chrono::Duration::milliseconds(secs_x10 * 100);
    tracker.handle_signal(
        &effect_removed_signal_with_source(scorch as i64, local, a, s(300)),
        &idle(),
    );
    tracker.handle_signal(&target_changed_signal(local, a, s(302)), &idle());
    tracker.handle_signal(
        &ability_activated_signal_with_source(scorch as i64, local, local, s(305)),
        &idle(),
    );
    let mut apply = effect_applied_signal_with_source(scorch as i64, local, a, s(305));
    if let Signal::EffectApplied { ability_id, .. } = &mut apply {
        *ability_id = scorch as i64;
    }
    tracker.handle_signal(&apply, &idle());
    tracker.handle_signal(&damage_taken_signal(scorch as i64, local, b, s(311)), &idle());
    assert_eq!(ends_at(&tracker, b), b_expiry, "B must not get a phantom refresh");
    assert_eq!(ends_at(&tracker, a), s(305) + chrono::Duration::seconds(30));
}

#[test]
fn test_view_tells_the_holder_from_the_cast_target() {
    let mut def = make_effect(
        "resurgence",
        "Resurgence",
        Trigger::AbilityCast {
            abilities: vec![crate::dsl::AbilitySelector::Id(99999)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(15.0),
    );
    def.display_targets = vec![super::DisplayTarget::EffectsA];
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    let mut cast = ability_activated_signal_with_source(99999, 1, 20, ts);
    if let Signal::AbilityActivated { source, target, .. } = &mut cast {
        *source = source.named("Healer");
        *target = target.named("Tank");
    }
    tracker.handle_signal(&cast, &idle());

    let view = tracker.views(ts).next().expect("the effect is shown");
    assert_eq!((view.holder.id, view.holder.name), (1, Name::new("Healer")));
    assert_eq!((view.target.id, view.target.name), (20, Name::new("Tank")));
}

fn idle() -> crate::fight::Fight {
    crate::fight::Fight::new(0)
}

#[test]
fn an_effect_started_by_a_hit_adds_its_player_to_the_raid_frames() {
    let trigger = toml::from_str("type = 'damage_taken'\nabilities = [8]\nsource = 'local_player'").unwrap();
    let mut def = make_effect("hit", "Hit", trigger, Some(10.0));
    def.display_targets = vec![super::DisplayTarget::RaidFrames];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);

    let mut hit = damage_taken_signal(8, 1, 2, now());
    if let Signal::DamageTaken { target, .. } = &mut hit {
        *target = Party::player(2);
    }
    tracker.handle_signal(&hit, &idle());
    assert!(tracker.take_new_targets().iter().any(|t| t.id == 2));
}

#[test]
fn one_per_caster_moves_to_the_new_target() {
    let trigger = toml::from_str("type = 'effect_applied'\neffects = [7]").unwrap();
    let mut def = make_effect("buff", "Buff", trigger, Some(30.0));
    def.tracked_per = TrackedPer::Source;
    let mut tracker = make_tracker(vec![def]);
    let held_by = |tracker: &EffectTracker| -> Vec<i64> {
        let live = tracker.effects().filter(|e| !e.is_removed());
        live.map(|e| e.target_entity_id).collect()
    };

    let ts = now();
    let at = |secs| ts + chrono::Duration::seconds(secs);
    tracker.handle_signal(&effect_applied_signal_with_source(7, 1, 2, ts), &idle());
    tracker.handle_signal(&effect_applied_signal_with_source(7, 1, 3, at(5)), &idle());
    assert_eq!(held_by(&tracker), [3]);

    tracker.handle_signal(&effect_removed_signal_with_source(7, 1, 2, at(10)), &idle());
    assert_eq!(held_by(&tracker), [3], "the old target losing it does not end it");
    tracker.handle_signal(&effect_removed_signal_with_source(7, 1, 3, at(12)), &idle());
    assert!(held_by(&tracker).is_empty());
}

#[test]
fn ignore_refreshes_holds_for_an_effect_started_by_a_removal() {
    let trigger = toml::from_str("type = 'effect_removed'\neffects = [7]").unwrap();
    let mut def = make_effect("cooldown", "Cooldown", trigger, Some(60.0));
    def.ignore_refreshes = true;
    let mut tracker = make_tracker(vec![def]);

    let ts = now();
    let at = |secs| ts + chrono::Duration::seconds(secs);
    tracker.handle_signal(&effect_removed_signal_with_source(7, 1, 2, ts), &idle());
    tracker.handle_signal(&effect_removed_signal_with_source(7, 1, 2, at(5)), &idle());
    assert_eq!(ends_at(&tracker, 2), at(60));
    tracker.handle_signal(&effect_removed_signal_with_source(7, 1, 2, at(70)), &idle());
    assert_eq!(ends_at(&tracker, 2), at(130), "over, so it starts again");
}

#[test]
fn lockouts_outlast_the_bar() {
    let reset = 7;
    let mut def = make_effect(
        "cooldown",
        "Cooldown",
        Trigger::AbilityCast {
            abilities: vec![baras_types::AbilitySelector::Id(99999)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(15.0),
    );
    def.retrigger_lockout_secs = Some(2.0);
    def.modifiers = vec![baras_types::EffectModifier {
        trigger: Some(Trigger::AbilityCast {
            abilities: vec![baras_types::AbilitySelector::Id(reset)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        }),
        adjust_duration_secs: 0.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: Some(8.0),
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: true,
        conditions: vec![],
    }];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let ts = now();
    let mut runs_after = |secs: i64, ability: i64| {
        let at = ts + chrono::Duration::seconds(secs);
        tracker.handle_batch(&[ability_activated_signal(ability, at)], &idle());
        tracker.effects().any(|e| !e.is_removed())
    };
    assert!(runs_after(0, 99999));
    assert!(!runs_after(1, reset as i64));
    assert!(!runs_after(1, 99999), "the start is locked out");
    assert!(runs_after(3, 99999));
    assert!(runs_after(8, reset as i64), "the reset is locked out");
    assert!(!runs_after(9, reset as i64));
}

#[test]
fn conditions_read_the_talents_of_the_discipline_played() {
    use crate::engine::Talents;
    use baras_types::{Condition, Discipline, InstanceKind};
    let talent = |id: &str| Condition::Talent { id: id.to_string() };
    let mut def = make_effect(
        "shield",
        "Shield",
        Trigger::AbilityCast {
            abilities: vec![baras_types::AbilitySelector::Id(99999)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(120.0),
    );
    def.conditions = vec![Condition::AnyOf {
        conditions: vec![
            talent("rebounder"),
            Condition::Discipline {
                disciplines: vec![Discipline::Tactics],
            },
        ],
    }];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    tracker.set_talents([(Discipline::Arsenal, ["rebounder".to_string()].into())].into());
    let mut starts_as = |discipline| {
        tracker.players.local_discipline = discipline;
        tracker.active_effects.clear();
        tracker.handle_batch(&[ability_activated_signal(99999, now())], &idle());
        tracker.has_active_effects()
    };
    assert!(starts_as(Some(Discipline::Arsenal)));
    assert!(starts_as(Some(Discipline::Tactics)));
    assert!(!starts_as(Some(Discipline::Lightning)));
    assert!(!starts_as(None));

    // PvP has a build of its own without the talent, operations follow the default one
    let mut talents: Talents = [(Discipline::Arsenal, ["rebounder".to_string()].into())].into();
    talents.insert(Discipline::Arsenal, Some(InstanceKind::Pvp), Default::default());
    tracker.set_talents(talents);
    tracker.players.local_discipline = Some(Discipline::Arsenal);
    let mut starts_in = |area_id, difficulty_id| {
        let mut fight = idle();
        fight.ident.area_id = Some(area_id);
        fight.ident.difficulty_id = difficulty_id;
        tracker.active_effects.clear();
        tracker.handle_batch(&[ability_activated_signal(99999, now())], &fight);
        tracker.has_active_effects()
    };
    assert!(!starts_in(crate::game_data::pvp_area_ids().next().unwrap(), None));
    assert!(starts_in(1, Some(crate::game_data::difficulty_id::VETERAN_8)));
}

#[test]
fn a_modifier_without_a_trigger_sets_the_length_of_the_bar() {
    let mut def = make_effect(
        "cooldown",
        "Cooldown",
        Trigger::AbilityCast {
            abilities: vec![baras_types::AbilitySelector::Id(99999)],
            source: EntityFilter::LocalPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(150.0),
    );
    def.modifiers = vec![baras_types::EffectModifier {
        trigger: None,
        adjust_duration_secs: -30.0,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![baras_types::Condition::Talent { id: "escape".into() }],
    }];
    let started = |def: &EffectDefinition, talents: &[&str]| {
        let mut tracker = make_tracker(vec![def.clone()]);
        tracker.set_player_context(1, 0);
        let discipline = baras_types::Discipline::Arsenal;
        tracker.players.local_discipline = Some(discipline);
        tracker.set_talents([(discipline, talents.iter().map(|id| id.to_string()).collect())].into());
        let at = now();
        tracker.handle_batch(&[ability_activated_signal(99999, at)], &idle());
        let effect = tracker.effects().next().unwrap();
        (effect.duration.unwrap().as_secs(), effect.remaining_secs(at).unwrap())
    };
    assert_eq!(started(&def, &["escape"]), (120, 120.0));
    assert_eq!(started(&def, &[]), (150, 150.0));
    def.is_duration_from_player = true;
    assert_eq!(started(&def, &["escape"]), (150, 150.0));
}

#[test]
fn a_cooldown_used_again_while_ready_has_a_new_start() {
    let mut def = cast_bar("cooldown", 10.0, "modifiers = []");
    def.cooldown_ready_secs = 5.0;
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let (first, second) = (now(), now() + chrono::TimeDelta::seconds(12));
    tracker.handle_batch(&[ability_activated_signal(99999, first)], &idle());
    tracker.handle_batch(&[ability_activated_signal(99999, second)], &idle());
    assert_eq!(tracker.effects().next().unwrap().applied_at, second);
}

#[test]
fn a_lockout_outlives_the_enemy_it_started_on() {
    let left_after_death = |per| {
        let trigger = Trigger::EffectApplied {
            effects: vec![EffectSelector::Id(42)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        };
        let mut def = make_effect("lockout", "Lockout", trigger, Some(8.0));
        def.ignore_effect_removed = true;
        def.tracked_per = per;
        let mut tracker = make_tracker(vec![def]);
        tracker.set_player_context(1, 0);
        let at = now();
        let death = Signal::EntityDeath {
            entity: Party::player(2),
            killer_id: None,
            timestamp: at,
        };
        tracker.handle_batch(&[effect_applied_signal(42, at), death], &idle());
        tracker.effects().filter(|e| e.is_running(at)).count()
    };
    assert_eq!(left_after_death(baras_types::TrackedPer::Source), 1);
    assert_eq!(left_after_death(baras_types::TrackedPer::Both), 0);
}

#[test]
fn a_talent_that_is_not_picked_does_not_hide_what_the_log_shows() {
    let discipline = baras_types::Discipline::Arsenal;
    let shows = |def: EffectDefinition| {
        let mut tracker = make_tracker(vec![def]);
        tracker.set_player_context(1, 0);
        tracker.players.local_discipline = Some(discipline);
        tracker.set_talents([(discipline, Default::default())].into());
        tracker.handle_batch(&[ability_activated_signal(99999, now())], &idle());
        tracker.effects().next().is_some()
    };
    let mut def = cast_bar("safeguards", 120.0, "modifiers = []");
    def.comes_from = vec!["responsive_safeguards".into()];
    assert!(shows(def.clone()));
    def.conditions = vec![baras_types::Condition::Talent {
        id: "responsive_safeguards".into(),
    }];
    assert!(!shows(def));
}

#[test]
fn the_length_of_a_group_members_bar_follows_their_discipline() {
    use baras_types::{Condition, Discipline};
    let mut def = make_effect(
        "cooldown",
        "Cooldown",
        Trigger::AbilityCast {
            abilities: vec![baras_types::AbilitySelector::Id(99999)],
            source: EntityFilter::AnyPlayer,
            target: EntityFilter::Any,
            position: vec![],
        },
        Some(60.0),
    );
    let shorter = |secs: f32, condition| baras_types::EffectModifier {
        trigger: None,
        adjust_duration_secs: -secs,
        add_charges: 0,
        per_stack: false,
        requires_crit: false,
        refill_duration: false,
        retrigger_lockout_secs: None,
        icd_from_application: false,
        icd_affected_by_alacrity: false,
        max_duration_secs: None,
        cancel: false,
        conditions: vec![condition],
    };
    let pyrotech = Condition::Discipline {
        disciplines: vec![Discipline::Pyrotech],
    };
    let talent = Condition::Talent { id: "talent".into() };
    def.modifiers = vec![shorter(15.0, pyrotech), shorter(5.0, talent)];

    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    tracker.players.local_discipline = Some(Discipline::AdvancedPrototype);
    tracker.players.disciplines.insert(2, Discipline::Pyrotech);
    let talents = [Discipline::AdvancedPrototype, Discipline::Pyrotech].map(|d| (d, ["talent".to_string()].into()));
    tracker.set_talents(talents.into());
    let mut length = |caster| {
        tracker.active_effects.clear();
        let cast = ability_activated_signal_with_source(99999, caster, caster, now());
        tracker.handle_batch(&[cast], &idle());
        tracker.effects().next().unwrap().duration.unwrap().as_secs()
    };
    assert_eq!(length(1), 55, "my discipline, my talents");
    assert_eq!(length(2), 45, "theirs, talents unknown");
    assert_eq!(length(3), 60, "unknown discipline");
}

#[test]
fn stack_alerts_fire_when_the_count_crosses() {
    let (effect, caster) = (7i64, 1i64);
    let trigger = Trigger::EffectApplied {
        effects: vec![EffectSelector::Id(effect as u64)],
        source: EntityFilter::Any,
        target: EntityFilter::Any,
        position: vec![],
    };
    let mut def = make_effect("stacks", "Stacks", trigger, Some(30.0));
    let at_three = |on, text| EffectAlert {
        stacks: Some(3),
        ..says(on, text)
    };
    def.alerts = vec![
        at_three(AlertMoment::StacksReach, "reached"),
        at_three(AlertMoment::StacksBelow, "below"),
        says(AlertMoment::Refreshed, "refreshed"),
        says(AlertMoment::EndedEarly, "early"),
    ];
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    let s = |secs| ts + chrono::Duration::seconds(secs);
    let mut after = |signal: Signal, secs| {
        tracker.handle_signal(&signal, &idle());
        tracker.tick_at(s(secs));
        shown(&tracker.take_cues()).join(" ")
    };
    let charges = |count, secs| stacks_changed_signal(effect, caster, caster, count, s(secs));
    let applied = |secs| effect_applied_signal_with_source(effect, caster, caster, s(secs));

    assert_eq!(after(applied(0), 0), "");
    assert_eq!(after(charges(2, 1), 1), "");
    assert_eq!(after(charges(4, 2), 2), "reached");
    assert_eq!(after(charges(5, 3), 3), "");
    assert_eq!(after(charges(2, 4), 4), "below");
    assert_eq!(after(charges(3, 5), 5), "reached");
    assert_eq!(after(applied(6), 6), "refreshed");
    let removed = effect_removed_signal_with_source(effect, caster, caster, s(10));
    assert_eq!(after(removed, 10), "below early");
}

#[test]
fn an_alerts_lockout_outlasts_the_bar() {
    let mut def = voiced_effect("Short", 2.0, 0, None);
    def.audio.enabled = false;
    def.alerts = vec![
        EffectAlert {
            retrigger_lockout_secs: Some(10.0),
            ..says(AlertMoment::Start, "start")
        },
        says(AlertMoment::Ready, "ready"),
    ];
    let mut tracker = make_tracker(vec![def]);
    let ts = now();
    let mut run = |secs| {
        let at = ts + chrono::Duration::seconds(secs);
        tracker.handle_signal(&effect_applied_signal(12345, at), &idle());
        tracker.tick_at(at + chrono::Duration::seconds(3));
        shown(&tracker.take_cues()).join(" ")
    };
    assert_eq!(run(0), "start ready");
    assert_eq!(run(5), "ready");
    assert_eq!(run(11), "start ready");
}

fn cast_bar(id: &str, secs: f32, modifiers: &str) -> EffectDefinition {
    #[derive(serde::Deserialize)]
    struct File {
        modifiers: Vec<baras_types::EffectModifier>,
    }
    let trigger = Trigger::AbilityCast {
        abilities: vec![baras_types::AbilitySelector::Id(99999)],
        source: EntityFilter::AnyPlayer,
        target: EntityFilter::Any,
        position: vec![],
    };
    let mut def = make_effect(id, id, trigger, Some(secs));
    def.modifiers = toml::from_str::<File>(modifiers).unwrap().modifiers;
    def
}

/// 1.5 s cast
const FORCE_LEECH: i64 = 3400587601248256;

/// Two charges, 10 s each, that speak at every moment. (count, end) of the bar comes with what was said
fn charge_bar(modifiers: &str) -> impl FnMut(&[Signal], i64) -> (Option<(u8, i64)>, String) {
    let mut def = cast_bar("cooldown", 10.0, modifiers);
    if let Trigger::AbilityCast { abilities, .. } = &mut def.trigger {
        *abilities = vec![baras_types::AbilitySelector::Id(FORCE_LEECH as u64)];
    }
    def.max_charges = Some(2);
    let mut reach = says(AlertMoment::StacksReach, "full");
    reach.stacks = Some(2);
    let mut below = says(AlertMoment::StacksBelow, "none");
    below.stacks = Some(1);
    def.alerts = vec![
        says(AlertMoment::Start, "start"),
        says(AlertMoment::Ready, "ready"),
        says(AlertMoment::End, "end"),
        says(AlertMoment::EndedEarly, "early"),
        says(AlertMoment::Refreshed, "refreshed"),
        reach,
        below,
    ];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    move |signals, secs| {
        if !signals.is_empty() {
            tracker.handle_batch(signals, &idle());
        }
        tracker.tick_at(at_second(secs));
        let bar = (tracker.effects().find(|e| !e.is_removed()))
            .map(|e| (e.stacks, (e.ends_at.unwrap() - at_second(0)).num_seconds()));
        (bar, shown(&tracker.take_cues()).join(" "))
    }
}

fn at_second(secs: i64) -> GameTime {
    static START: std::sync::LazyLock<GameTime> = std::sync::LazyLock::new(now);
    *START + chrono::Duration::seconds(secs)
}

fn use_at(secs: i64) -> [Signal; 1] {
    [ability_activated_signal_with_source(FORCE_LEECH, 1, 2, at_second(secs))]
}

#[test]
fn a_cooldown_cut_short_still_shows_that_it_is_ready() {
    let modifiers = "modifiers = [
        { adjust_duration_secs = -8.0, trigger = { type = 'ability_cast', abilities = [4] } },
        { cancel = true, trigger = { type = 'ability_cast', abilities = [5] } },
    ]";
    // The 10 s of being ready are only drawn
    let end_after = |used: &[(i64, i64)]| {
        let mut def = cast_bar("cooldown", 20.0, modifiers);
        def.cooldown_ready_secs = 10.0;
        let mut tracker = make_tracker(vec![def]);
        tracker.set_player_context(1, 0);
        for (ability, secs) in [(99999, 0)].iter().chain(used) {
            tracker.handle_batch(
                &[ability_activated_signal_with_source(*ability, 1, 1, at_second(*secs))],
                &idle(),
            );
        }
        let bar = tracker.effects().find(|e| !e.is_removed()).unwrap();
        (bar.ends_at.unwrap() - at_second(0)).num_seconds()
    };
    assert_eq!(end_after(&[(4, 1)]), 12);
    assert_eq!(end_after(&[(4, 15)]), 15);
    assert_eq!(end_after(&[(5, 6)]), 6);
    assert_eq!(end_after(&[(5, 6), (4, 9), (5, 10)]), 6);
}

#[test]
fn charges_come_back_one_after_another() {
    let mut run = charge_bar("modifiers = []");
    assert_eq!(run(&use_at(0), 0), (Some((1, 10)), "start".to_string()));
    assert_eq!(run(&use_at(4), 4), (Some((0, 10)), "start none".to_string()));
    assert_eq!(run(&[], 10), (Some((1, 20)), "ready".to_string()));
    assert_eq!(run(&use_at(12), 12), (Some((0, 20)), "start none".to_string()));
    // Impossible by our count: the charge was back earlier
    assert_eq!(run(&use_at(15), 15), (Some((0, 25)), "start".to_string()));
    assert_eq!(run(&[], 25), (Some((1, 35)), "ready".to_string()));
    let (_, said) = run(&[], 35);
    assert_eq!(said, "ready end full");
}

#[test]
fn a_reset_gives_one_charge_and_a_canceled_cast_its_own() {
    let reset = "modifiers = [{ cancel = true, trigger = { type = 'ability_cast', abilities = [5] } }]";
    let mut run = charge_bar(reset);
    run(&use_at(0), 0);
    run(&use_at(4), 4);
    let other = [ability_activated_signal_with_source(5, 1, 2, at_second(6))];
    assert_eq!(run(&other, 6), (Some((1, 10)), "ready".to_string()));

    let canceled =
        "modifiers = [{ cancel = true, trigger = { type = 'cast_canceled', abilities = [3400587601248256] } }]";
    let cut = |secs| {
        [Signal::AbilityFailed {
            ability_id: FORCE_LEECH,
            source: Party::player(1),
            timestamp: at_second(secs),
        }]
    };
    let mut run = charge_bar(canceled);
    run(&use_at(0), 0);
    run(&use_at(4), 4);
    assert_eq!(run(&cut(5), 5), (Some((1, 10)), String::new()));
    run(&[], 10);
    run(&use_at(12), 12);
    assert_eq!(run(&cut(13), 13), (None, String::new()));
}

#[test]
fn per_stack_counts_every_gain_once() {
    const IRON: i64 = 7;
    let def = cast_bar(
        "cooldown",
        60.0,
        r#"modifiers = [
          { adjust_duration_secs = -2.0, per_stack = true, trigger = { type = "any_of", conditions = [
            { type = "effect_applied", effects = [7] },
            { type = "stacks_changed", effects = [7], direction = "increased" },
          ] } },
        ]"#,
    );
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let ts = now();
    let s = |secs| ts + chrono::Duration::seconds(secs);
    // The second run starts with 3 as the last count seen
    for start in [0, 100] {
        let cast = ability_activated_signal_with_source(99999, 1, 1, s(start));
        tracker.handle_batch(&[cast], &idle());
        let mut taken_off_by = |line: Signal| {
            tracker.handle_batch(&[line], &idle());
            (s(start + 60) - ends_at(&tracker, 1)).num_seconds()
        };
        let mut applied = effect_applied_signal_with_source(IRON, 1, 1, s(start + 1));
        if let Signal::EffectApplied { stacks, .. } = &mut applied {
            *stacks = Some(1);
        }
        assert_eq!(taken_off_by(applied), 2);
        let gained = |charges, secs| stacks_changed_signal(IRON, 1, 1, charges, s(start + secs));
        assert_eq!(taken_off_by(gained(1, 1)), 2, "the same gain, logged twice");
        assert_eq!(taken_off_by(gained(2, 2)), 6);
        assert_eq!(taken_off_by(gained(3, 3)), 12);
        assert_eq!(taken_off_by(gained(3, 4)), 12, "no gain at the maximum");
        assert_eq!(taken_off_by(gained(2, 5)), 12);
    }
}

#[test]
fn a_buff_used_up_at_the_start_still_makes_the_bar_longer() {
    const BUFF: i64 = 7;
    const REFRESH: i64 = 8;
    let mut def = cast_bar(
        "yield",
        10.0,
        r#"modifiers = [{ adjust_duration_secs = 5.0, conditions = [{ type = "effect_active", effects = [7] }] }]"#,
    );
    def.refresh_abilities = vec![RefreshAbility::Simple(baras_types::AbilitySelector::Id(REFRESH as u64))];
    let length_after = |lines: &[fn(GameTime) -> Signal]| {
        let mut tracker = make_tracker(vec![def.clone()]);
        tracker.set_player_context(1, 0);
        let at = now();
        for line in lines {
            tracker.handle_batch(&[line(at)], &idle());
        }
        let cast = |ability, at| ability_activated_signal_with_source(ability, 1, 1, at);
        tracker.handle_batch(&[cast(99999, at)], &idle());
        let length = (ends_at(&tracker, 1) - at).num_seconds();
        let later = at + chrono::Duration::seconds(3);
        tracker.handle_batch(&[cast(REFRESH, later)], &idle());
        assert_eq!((ends_at(&tracker, 1) - later).num_seconds(), length, "refreshed");
        length
    };
    fn applied(at: GameTime) -> Signal {
        effect_applied_signal_with_source(BUFF, 1, 1, at - chrono::Duration::seconds(5))
    }
    fn used_up(at: GameTime) -> Signal {
        effect_removed_signal_with_source(BUFF, 1, 1, at)
    }
    fn gone(at: GameTime) -> Signal {
        effect_removed_signal_with_source(BUFF, 1, 1, at - chrono::Duration::milliseconds(200))
    }
    fn died(at: GameTime) -> Signal {
        Signal::EntityDeath {
            entity: Party::player(1),
            killer_id: None,
            timestamp: at,
        }
    }
    assert_eq!(length_after(&[]), 10);
    assert_eq!(length_after(&[applied]), 15);
    assert_eq!(length_after(&[applied, used_up]), 15);
    assert_eq!(length_after(&[applied, gone]), 10);
    assert_eq!(length_after(&[applied, died]), 15, "its removal is not in the log");
}

#[test]
fn leaving_combat_shortens_only_what_the_local_player_cast_before() {
    let def = cast_bar(
        "cooldown",
        90.0,
        r#"modifiers = [{ adjust_duration_secs = -60.0, trigger = { type = "combat_end" } }]"#,
    );
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let ts = now();
    let s = |secs| ts + chrono::Duration::seconds(secs);
    let cast = |caster, secs| ability_activated_signal_with_source(99999, caster, caster, s(secs));
    // Reported once the grace period is over, with the time of the exit
    let left = |secs| Signal::CombatEnded {
        timestamp: s(secs),
        end_time: s(secs),
        fight_id: 1,
        success: false,
    };
    tracker.handle_batch(&[cast(1, 0)], &idle());
    tracker.handle_batch(&[cast(2, 0)], &idle());
    tracker.handle_batch(&[left(10)], &idle());
    assert_eq!(ends_at(&tracker, 1), s(30));
    assert_eq!(ends_at(&tracker, 2), s(90));

    tracker.handle_batch(&[cast(1, 101)], &idle());
    tracker.handle_batch(&[left(100)], &idle());
    assert_eq!(ends_at(&tracker, 1), s(191), "cast after the exit");
}

/// A 600 s bar of player 1 with these modifiers, running from second 0. Gives the seconds it has left at second 0
fn modified_bar(modifiers: &str) -> (EffectTracker, impl Fn(&EffectTracker) -> Option<i64>) {
    let mut tracker = make_tracker(vec![cast_bar("bar", 600.0, modifiers)]);
    tracker.set_player_context(1, 0);
    let cast = ability_activated_signal_with_source(99999, 1, 1, at_second(0));
    tracker.handle_batch(&[cast], &idle());
    let end = |tracker: &EffectTracker| {
        (tracker.effects().find(|e| !e.is_removed())).map(|e| (e.ends_at.unwrap() - at_second(0)).num_seconds())
    };
    (tracker, end)
}

fn line(effect_id: i64, source: i64, target: i64, percent: i32, timestamp: GameTime) -> crate::log::CombatEvent {
    let entity = |id, percent| crate::log::Entity {
        id,
        health: (percent, 100),
        ..Default::default()
    };
    crate::log::CombatEvent {
        line_number: 1,
        timestamp,
        source: entity(source, 100),
        target: entity(target, percent),
        ability: Default::default(),
        effect: crate::log::Effect {
            id: effect_id,
            ..Default::default()
        },
        details: Default::default(),
    }
}

#[test]
fn health_below_starts_once_until_it_was_back_above() {
    let started = |on: &str, secs: Option<f32>, lines: &[(i64, i32)]| -> Vec<(usize, usize)> {
        let trigger = format!("type = 'health_below'\non = '{on}'\npercent = 30.0");
        let mut def = make_effect("low", "Low", toml::from_str(&trigger).unwrap(), secs);
        def.alerts = vec![says(AlertMoment::Start, "low")];
        let mut tracker = make_tracker(vec![def]);
        tracker.set_player_context(1, 0);
        (lines.iter().enumerate())
            .map(|(i, (who, percent))| {
                let at = at_second(i as i64);
                let mut signals = Vec::new();
                if on == "target" {
                    signals.push(target_changed_signal(1, *who, at));
                }
                tracker.note_line(&line(0, 1, *who, *percent, at));
                tracker.handle_signals(&signals, &idle(), Some(1), at);
                let said = tracker.take_cues().len();
                (said, tracker.effects().filter(|e| !e.is_removed()).count())
            })
            .collect()
    };
    // Player 1 is at 100% on the lines where they only act
    let of_player = [(1, 50), (1, 29), (1, 20), (1, 40), (1, 10)];
    assert_eq!(
        started("player", None, &of_player),
        [(0, 0), (1, 1), (0, 1), (0, 0), (1, 1)]
    );
    let targets = [(7, 20), (8, 90), (7, 19), (8, 5)];
    assert_eq!(
        started("target", Some(60.0), &targets),
        [(1, 1), (0, 1), (0, 1), (1, 2)]
    );
}

#[test]
fn health_below_starts_when_its_condition_comes_later() {
    let trigger = "type = 'health_below'\non = 'player'\npercent = 30.0";
    let mut def = make_effect("low", "Low", toml::from_str(trigger).unwrap(), None);
    def.conditions = vec![baras_types::Condition::AbilityUsed {
        abilities: vec![baras_types::AbilitySelector::Id(77)],
        within_secs: 1.5,
    }];
    def.alerts = vec![says(AlertMoment::Start, "low")];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let mut step = |secs: i64, percent: i32, uses: bool| {
        let at = at_second(secs);
        let used = uses.then(|| ability_activated_signal_with_source(77, 1, 1, at));
        tracker.note_line(&line(0, 1, 1, percent, at));
        tracker.handle_signals(used.as_slice(), &idle(), Some(1), at);
        let said = tracker.take_cues().len();
        (said, tracker.effects().filter(|e| !e.is_removed()).count())
    };
    assert_eq!(step(0, 20, false), (0, 0));
    assert_eq!(step(1, 20, true), (1, 1));
    // It only decides the start: neither ends it nor starts it again
    assert_eq!(step(5, 20, false), (0, 1));
    assert_eq!(step(6, 20, true), (0, 1));
    assert_eq!(step(7, 50, false), (0, 0));
}

#[test]
fn while_lasts_as_long_as_its_conditions_hold() {
    let mut def = make_effect("missing", "Missing", toml::from_str("type = 'while'").unwrap(), None);
    let conditions =
        "conditions = [{ type = 'not', condition = { type = 'effect_active', effects = [77], on = 'target' } }]";
    let mut conditions: std::collections::HashMap<String, Vec<baras_types::Condition>> =
        toml::from_str(conditions).unwrap();
    def.conditions = conditions.remove("conditions").unwrap();
    def.alerts = vec![says(AlertMoment::Ready, "ready"), says(AlertMoment::End, "end")];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let mut encounter = idle();
    encounter.ident.area_id = Some(1);
    let mut step = |secs: i64, target: i64, signals: &[Signal]| {
        let at = at_second(secs);
        tracker.note_line(&line(0, 1, target, 90, at));
        tracker.handle_signals(signals, &encounter, Some(1), at);
        (tracker.active_effects())
            .filter(|(_, e)| !e.is_removed())
            .map(|(_, e)| e.target_entity_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(step(0, 1, &[]), [0i64; 0], "no target, no answer");
    assert_eq!(step(1, 7, &[target_changed_signal(1, 7, at_second(1))]), [7]);
    assert_eq!(step(2, 7, &[]), [7]);
    assert_eq!(step(3, 8, &[target_changed_signal(1, 8, at_second(3))]), [8]);
    tracker.tick_at(at_second(3));
    assert_eq!(
        shown(&tracker.take_cues()).join(" "),
        "end",
        "it has no time to be ready"
    );
}

#[test]
fn while_ends_without_waiting_for_the_next_line() {
    let trigger = "type = 'while'";
    let mut def = make_effect("on", "On", toml::from_str(trigger).unwrap(), None);
    def.conditions = vec![baras_types::Condition::EffectActive {
        effects: vec![baras_types::EffectSelector::Id(77)],
        on: Default::default(),
        only_mine: false,
    }];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(1, 0);
    let hear = |tracker: &mut EffectTracker, secs: i64, signal: Signal| {
        tracker.note_line(&line(0, 1, 1, 90, at_second(secs)));
        tracker.handle_signals(&[signal], &idle(), Some(1), at_second(secs));
    };
    let count = |tracker: &EffectTracker| tracker.active_effects().filter(|(_, e)| !e.is_removed()).count();
    hear(
        &mut tracker,
        1,
        effect_applied_signal_with_source(77, 1, 1, at_second(1)),
    );
    tracker.follow_time(&idle(), at_second(2));
    assert_eq!(count(&tracker), 1);
    hear(
        &mut tracker,
        3,
        effect_removed_signal_with_source(77, 1, 1, at_second(3)),
    );
    tracker.follow_time(&idle(), at_second(4));
    assert_eq!(count(&tracker), 0);
}

#[test]
fn hit_target_is_asked_for_each_hit() {
    let (mut tracker, end) = modified_bar(
        r#"modifiers = [
          { adjust_duration_secs = -1.0, trigger = { type = "damage_dealt" }, conditions = [{ type = "effect_active", effects = [7], on = "hit_target", only_mine = true }] },
          { adjust_duration_secs = -10.0, trigger = { type = "damage_dealt" }, conditions = [{ type = "health", on = "hit_target", percent = 30.0 }] },
          { adjust_duration_secs = -100.0, trigger = { type = "damage_dealt" }, conditions = [{ type = "not", condition = { type = "health", on = "hit_target", percent = 30.0 } }] },
        ]"#,
    );
    tracker.handle_batch(&[effect_applied_signal_with_source(7, 1, 10, at_second(1))], &idle());
    tracker.note_line(&line(0, 1, 20, 25, at_second(2)));
    let hits = [10, 20].map(|target| damage_taken_signal(5, 1, target, at_second(2)));
    tracker.handle_batch(&hits, &idle());
    assert_eq!(
        end(&tracker),
        Some(589),
        "10 has the effect, 20 is low, the health of 10 is unknown"
    );
    tracker.handle_batch(&[damage_taken_signal(5, 1, 20, at_second(80))], &idle());
    assert_eq!(end(&tracker), Some(589), "not heard of for too long");
}

#[test]
fn a_kill_shortly_after_an_ability_resets() {
    let (mut tracker, end) = modified_bar(
        r#"modifiers = [
          { cancel = true, trigger = { type = "killing_blow" }, conditions = [{ type = "ability_used", abilities = [5], within_secs = 10.0 }] },
        ]"#,
    );
    let death = crate::game_data::effect_id::DEATH;
    let kill = |tracker: &mut EffectTracker, by, secs| {
        tracker.note_line(&line(death, by, 10, 0, at_second(secs)));
        tracker.handle_signals(&[], &idle(), Some(1), at_second(secs));
    };
    tracker.handle_batch(&[ability_activated_signal_with_source(5, 1, 10, at_second(1))], &idle());
    kill(&mut tracker, 1, 20);
    assert_eq!(end(&tracker), Some(600), "too late");
    tracker.handle_batch(
        &[ability_activated_signal_with_source(5, 1, 10, at_second(25))],
        &idle(),
    );
    kill(&mut tracker, 2, 26);
    assert_eq!(end(&tracker), Some(600), "someone else's kill");
    kill(&mut tracker, 1, 35);
    assert_eq!(end(&tracker), None);
}

#[test]
fn target_died_counts_what_the_death_took_away_whoever_killed() {
    let (mut tracker, end) = modified_bar(
        r#"modifiers = [{ adjust_duration_secs = -1.0, trigger = { type = "target_died", effects = [7] } }]"#,
    );
    let ms = |ms| at_second(5) + chrono::Duration::milliseconds(ms);
    let death = |id, ms_after| Signal::EntityDeath {
        entity: Party::npc(id, 123),
        killer_id: Some(2),
        timestamp: ms(ms_after),
    };
    for (id, source) in [(10, 1), (20, 2), (30, 1)] {
        tracker.handle_batch(
            &[effect_applied_signal_with_source(7, source, id, at_second(1))],
            &idle(),
        );
        tracker.handle_batch(&[effect_removed_signal_with_source(7, source, id, ms(0))], &idle());
    }
    tracker.handle_batch(&[death(10, 6)], &idle());
    assert_eq!(end(&tracker), Some(599));
    tracker.handle_batch(&[death(20, 7)], &idle());
    assert_eq!(end(&tracker), Some(599), "another player's effect");
    tracker.handle_batch(&[death(30, 1000)], &idle());
    assert_eq!(end(&tracker), Some(599), "it had run out before");
}

#[test]
fn a_written_target_replaces_the_holder() {
    let (mut tracker, end) = modified_bar(
        r#"modifiers = [
          { adjust_duration_secs = -1.0, trigger = { type = "effect_applied", effects = [7] } },
          { adjust_duration_secs = -10.0, trigger = { type = "effect_applied", effects = [7], source = "local_player", target = "any_except_local" } },
        ]"#,
    );
    for (source, target, left) in [(2, 1, 599), (1, 3, 589), (2, 3, 589)] {
        let applied = effect_applied_signal_with_source(7, source, target, at_second(1));
        tracker.handle_batch(&[applied], &idle());
        assert_eq!(end(&tracker), Some(left), "{source} on {target}");
    }
}

#[test]
fn damage_kind_and_attack_type_come_from_the_ability() {
    const CRUSHING_DARKNESS: i64 = 863460225187840;
    const CRUSHED: i64 = 863460225188131;
    const MAUL: i64 = 2022405610405888;
    let (mut tracker, end) = modified_bar(
        r#"modifiers = [
          { adjust_duration_secs = -1.0, trigger = { type = "damage_dealt", damage_kind = "direct" } },
          { adjust_duration_secs = -10.0, trigger = { type = "damage_dealt", damage_kind = "periodic" } },
          { adjust_duration_secs = -100.0, trigger = { type = "damage_dealt", attack_type = ["melee"] } },
        ]"#,
    );
    for (ability, left) in [(CRUSHED, 590), (CRUSHING_DARKNESS, 589), (MAUL, 488)] {
        tracker.handle_batch(&[damage_taken_signal(ability, 1, 10, at_second(1))], &idle());
        assert_eq!(end(&tracker), Some(left));
    }
}

#[test]
fn cast_canceled_needs_a_cast_of_its_own() {
    const INNERVATE: i64 = 1104395005591552;
    let (mut tracker, end) = modified_bar(
        "modifiers = [{ cancel = true, trigger = { type = 'cast_canceled', abilities = [1104395005591552, 3400587601248256] } }]",
    );
    let cut = |ability_id| Signal::AbilityFailed {
        ability_id,
        source: Party::player(1),
        timestamp: at_second(2),
    };
    tracker.handle_batch(
        &[ability_activated_signal_with_source(INNERVATE, 1, 2, at_second(1))],
        &idle(),
    );
    tracker.handle_batch(&[cut(INNERVATE)], &idle());
    assert!(end(&tracker).is_some(), "a channel");
    tracker.handle_batch(&[cut(FORCE_LEECH)], &idle());
    assert!(end(&tracker).is_some(), "an NPC's cast that the player interrupted");
    tracker.handle_batch(
        &[ability_activated_signal_with_source(FORCE_LEECH, 1, 2, at_second(1))],
        &idle(),
    );
    tracker.handle_batch(&[cut(FORCE_LEECH)], &idle());
    assert!(end(&tracker).is_none());
}

#[test]
fn damage_dealt_on_a_dot_counts_only_the_casters_hits_on_its_target() {
    let (dot, local, other, a, b, ability) = (7u64, 1i64, 2i64, 10i64, 20i64, 99i64);
    let ts = now();
    let trigger = Trigger::EffectApplied {
        effects: vec![EffectSelector::Id(dot)],
        source: EntityFilter::LocalPlayer,
        target: EntityFilter::Any,
        position: vec![],
    };
    let mut def = make_effect("dot", "DoT", trigger, Some(15.0));
    let modifier = "refill_duration = true\ntrigger = { type = \"damage_dealt\", abilities = [99] }";
    def.modifiers = vec![toml::from_str(modifier).unwrap()];
    let mut tracker = make_tracker(vec![def]);
    tracker.set_player_context(local, 0);
    tracker.handle_signal(&effect_applied_signal_with_source(dot as i64, local, a, ts), &idle());

    let s = |secs| ts + chrono::Duration::seconds(secs);
    tracker.evaluate_modifiers(&[damage_taken_signal(ability, other, a, s(5))], &idle());
    tracker.evaluate_modifiers(&[damage_taken_signal(ability, local, b, s(6))], &idle());
    assert_eq!(ends_at(&tracker, a), s(15));
    tracker.evaluate_modifiers(&[damage_taken_signal(ability, local, a, s(7))], &idle());
    assert_eq!(ends_at(&tracker, a), s(22));
}
