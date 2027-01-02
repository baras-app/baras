use super::*;
use baras_types::{Condition, Discipline};
use jiff::SignedDuration;

const ME: i64 = 1;
const ALLY: i64 = 2;
const FOE: i64 = 10;
const OTHER_FOE: i64 = 20;

#[derive(Clone, Copy)]
enum Do {
    Nothing,
    /// effect, caster, holder
    On(i64, i64, i64),
    Off(i64, i64, i64),
    Stacks(i64, i64, i64, u8),
    /// ability, player
    Use(i64, i64),
    /// who, percent
    Hp(i64, i32),
    /// Whom I target, at which health
    Target(i64, i32),
    Dies(i64),
    Zone(i64),
}
use Do::*;

fn conditions_of(toml: &str) -> Vec<Condition> {
    let mut table: std::collections::HashMap<String, Vec<Condition>> =
        toml::from_str(&format!("conditions = [{toml}]")).unwrap();
    table.remove("conditions").unwrap()
}

/// Plays the steps to an effect shown while the conditions hold and to an alert that asks them when I use ability 999
fn check(conditions: &str, steps: &[(i64, Do, bool)]) {
    let mut shown_while = make_effect("while", "While", toml::from_str("type = 'while'").unwrap(), None);
    shown_while.conditions = conditions_of(conditions);
    let cast = "type = 'ability_cast'\nabilities = [999]\nsource = 'local_player'";
    let mut starts_if = make_effect("if", "If", toml::from_str(cast).unwrap(), None);
    starts_if.conditions = conditions_of(conditions);
    starts_if.is_alert = true;
    starts_if.alerts = vec![says(AlertMoment::Start, "if")];

    let mut tracker = make_tracker(vec![shown_while, starts_if]);
    tracker.set_player_context(ME, 0);
    tracker.players.local_discipline = Some(Discipline::Arsenal);
    let picks = ["talent".to_string(), "tactical".to_string()];
    tracker.set_talents([(Discipline::Arsenal, picks.into())].into());

    let mut my_hp = 100;
    for (nth, &(secs, step, expected)) in steps.iter().enumerate() {
        let at = at_second(secs);
        let signal = match step {
            Nothing | Hp(..) => None,
            On(effect, by, on) => Some(effect_applied_signal_with_source(effect, by, on, at)),
            Off(effect, by, on) => Some(effect_removed_signal_with_source(effect, by, on, at)),
            Stacks(effect, by, on, n) => Some(stacks_changed_signal(effect, by, on, n, at)),
            Use(ability, by) => Some(ability_activated_signal_with_source(ability, by, by, at)),
            Target(who, _) => Some(target_changed_signal(ME, who, at)),
            Zone(area) => Some(area_entered_signal(area, at)),
            Dies(who) => Some(Signal::EntityDeath {
                entity: Party::player(who),
                killer_id: None,
                timestamp: at,
            }),
        };
        match step {
            Hp(ME, percent) => my_hp = percent,
            Hp(who, percent) | Target(who, percent) => tracker.note_line(&line(0, who, who, percent, at)),
            _ => {}
        }
        tracker.note_line(&line(0, ME, ME, my_hp, at));
        tracker.handle_signals(signal.as_slice(), &idle(), Some(ME), at);

        // An effect still counts at the very moment it ends
        let later = at + SignedDuration::from_millis(200);
        // Nothing is asked until a line says that I am alive, or where I zoned to
        if matches!(step, Dies(ME) | Zone(_)) {
            tracker.note_line(&line(0, ME, ME, my_hp, later));
            tracker.handle_signals(&[], &idle(), Some(ME), later);
        }
        tracker.follow_time(&idle(), later);
        let is_shown = tracker.effects().any(|e| !e.is_removed());
        assert_eq!(is_shown, expected, "shown while [{conditions}], step {nth}");
        tracker.take_cues();
        let asks = ability_activated_signal_with_source(999, ME, ME, later);
        tracker.handle_signals(&[asks], &idle(), Some(ME), later);
        let starts = shown(&tracker.take_cues()) == ["if"];
        assert_eq!(starts, expected, "starts if [{conditions}], step {nth}");
    }
}

