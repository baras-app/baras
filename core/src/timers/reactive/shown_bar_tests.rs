//! Model-driven bars with "Smooth model-driven bars" on: cues follow the shown bar, a cast inside the
//! window ends it, a dropped ability lingers as an X, and the setting applies to bars started after it.

use baras_types::TimerDisplay;
use serde_json::json;

use super::tracker_tests::{A, H, at, cast, encounter, manager, models, t0};
use crate::encounter::EncounterState;
use crate::signal_processor::{GameSignal, SignalHandler};
use crate::timers::TimerManager;

fn smooth(m: &mut TimerManager) {
    m.set_display(TimerDisplay::default());
}

/// The test timer with its expiry sound on
fn with_sound(mut m: TimerManager, refreshable: bool) -> TimerManager {
    let mut def = m.definitions.get("t_a").unwrap().as_ref().clone();
    def.audio.enabled = true;
    def.can_be_refreshed = refreshable;
    m.load_definitions(vec![def]);
    m
}

/// Ticks at each time and counts the expiry cues fired along the way
fn cues(m: &mut TimerManager, times: &[f64]) -> usize {
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    times
        .iter()
        .map(|&t| {
            m.tick_at(at(t), Some(&enc));
            m.take_fired_alerts().iter().filter(|a| a.audio_enabled).count()
        })
        .sum()
}

fn started(m: &mut TimerManager, refreshable: bool) -> TimerManager {
    let mut m = with_sound(std::mem::take(m), refreshable);
    smooth(&mut m);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc)); // bar to 33, window opens at 31.5
    m
}

fn bar(m: &mut TimerManager) -> &mut crate::timers::ActiveTimer {
    m.active_timers.values_mut().next().unwrap()
}

#[test]
fn one_cue_at_the_shown_zero() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    assert_eq!(cues(&mut m, &[31.6]), 0, "the window is a warning, not a cue");
    assert_eq!(cues(&mut m, &[33.0]), 1);
    assert_eq!(cues(&mut m, &[34.0, 36.0]), 0);
}

#[test]
fn cue_rearms_after_jump() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    assert_eq!(cues(&mut m, &[33.0]), 1);
    bar(&mut m).move_end(at(50.0), at(34.0)); // a real delay while held: the bar jumps
    assert_eq!(cues(&mut m, &[40.0]), 0);
    assert_eq!(cues(&mut m, &[48.6]), 0);
    assert_eq!(cues(&mut m, &[50.0]), 1);
}

#[test]
fn cast_inside_window_ends_bar() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), false);
    assert_eq!(cues(&mut m, &[31.6]), 0);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 32.2), Some(&enc));
    // the cast before the zero is the cue (as without smoothing)
    assert_eq!(cues(&mut m, &[32.3]), 1);
    assert!(m.active_timers().is_empty(), "the cast ends the bar");
}

#[test]
fn dropped_shows_x_then_clears() {
    let rules = json!([{"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 3}]}]);
    let mut m = started(
        &mut manager(models(json!({"stages": [1]}), rules)).with_model_removals(),
        true,
    );
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 5.0), Some(&enc));
    assert!(bar(&mut m).is_dropped());
    assert!(m.canceled_timer_ids().iter().any(|id| id == "t_a"));
    assert_eq!(m.take_model_removals(), vec!["t_a".to_string()]);
    assert_eq!(cues(&mut m, &[6.4]), 0);
    assert_eq!(m.active_timers().len(), 1, "the X stays for one GCD");
    let frozen = bar(&mut m).shown_remaining_secs(at(5.0));
    assert_eq!(
        bar(&mut m).shown_remaining_secs(at(6.4)),
        frozen,
        "the dropped bar holds still"
    );
    assert_eq!(cues(&mut m, &[6.6]), 0);
    assert!(m.active_timers().is_empty());
}

#[test]
fn combat_end_clears_held_and_dropped() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    bar(&mut m).move_end(at(36.0), at(30.0)); // absorbed: holds at 33
    assert_eq!(cues(&mut m, &[31.6, 33.5]), 1);
    assert!(bar(&mut m).is_held(at(33.5)));
    let end = GameSignal::CombatEnded {
        timestamp: at(34.0),
        encounter_id: 1,
        success: false,
    };
    m.handle_signal(&end, None);
    assert!(m.active_timers().is_empty());
    assert_eq!(cues(&mut m, &[35.0, 40.0]), 0);
}