#[test]
fn effect_active_and_missing() {
    let active = "{ type = 'effect_active', effects = [7, 8] }";
    check(
        active,
        &[
            (0, Nothing, false),
            (1, On(7, ALLY, ME), true),
            (2, On(8, ME, ME), true),
            (3, Off(7, ALLY, ME), true),
            (4, Off(8, ME, ME), false),
            (5, On(7, ME, ALLY), false),
            (6, On(9, ME, ME), false),
        ],
    );
    check(
        &format!("{{ type = 'not', condition = {active} }}"),
        &[
            (0, Nothing, true),
            (1, On(7, ME, ME), false),
            (3, On(7, ME, ME), false),
            (5, Off(7, ME, ME), true),
        ],
    );
    check(
        "{ type = 'effect_active', effects = [7], only_mine = true }",
        &[
            (1, On(7, ALLY, ME), false),
            (2, On(7, ME, ME), true),
            (4, Off(7, ME, ME), false),
        ],
    );
    check(
        "{ type = 'effect_active', effects = [7], on = 'target', only_mine = true }",
        &[
            (0, Nothing, false),
            (1, On(7, ME, FOE), false),
            (2, Target(FOE, 90), true),
            (3, Target(OTHER_FOE, 90), false),
            (4, On(7, ALLY, OTHER_FOE), false),
            (5, Target(FOE, 90), true),
            (6, Off(7, ME, FOE), false),
        ],
    );
}

#[test]
fn effect_stacks() {
    let on_me =
        |operator: &str| format!("{{ type = 'effect_stacks', effects = [7], operator = '{operator}', value = 3 }}");
    // At 0 (not on), 1, 3, 4, 2 and 0 stacks
    for (operator, expected) in [
        ("gte", [false, false, true, true, false, false]),
        ("gt", [false, false, false, true, false, false]),
        ("lte", [true, true, true, false, true, true]),
        ("lt", [true, true, false, false, true, true]),
        ("eq", [false, false, true, false, false, false]),
        ("ne", [true, true, false, true, true, true]),
    ] {
        let does = [
            Nothing,
            On(7, ME, ME),
            Stacks(7, ME, ME, 3),
            Stacks(7, ME, ME, 4),
            Stacks(7, ME, ME, 2),
            Off(7, ME, ME),
        ];
        let steps: Vec<_> = (does.into_iter().zip(expected).enumerate())
            .map(|(secs, (step, expected))| (secs as i64 * 2, step, expected))
            .collect();
        check(&on_me(operator), &steps);
    }
    check(
        "{ type = 'effect_stacks', effects = [7, 8], value = 3 }",
        &[
            (0, Stacks(7, ME, ME, 2), false),
            (2, Stacks(8, ME, ME, 2), false),
            (4, Stacks(8, ME, ME, 3), true),
        ],
    );
    check(
        "{ type = 'effect_stacks', effects = [7], only_mine = true, value = 3 }",
        &[(0, Stacks(7, ALLY, ME, 5), false), (2, Stacks(7, ME, ME, 3), true)],
    );
    // Without a target there is no 0 either
    check(
        "{ type = 'effect_stacks', effects = [7], on = 'target', operator = 'lt', value = 2 }",
        &[
            (0, Nothing, false),
            (2, Target(FOE, 90), true),
            (4, Stacks(7, ME, FOE, 2), false),
            (6, Target(OTHER_FOE, 90), true),
        ],
    );
}

#[test]
fn health() {
    check(
        "{ type = 'health', percent = 30.0 }",
        &[
            (0, Nothing, false),
            (5, Hp(ME, 31), false),
            (10, Hp(ME, 30), true),
            (15, Hp(ALLY, 90), true),
            (20, Hp(ME, 60), false),
            (25, Hp(ALLY, 10), false),
        ],
    );
    check(
        "{ type = 'health', operator = 'gte', percent = 80.0 }",
        &[(0, Nothing, true), (5, Hp(ME, 79), false), (10, Hp(ME, 80), true)],
    );
    let of_target = "{ type = 'health', on = 'target', percent = 30.0 }";
    check(
        of_target,
        &[
            (0, Hp(ME, 10), false),
            (5, Target(FOE, 20), true),
            (10, Target(OTHER_FOE, 50), false),
            (15, Hp(OTHER_FOE, 25), true),
            (30, Nothing, true),
            (80, Nothing, false),
        ],
    );
    check(
        &format!("{{ type = 'not', condition = {of_target} }}"),
        &[
            (0, Nothing, false),
            (5, Target(FOE, 50), true),
            (10, Hp(FOE, 20), false),
            (15, Hp(FOE, 50), true),
            (80, Nothing, false),
        ],
    );
}

#[test]
fn ability_used_and_not_used() {
    let used = "{ type = 'ability_used', abilities = [5, 6], within_secs = 10.0 }";
    let steps = [
        (0, Nothing, false),
        (1, Use(4, ME), false),
        (2, Use(5, ALLY), false),
        (3, Use(5, ME), true),
        (12, Nothing, true),
        (14, Nothing, false),
        (15, Use(6, ME), true),
        (20, Use(5, ME), true),
        (29, Nothing, true),
        (31, Nothing, false),
    ];
    check(used, &steps);
    check(
        &format!("{{ type = 'not', condition = {used} }}"),
        &steps.map(|(secs, step, expected)| (secs, step, !expected)),
    );
}

#[test]
fn picks_and_discipline() {
    for (condition, expected) in [
        ("{ type = 'gear', id = 'tactical' }", true),
        ("{ type = 'gear', id = 'other' }", false),
        ("{ type = 'talent', id = 'talent' }", true),
        ("{ type = 'talent', id = 'other' }", false),
        ("{ type = 'discipline', disciplines = ['Arsenal', 'Gunnery'] }", true),
        ("{ type = 'discipline', disciplines = ['Gunnery'] }", false),
    ] {
        check(condition, &[(0, Nothing, expected)]);
        let not = format!("{{ type = 'not', condition = {condition} }}");
        check(&not, &[(0, Nothing, !expected)]);
    }
}

#[test]
fn all_and_any() {
    let effect = "{ type = 'effect_active', effects = [7] }";
    let low = "{ type = 'health', percent = 30.0 }";
    let used = "{ type = 'ability_used', abilities = [5], within_secs = 10.0 }";
    let does = [
        (0, Nothing),
        (5, On(7, ME, ME)),
        (10, Hp(ME, 20)),
        (15, Use(5, ME)),
        (20, Off(7, ME, ME)),
        (24, Hp(ME, 90)),
        (30, Nothing),
    ];
    let expect = |conditions: &str, expected: [bool; 7]| {
        let steps: Vec<_> = (does.into_iter().zip(expected))
            .map(|((secs, step), expected)| (secs, step, expected))
            .collect();
        check(conditions, &steps);
    };
    let all = [false, false, false, true, false, false, false];
    let any = [false, true, true, true, true, true, false];
    let list = format!("{effect}, {low}, {used}");
    expect(&list, all);
    expect(&format!("{{ type = 'all_of', conditions = [{list}] }}"), all);
    expect(&format!("{{ type = 'any_of', conditions = [{list}] }}"), any);
    let none = any.map(|any| !any);
    expect(
        &format!("{{ type = 'not', condition = {{ type = 'any_of', conditions = [{list}] }} }}"),
        none,
    );
    expect(
        &format!(
            "{{ type = 'any_of', conditions = [{{ type = 'gear', id = 'other' }}, {{ type = 'not', condition = {effect} }}] }}"
        ),
        [true, false, false, false, true, true, true],
    );

    // Without a target its health is unknown: that decides nothing by itself
    let of_target = "{ type = 'health', on = 'target', percent = 30.0 }";
    let steps = |alone, both| {
        [
            (0, Nothing, false),
            (5, On(7, ME, ME), alone),
            (10, Target(FOE, 20), true),
            (15, Off(7, ME, ME), both),
        ]
    };
    let any = format!("{{ type = 'any_of', conditions = [{effect}, {of_target}] }}");
    check(&any, &steps(true, true));
    check(&format!("{effect}, {of_target}"), &steps(false, false));
}