#[test]
fn display_change_applies_to_new_bars_only() {
    let mut m = with_sound(manager(models(json!({}), json!([]))), true);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    smooth(&mut m);
    assert_eq!(bar(&mut m).window_secs(), 0.0);
    m.handle_signal(&cast(A, 7, 34.0), Some(&enc)); // the awaited cast restarts it: a new bar
    assert_eq!(bar(&mut m).window_secs(), 1.5);
}

#[test]
fn smoothing_off_is_raw() {
    let mut m = with_sound(manager(models(json!({}), json!([]))), true);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    bar(&mut m).move_end(at(37.0), at(28.0));
    assert_eq!(bar(&mut m).shown_end(), at(37.0));
    assert!(!bar(&mut m).is_held(at(34.0)));
}

#[test]
fn jump_in_joins_below() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    let mut far = bar(&mut m).clone();
    far.definition_id = "far".into();
    far.move_end(at(45.0), at(1.0)); // a second bar, far out
    m.active_timers.insert(crate::timers::TimerKey::new("far", None), far);
    cues(&mut m, &[23.0]); // the first bar (zero 33) is near from here
    m.active_timers
        .get_mut(&crate::timers::TimerKey::new("far", None))
        .unwrap()
        .move_end(at(27.0), at(23.5));
    cues(&mut m, &[24.0]);
    let since = |id: &str| {
        m.active_timers
            .values()
            .find(|t| t.definition_id == id)
            .unwrap()
            .near_since()
    };
    let (first, jumped) = (since("t_a").unwrap(), since("far").unwrap());
    assert!(jumped > first, "the bar that jumped in joins below");
    let age = |s: chrono::NaiveDateTime| (at(24.0) - s).num_milliseconds() as f32 / 1000.0;
    assert_eq!(
        baras_types::slot_order((Some(age(first)), 9.0), (Some(age(jumped)), 3.0)),
        std::cmp::Ordering::Less
    );
}

// ─── Review fixes ───────────────────────────────────────────────────────────

#[test]
fn absorbed_move_keeps_bar_length() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    let before = bar(&mut m).shown_total_secs();
    bar(&mut m).move_end(at(36.0), at(25.0)); // absorbed: 3s later, 8s left
    assert_eq!(bar(&mut m).shown_total_secs(), before);
}

#[test]
fn queued_model_bar_cues_once() {
    let mut m = manager(models(json!({}), json!([])));
    let mut def = m.definitions.get("t_a").unwrap().as_ref().clone();
    def.audio.enabled = true;
    def.queue_on_expire = true;
    m.load_definitions(vec![def]);
    smooth(&mut m);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert_eq!(cues(&mut m, &[31.6, 33.0, 37.6, 38.0]), 1);
}