#[test]
fn death_takes_effects_away() {
    check(
        "{ type = 'effect_active', effects = [7], on = 'target' }",
        &[
            (0, Target(FOE, 90), false),
            (5, On(7, ME, FOE), true),
            (10, Dies(OTHER_FOE), true),
            (15, Dies(FOE), false),
            (20, Hp(FOE, 100), false),
        ],
    );
}

#[test]
fn my_death_takes_only_what_the_log_says() {
    let active = "{ type = 'effect_active', effects = [7] }";
    check(
        active,
        &[
            (0, On(7, ME, ME), true),
            (5, Dies(ME), true),
            (10, Nothing, true),
            (15, Off(7, ME, ME), false),
        ],
    );
    check(
        active,
        &[
            (0, On(7, ME, ME), true),
            (5, Off(7, ME, ME), false),
            (5, Dies(ME), false),
            (10, Nothing, false),
        ],
    );
}

#[test]
fn zoning_in_keeps_what_was_just_logged_again() {
    let active = "{ type = 'effect_active', effects = [7] }";
    check(
        active,
        &[
            (0, Zone(100), false),
            (5, On(7, ME, ME), true),
            (10, Zone(200), false),
            (20, On(7, ME, ME), true),
            (20, Zone(300), true),
            (30, Nothing, true),
        ],
    );
}

#[test]
fn guard_stays_on_whom_it_was_cast_until_mine_ends() {
    const GUARD: i64 = 1780032015958016;
    let file = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../definitions/effects/tanks.toml"
    ));
    let mut defs = crate::effects::parse_effect_definitions(file).unwrap().effects;
    defs.retain(|def| def.id == "tank_guard");
    defs[0].enabled = true;
    let mut tracker = make_tracker(defs);
    tracker.set_player_context(ME, 0);
    tracker.players.local_discipline = Some(Discipline::Immortal);
    let mut guarded = |secs: i64, step: Do| {
        let signal = match step {
            On(effect, by, on) => effect_applied_signal_with_source(effect, by, on, at_second(secs)),
            Off(effect, by, on) => effect_removed_signal_with_source(effect, by, on, at_second(secs)),
            _ => unreachable!(),
        };
        tracker.handle_batch(&[signal], &idle());
        (tracker.effects().filter(|e| !e.is_removed()))
            .map(|e| e.target_entity_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(guarded(0, On(GUARD, ALLY, ME)), [0i64; 0], "someone guards me");
    assert_eq!(guarded(1, On(GUARD, ME, ALLY)), [ALLY]);
    assert_eq!(guarded(1, On(GUARD, ME, ME)), [ALLY]);
    // In and out of range
    assert_eq!(guarded(20, On(GUARD, ME, ALLY)), [ALLY]);
    assert_eq!(guarded(30, Off(GUARD, ME, ALLY)), [ALLY]);
    assert_eq!(guarded(40, Off(GUARD, ME, ALLY)), [ALLY]);
    assert_eq!(guarded(40, Off(GUARD, ME, ME)), [0i64; 0]);
    assert_eq!(guarded(40, On(GUARD, ME, 3)), [3]);
    assert_eq!(guarded(50, Off(GUARD, ALLY, ME)), [3]);
    assert_eq!(guarded(60, Off(GUARD, ME, ME)), [0i64; 0]);
}