#[test]
fn retrigger_during_x_starts_a_new_bar() {
    let rules = json!([{"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 3}]}]);
    let mut m = with_sound(manager(models(json!({"stages": [1]}), rules)), true);
    let mut def = m.definitions.get("t_a").unwrap().as_ref().clone();
    // also started by 9, an ability the model does not know (a game-event trigger)
    def.trigger = toml::from_str::<crate::timers::TimerDefinition>(
        "id = \"x\"\nname = \"X\"\ntrigger = { type = \"ability_cast\", abilities = [1, 9] }\nduration_secs = 1.0",
    )
    .unwrap()
    .trigger;
    m.load_definitions(vec![def]);
    smooth(&mut m);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(H, 7, 5.0), Some(&enc));
    assert!(bar(&mut m).is_dropped());
    m.handle_signal(&cast(9, 7, 5.5), Some(&enc));
    // the trigger replaced the X with a fresh bar (here the model rules it out again at once)
    assert_eq!(bar(&mut m).started_at, at(5.5));
}

#[test]
fn held_until_the_tick_settles_the_hold() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    bar(&mut m).move_end(at(36.0), at(30.0)); // absorbed: holds at 33
    // between ticks, past the 4.5s limit, the bar is still shown held (no one-frame gap)
    assert!(bar(&mut m).is_held(at(37.6)));
}

#[test]
fn blockers_use_the_shown_bar() {
    let rules = json!([{"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 3}]}]);
    let mut m = started(&mut manager(models(json!({"stages": [1]}), rules)), true);
    bar(&mut m).move_end(at(36.0), at(30.0)); // shown zero 33, forecast 36
    assert_eq!(bar(&mut m).blocker_secs(at(34.0)), Some(0.0));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 34.5), Some(&enc));
    assert_eq!(bar(&mut m).blocker_secs(at(34.6)), None, "an X blocks nothing");
}

#[test]
fn due_the_moment_it_reaches_zero() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    bar(&mut m).move_end(at(36.0), at(30.0)); // absorbed: holds at 33
    assert!(!bar(&mut m).is_held(at(32.9)));
    assert!(bar(&mut m).is_held(at(33.0)), "no wait before the label");
}

#[test]
fn countdown_alert_stops_while_due() {
    let mut m = manager(models(json!({}), json!([])));
    let mut def = m.definitions.get("t_a").unwrap().as_ref().clone();
    def.alert_on = baras_types::AlertTrigger::Countdown;
    def.alert_countdown_secs = Some(3.0);
    m.load_definitions(vec![def]);
    let mut m = started(&mut m, true);
    bar(&mut m).move_end(at(36.0), at(30.0)); // absorbed: holds at 33, "~0" until the cast
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    let mut countdowns = |t: f64| {
        m.tick_at(at(t), Some(&enc));
        m.take_fired_alerts()
            .iter()
            .filter(|a| a.remaining_secs.is_some())
            .count()
    };
    assert_eq!(countdowns(31.0), 1);
    assert_eq!(countdowns(33.5) + countdowns(34.5), 0, "no repeating (0.0) while ~0");
}

#[test]
fn smoothed_bar_keeps_its_slot_after_the_setting_is_turned_off() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true); // bar to 33
    m.set_display(TimerDisplay {
        smooth_model_bars: false,
        ..TimerDisplay::default()
    }); // new bars raw; this one stays smoothed
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.tick_at(at(25.0), Some(&enc));
    assert_eq!(bar(&mut m).near_since(), Some(at(25.0)));
}

// ─── Windows on fixed timers ────────────────────────────────────────────────

/// The test timer as a fixed (not model-driven) bar with this window
fn fixed(window_gcds: Option<f32>) -> TimerManager {
    let mut m = manager(models(json!({}), json!([])));
    let mut def = m.definitions.get("t_a").unwrap().as_ref().clone();
    def.wait_for_ability.clear();
    def.window_gcds = window_gcds;
    m.load_definitions(vec![def]);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    m
}

#[test]
fn fixed_timer_draws_its_authored_window() {
    assert_eq!(bar(&mut fixed(Some(2.0))).window_secs(), 3.0);
    assert_eq!(
        bar(&mut fixed(None)).window_secs(),
        0.0,
        "no window unless the TOML sets one"
    );
}

#[test]
fn fixed_window_clamped_to_the_bar() {
    assert_eq!(bar(&mut fixed(Some(40.0))).window_secs(), 30.0);
}

#[test]
fn model_bar_defaults_to_one_gcd() {
    let mut m = started(&mut manager(models(json!({}), json!([]))), true);
    assert_eq!(bar(&mut m).window_secs(), 1.5);
}
