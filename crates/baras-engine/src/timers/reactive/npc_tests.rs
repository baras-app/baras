//! Rust twins of the offline sim's tests (same inputs, same numbers).

use std::sync::Arc;

use serde_json::{Value, json};

use super::data::NpcData;
use super::npc::{NpcModel, Prediction};

const A: i64 = 1;
const B: i64 = 2;
const H: i64 = 3;
const R: i64 = 4;
const X: i64 = 5;
const Q: i64 = 6;

fn ab(id: i64, prio: i32, cd: f64) -> Value {
    json!({"id": id, "prio": prio, "cd": cd, "lockout": 1.5})
}

fn with(mut ability: Value, extra: Value) -> Value {
    for (k, v) in extra.as_object().unwrap() {
        ability[k] = v.clone();
    }
    ability
}

fn started(npc: Value) -> NpcModel {
    let data: NpcData = serde_json::from_value(npc).unwrap();
    let mut model = NpcModel::new(Arc::new(data), false);
    model.start(0.0);
    model
}

fn time(model: &mut NpcModel, ability: i64, now: f64) -> Option<f64> {
    model.predict(ability, now, 100.0).unwrap().time
}

fn tagged(tag: &str, duration: f64, extra: Value) -> Value {
    with(json!({"effect": 9, "tags": [tag], "duration": duration}), extra)
}

fn blocked_by(tag: &str) -> Value {
    json!({"tags": {"requires": [], "blocked": [{"tag": tag, "on": "caster", "count": 1}]}})
}

#[test]
fn cooldown_only() {
    let mut m = started(json!({"abilities": [ab(A, 50, 30.0)]}));
    m.on_cast(0.0, A, 100.0);
    assert_eq!(time(&mut m, A, 1.0), Some(30.0));
}

#[test]
fn busy_pushes() {
    let mut m = started(json!({"abilities": [ab(A, 50, 30.0), with(ab(B, 10, 60.0), json!({"lockout": 3.0}))]}));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(29.0, B, 100.0);
    assert_eq!(time(&mut m, A, 29.0), Some(32.0));
}

#[test]
fn higher_priority_pushes() {
    let mut m = started(json!({"abilities": [ab(A, 50, 30.0), with(ab(H, 90, 30.0), json!({"lockout": 3.0}))]}));
    m.on_cast(0.0, H, 100.0);
    m.on_cast(0.0, A, 100.0);
    assert_eq!(time(&mut m, A, 5.0), Some(33.0));
}

#[test]
fn higher_priority_done_before_ready_does_not_push() {
    // H is ready at 25 and done at 28, before A is ready at 30 (Chest Laser before a burn barrage)
    let mut m = started(json!({"abilities": [ab(A, 50, 30.0), with(ab(H, 90, 20.0), json!({"lockout": 3.0}))]}));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(5.0, H, 100.0);
    assert_eq!(time(&mut m, A, 10.0), Some(30.0));
}

#[test]
fn higher_priority_overlapping_ready_pushes_by_the_overlap() {
    // H goes at 29 and holds to 32: A waits until 32, not 30 + 3
    let mut m = started(json!({"abilities": [ab(A, 50, 30.0), with(ab(H, 90, 24.0), json!({"lockout": 3.0}))]}));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(5.0, H, 100.0);
    assert_eq!(time(&mut m, A, 10.0), Some(32.0));
}

#[test]
fn stage_gate_none() {
    let mut m = started(json!({
        "abilities": [with(ab(A, 50, 30.0), json!({"stages": [4]}))],
        "rules": [{"on": {"kind": "combat_start"}, "steps": [{"stage": 2}]}],
    }));
    assert_eq!(time(&mut m, A, 1.0), None);
}

#[test]
fn override_cancels() {
    let npc = |cd: f64| {
        json!({
            "abilities": [with(ab(A, 50, cd), json!({"stages": [4]})), ab(X, 10, 0.0)],
            "rules": [{"on": {"kind": "cast", "ability": X, "delay": 0.0}, "steps": [{"stage": 4}, {"wait": 5.0}, {"stage": 2}]}],
        })
    };
    let mut late = started(npc(12.5));
    late.on_cast(0.0, A, 100.0);
    late.on_cast(5.0, X, 100.0);
    assert_eq!(time(&mut late, A, 5.0), None);
    let mut early = started(npc(5.0));
    early.on_cast(0.0, A, 100.0);
    early.on_cast(5.0, X, 100.0);
    assert_eq!(time(&mut early, A, 5.0), Some(6.5));
}

#[test]
fn cast_time_ability_without_gcd_holds_only_for_its_cast() {
    let cast = with(ab(A, 50, 15.0), json!({"cast": 1.0, "gcd_missing": true}));
    let mut m = started(json!({"abilities": [cast, ab(B, 10, 20.0)]}));
    m.on_cast(10.0, A, 100.0);
    assert_eq!(time(&mut m, B, 10.0), Some(11.0));
}

#[test]
fn cast_applies_hidden_blocker() {
    // two effects share one log id but keep their own tag and duration
    let trail = with(ab(A, 70, 30.0), blocked_by("delay"));
    let aberration = with(with(ab(H, 90, 73.0), json!({"lockout": 4.0})), blocked_by("inhibit"));
    let mut m = started(json!({
        "abilities": [trail, aberration, ab(B, 100, 3600.0)],
        "tag_effects": [tagged("delay", 15.0, json!({"cast": B, "offset": 1.5})),
                        tagged("inhibit", 22.0, json!({"cast": B, "offset": 1.5}))],
    }));
    m.on_cast(100.0, B, 100.0);
    assert_eq!(time(&mut m, A, 100.0), Some(116.5)); // not pushed: the higher priority is locked to 123.5
    assert_eq!(time(&mut m, H, 100.0), Some(123.5));
}

#[test]
fn channel_ended_early_frees_the_caster_and_applies_blocker() {
    let resonance = with(ab(R, 98, 3600.0), json!({"channel": 125.0, "end_gcd": 4.0}));
    let heave = with(ab(A, 96, 30.0), blocked_by("heave_blocker"));
    let mut m = started(json!({
        "abilities": [resonance, heave, ab(B, 40, 15.0)],
        "tag_effects": [tagged("heave_blocker", 25.0, json!({"after": R}))],
    }));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(200.0, R, 100.0);
    assert_eq!(time(&mut m, B, 200.0), Some(326.5)); // channel end, then the higher-priority Heave
    m.on_effect(240.0, false, R, 100.0);
    assert_eq!(time(&mut m, B, 240.0), Some(244.0));
    assert_eq!(time(&mut m, A, 240.0), Some(265.0));
}

#[test]
fn end_effect_removal_cuts_the_channel_short() {
    // Monolith: the rift channel's own effect is never removed; Taunt Immunity (Q) is, at its end
    let rift = with(ab(R, 960, 60.0), json!({"channel": 20.0, "end_effect": Q}));
    let mut m = started(json!({"abilities": [rift, ab(B, 40, 15.0)]}));
    m.on_cast(10.0, R, 100.0);
    assert_eq!(time(&mut m, B, 10.0), Some(30.0));
    m.on_effect(18.0, false, Q, 100.0);
    assert_eq!(time(&mut m, B, 18.0), Some(18.0));
}

#[test]
fn cast_stage_inference_for_stages_no_rule_sets() {
    // one exported rule (stage 8), but the fight stage 7 rides an unlogged change
    let mut m = started(json!({
        "abilities": [with(ab(A, 50, 30.0), json!({"stages": [7]})), ab(B, 90, 3600.0),
                      with(ab(X, 40, 15.0), json!({"stages": [8]}))],
        "rules": [{"on": {"kind": "cast", "ability": B}, "steps": [{"stage": 8}]}],
    }));
    m.on_cast(10.0, A, 100.0);
    assert_eq!(m.stage(), 7);
    m.on_cast(20.0, X, 100.0);
    assert_eq!(m.stage(), 7);
}

#[test]
fn mode_from_combat_start_and_clock() {
    let mode = |need: &str| json!({"tags": {"requires": [{"tag": need, "on": "caster"}], "blocked": [{"tag": "burn", "on": "caster"}]}});
    let mut m = started(json!({
        "abilities": [with(ab(A, 800, 8.0), mode("melee")), with(ab(B, 800, 15.0), mode("ranged"))],
        "tag_effects": [{"effect": 90, "tags": ["melee"], "duration": 60.0, "at_start": true, "then": 93},
                        {"effect": 93, "tags": ["ranged"], "duration": 60.0, "then": 90},
                        {"effect": 44, "tags": ["burn"]}],
    }));
    assert_eq!(time(&mut m, A, 1.0), Some(1.0)); // melee at start
    assert_eq!(time(&mut m, B, 1.0), Some(60.0)); // ranged when the melee clock runs out
    m.on_effect(60.8, false, 90, 100.0);
    m.on_effect(60.8, true, 93, 100.0);
    assert_eq!(time(&mut m, B, 61.0), Some(61.0));
    assert_eq!(time(&mut m, A, 61.0), Some(120.8)); // back to melee 60s after the logged switch
}

/// Corruptor Zero's mode clock, whose switch keeps him busy 1.5s; `extra` abilities need no mode
fn switching(extra: &[Value]) -> NpcModel {
    let mode = |need: &str| json!({"tags": {"requires": [{"tag": need, "on": "caster"}], "blocked": [{"tag": "burn", "on": "caster"}]}});
    let mut abilities = vec![
        with(ab(A, 800, 8.0), mode("melee")),
        with(ab(B, 800, 15.0), mode("ranged")),
    ];
    abilities.extend_from_slice(extra);
    started(json!({
        "abilities": abilities,
        "tag_effects": [{"effect": 90, "tags": ["melee"], "duration": 60.0, "at_start": true, "then": 93, "expire_gcd": 1.5},
                        {"effect": 93, "tags": ["ranged"], "duration": 60.0, "then": 90, "expire_gcd": 1.5},
                        {"effect": 44, "tags": ["burn"]}],
    }))
}

#[test]
fn projected_mode_switch_keeps_him_busy() {
    assert_eq!(time(&mut switching(&[]), B, 1.0), Some(61.5)); // ranged at 60, then the switch's 1.5s
}

#[test]
fn logged_mode_switch_keeps_him_busy() {
    let mut m = switching(&[]);
    assert!(m.on_effect(61.4, true, 93, 100.0)); // the log writes the new mode first
    m.on_effect(61.4, false, 90, 100.0);
    assert_eq!(time(&mut m, B, 61.5), Some(62.9));
    assert_eq!(time(&mut m, A, 61.5), Some(122.9)); // back to melee at 121.4, busy again
}

#[test]
fn ability_ready_inside_the_switch_waits() {
    let mut m = switching(&[ab(R, 900, 60.0)]); // no mode needed, ready at 60.5
    m.on_cast(0.5, R, 100.0);
    assert_eq!(time(&mut m, R, 1.0), Some(61.5));
}

#[test]
fn equal_priority_out_of_its_mode_does_not_contest() {
    // Massive Slam (melee) and Chest Laser (ranged) share a priority; the slam cannot go in ranged mode
    let mut m = switching(&[]);
    assert_eq!(
        m.predict(B, 1.0, 100.0),
        Some(Prediction {
            time: Some(61.5),
            contested: false,
            tied: false,
            rivals: 0,
        })
    );
}

#[test]
fn burn_is_not_a_switch() {
    let mut m = switching(&[ab(R, 100, 9.0)]);
    m.on_cast(90.0, R, 100.0);
    m.on_effect(99.0, true, 44, 30.0);
    assert_eq!(time(&mut m, R, 99.0), Some(99.0));
}

#[test]
fn shared_cooldown_is_the_first_timer_spec() {
    let mut m = started(json!({"abilities": [
        with(ab(A, 50, 30.0), json!({"shared": ["timer", "group"]})),
        with(ab(B, 50, 30.0), json!({"shared": ["timer"]})),
        with(ab(H, 40, 30.0), json!({"shared": ["own_h", "group"]})), // a common later spec alone does not share
    ]}));
    m.on_cast(0.0, A, 100.0);
    assert_eq!(time(&mut m, B, 1.0), Some(30.0));
    assert_eq!(time(&mut m, H, 1.0), Some(1.5));
}

#[test]
fn scripted_cooldown_of_fifteen_minutes_is_locked_and_never_pushes() {
    let mut m = started(json!({"abilities": [ab(H, 1000, 9000.0), ab(A, 50, 10.0)]}));
    assert_eq!(time(&mut m, H, 0.0), None);
    m.on_cast(0.0, A, 100.0);
    assert_eq!(time(&mut m, A, 1.0), Some(10.0));
}

#[test]
fn hp_condition_on_a_rotation_ability() {
    let mut m = started(json!({"abilities": [with(ab(A, 50, 36.0), json!({"hp": {"op": "lte", "value": 98.0}}))]}));
    assert_eq!(m.predict(A, 0.0, 100.0).unwrap().time, None);
    assert_eq!(m.predict(A, 5.0, 97.0).unwrap().time, Some(5.0));
    m.on_cast(5.0, A, 97.0);
    assert_eq!(m.predict(A, 6.0, 90.0).unwrap().time, Some(41.0));
}

#[test]
fn group_cooldown_spaces_its_members() {
    let group = json!({"group": "g", "group_cd": 9.0});
    let mut m = started(json!({"abilities": [
        with(ab(A, 60, 18.0), group.clone()),
        with(with(ab(B, 50, 15.0), json!({"cast": 1.5, "lockout": 3.0})), group),
    ]}));
    m.on_cast(0.0, A, 100.0);
    assert_eq!(time(&mut m, B, 1.0), Some(9.0));
    m.on_cast(9.0, B, 100.0);
    assert_eq!(time(&mut m, A, 10.0), Some(19.5));
    assert_eq!(time(&mut m, B, 10.0), Some(28.5)); // after the next A (19.5) and the group again
}

#[test]
fn health_conditioned_group_member_still_pushes_its_group() {
    let group = json!({"group": "g", "group_cd": 9.0});
    let mut m = started(json!({"abilities": [
        with(with(ab(A, 60, 18.0), group.clone()), json!({"hp": {"op": "lt", "value": 98.0}})),
        with(with(ab(B, 50, 15.0), json!({"cast": 1.5, "lockout": 3.0})), group),
        ab(H, 40, 5.0),
    ]}));
    assert_eq!(m.predict(A, 0.0, 50.0).unwrap().time, Some(0.0));
    assert_eq!(m.predict(B, 0.0, 50.0).unwrap().time, Some(9.0));
    // A's "below 98%" passes at 50%: A (1.5) and B (3.0) both push
    assert_eq!(m.predict(H, 0.0, 50.0).unwrap().time, Some(4.5));
}

#[test]
fn health_test_met_now_pushes() {
    // Revan's Force Wield (below 96%) goes before Trail of Agony on floors 2 and 3
    let wield = |op: &str| {
        with(
            ab(B, 72, 60.0),
            json!({"channel": 1.4, "gcd_missing": true, "hp": {"op": op, "value": 96.0}}),
        )
    };
    let trail = ab(A, 70, 30.0);
    for (op, hp, want) in [
        ("lt", 50.0, 31.5),
        ("lt", 99.0, 30.0),
        ("gt", 99.0, 31.5),
        ("gt", 50.0, 30.0),
    ] {
        let mut m = started(json!({"abilities": [trail.clone(), wield(op)]}));
        m.on_cast(0.0, A, hp);
        assert_eq!(m.predict(A, 1.0, hp).unwrap().time, Some(want), "{op} at {hp}");
    }
}

#[test]
fn add_death_fires_a_rule() {
    let rules = json!([
        {"on": {"kind": "spawn"}, "steps": [{"stage": 10}]},
        {"on": {"kind": "npc_death", "npcs": [77]}, "steps": [{"stage": 1}, {"wait": 10.0}, {"stage": 2}]},
    ]);
    let mut m = started(json!({"abilities": [
        with(ab(A, 60, 6.0), json!({"stages": [1, 2]})),
        with(ab(B, 70, 20.0), json!({"stages": [2]})),
    ], "rules": rules}));
    assert_eq!(time(&mut m, A, 0.0), None);
    m.on_npc_death(5.0, 99, 100.0);
    assert_eq!(time(&mut m, A, 5.0), None);
    m.on_npc_death(6.0, 77, 100.0);
    assert_eq!(time(&mut m, A, 6.0), Some(6.0));
    assert_eq!(time(&mut m, B, 6.0), Some(16.0));
}

#[test]
fn cast_passing_over_a_new_stage_ability_delays_the_stage_clock() {
    let staged = |a: Value, stages: Value| with(a, json!({"stages": stages}));
    let mut m = started(json!({
        "abilities": [staged(ab(A, 50, 3.0), json!([1, 2, 3])), staged(ab(B, 60, 15.0), json!([2, 3])), staged(ab(H, 80, 20.0), json!([3]))],
        "rules": [{"on": {"kind": "combat_start"}, "steps": [{"stage": 1}, {"wait": 5.0}, {"stage": 2}, {"wait": 10.0}, {"stage": 3}]}],
    }));
    m.on_cast(4.6, A, 100.0);
    assert_eq!(time(&mut m, B, 4.6), Some(6.1));
    m.on_cast(6.1, A, 100.0); // the filler again: stage 2 had not begun at 6.1
    assert_eq!(m.stage(), 1);
    assert_eq!(time(&mut m, B, 6.1), Some(7.6));
    assert_eq!(time(&mut m, H, 6.1), Some(16.11)); // the later step moved with it
    m.on_cast(7.6, B, 100.0);
    assert_eq!(m.stage(), 2);
    m.on_cast(12.0, A, 100.0); // long after the step: no evidence about the clock
    assert_eq!(m.stage(), 2);
}

// ─── Forward play ────────────────────────────────────────────────────────────

/// H (90) is ready at 2, B (80) and A (50) at 0; H and B hold 3s each
fn chain(forward: bool, extra: &[Value], rules: Value) -> NpcModel {
    chain_in(json!(forward), false, extra, rules)
}

fn chain_in(forward: Value, master: bool, extra: &[Value], rules: Value) -> NpcModel {
    let mut abilities = vec![
        ab(A, 50, 30.0),
        with(ab(B, 80, 30.0), json!({"lockout": 3.0})),
        with(ab(H, 90, 10.0), json!({"lockout": 3.0})),
    ];
    abilities.extend_from_slice(extra);
    let npc = json!({"abilities": abilities, "rules": rules, "forward": forward});
    let mut m = NpcModel::new(Arc::new(serde_json::from_value(npc).unwrap()), master);
    m.start(0.0);
    m.on_cast(-8.0, H, 100.0);
    m
}

#[test]
fn forward_master_only_plays_on_master() {
    let mut on = chain_in(json!("master"), true, &[], json!([]));
    let mut off = chain_in(json!("master"), false, &[], json!([]));
    assert_eq!((time(&mut on, A, 0.0), time(&mut off, A, 0.0)), (Some(6.0), Some(3.0)));
}

#[test]
fn forward_conditional_rival_above_is_played() {
    // Q (95) is usable only within 10s of B: B goes at 0, Q right after it, then H, then A
    let q = with(ab(Q, 95, 30.0), json!({"requires": {"ability": B, "window": 10.0}}));
    let mut m = chain(true, &[q], json!([]));
    assert_eq!(time(&mut m, A, 0.0), Some(7.5));
}

#[test]
fn gated_ability_waits_for_its_group_unless_the_gate_is_a_member() {
    // Tyrans: Simplification (Q) needs its marker (B) within 10s and shares a group with Inferno (A);
    // a marker inside the group lock opens a window that closes unused
    let group = json!({"group": "g", "group_cd": 15.0});
    let q = |g: Value| {
        with(
            with(ab(Q, 110, 20.0), json!({"requires": {"ability": B, "window": 10.0}})),
            g,
        )
    };
    let mut m = started(json!({"abilities": [
        q(group.clone()), ab(B, 109, 20.0), with(with(ab(A, 100, 24.0), json!({"cast": 2.0})), group.clone()),
    ]}));
    m.on_cast(0.0, A, 100.0); // group free at 17
    m.on_cast(4.5, B, 100.0); // window to 14.5
    assert_eq!(time(&mut m, Q, 5.0), Some(26.0)); // after the next marker (24.5 + its hold), past the lock
    // gate in the same group: its own cast must not lock what it opens
    let gated = json!({"group": "g", "group_cd": 15.0});
    let mut m = started(json!({"abilities": [q(gated.clone()), with(ab(B, 109, 20.0), gated)]}));
    m.on_cast(0.0, B, 100.0);
    assert_eq!(time(&mut m, Q, 1.0), Some(1.5));
}

#[test]
fn forward_equal_priorities_in_different_modes_are_not_twins() {
    // B (melee) and R (ranged) share 80 with different holds, but are never both usable
    let need = |tag: &str| json!({"tags": {"requires": [{"tag": tag, "on": "caster"}], "blocked": []}});
    let modes = json!([
        {"effect": 90, "tags": ["melee"], "duration": 60.0, "at_start": true, "then": 93},
        {"effect": 93, "tags": ["ranged"], "duration": 60.0, "then": 90},
    ]);
    let mut m = started(json!({
        "abilities": [
            ab(A, 50, 30.0),
            with(with(ab(B, 80, 30.0), json!({"lockout": 3.0})), need("melee")),
            with(ab(H, 90, 10.0), json!({"lockout": 3.0})),
            with(with(ab(R, 80, 15.0), json!({"channel": 4.0})), need("ranged")),
        ],
        "forward": true,
        "tag_effects": modes,
    }));
    m.on_cast(-8.0, H, 100.0);
    assert_eq!(time(&mut m, A, 0.0), Some(6.0));
}

#[test]
fn forward_off_gcd_goes_inside_a_long_hold() {
    // Kell Dragon: the charge clone (A, off-GCD) goes 1.5s into Vomit Pool's 3s lockout (B); the next
    // pick (Leap Slam, X) stays at the lockout's end
    let mut m = started(json!({
        "abilities": [
            with(ab(A, 150, 40.0), json!({"off_gcd": true})),
            with(ab(B, 90, 10.0), json!({"lockout": 3.0})),
            ab(X, 80, 15.0),
        ],
        "forward": true,
    }));
    m.on_cast(-2.0, A, 100.0);
    m.on_cast(37.0, B, 100.0);
    assert_eq!(time(&mut m, A, 37.0), Some(38.5));
    assert_eq!(time(&mut m, X, 37.0), Some(40.0));
}

#[test]
fn forward_off_by_default_keeps_one_pass() {
    let mut m = chain(false, &[], json!([]));
    assert_eq!(time(&mut m, A, 0.0), Some(3.0));
}

#[test]
fn forward_higher_priority_ready_mid_chain_goes_first() {
    let mut m = chain(true, &[], json!([]));
    assert_eq!(
        m.predict(A, 0.0, 100.0),
        Some(Prediction {
            time: Some(6.0),
            contested: false,
            tied: false,
            rivals: 0,
        })
    );
}

#[test]
fn forward_twin_above_falls_back_to_one_pass() {
    let twin = with(ab(X, 80, 30.0), json!({"lockout": 3.0}));
    let on = chain(true, std::slice::from_ref(&twin), json!([])).predict(A, 0.0, 100.0);
    let off = chain(false, &[twin], json!([])).predict(A, 0.0, 100.0);
    assert_eq!(on, off);
}

#[test]
fn forward_stage_moving_cast_ahead_gives_no_time() {
    let rule = json!([{"on": {"kind": "cast", "ability": B}, "steps": [{"stage": 2}]}]);
    let mut m = chain(true, &[], rule);
    assert_eq!(time(&mut m, A, 0.0), None);
}

#[test]
fn forward_mode_paced_ability_takes_turns() {
    // W has no cooldown and is usable only inside a 4s mode from combat start: three turns, then A
    let w = with(
        ab(R, 90, 0.0),
        json!({"tags": {"requires": [{"tag": "m", "on": "caster"}], "blocked": []}}),
    );
    let mut m = started(json!({
        "abilities": [ab(A, 50, 30.0), w],
        "forward": true,
        "tag_effects": [tagged("m", 4.0, json!({"at_start": true}))],
    }));
    assert_eq!(time(&mut m, A, 0.0), Some(4.5));
}

// ─── Stage openers ──────────────────────────────────────────────────────────

/// Revan, floor 2: the setup cast (stage 4) is followed by Shatter and Bloodfury, once-a-fight
/// abilities (cd 3600) of that stage with no GCD of their own, then Heave (log: setup +5.7)
fn opener_npc() -> NpcModel {
    let heave = with(ab(A, 96, 30.0), json!({"lockout": 3.0, "stages": [1, 4]}));
    let setup = with(ab(B, 100, 3600.0), json!({"lockout": 3.0, "stages": [4]}));
    let shatter = with(
        ab(R, 99, 3600.0),
        json!({"cast": 1.0, "gcd_missing": true, "stages": [4]}),
    );
    let bloodfury = with(
        ab(H, 97, 3600.0),
        json!({"cast": 1.5, "gcd_missing": true, "stages": [4, 7]}),
    );
    let script_only = ab(X, 98, 3600.0); // no stage list: only a script casts it
    started(json!({"abilities": [heave, setup, shatter, bloodfury, script_only]}))
}

#[test]
fn stage_openers_go_first_once() {
    let mut m = opener_npc();
    m.on_cast(100.0, B, 100.0);
    assert_eq!(time(&mut m, A, 100.0), Some(105.5));
    m.on_cast(103.1, R, 100.0);
    assert_eq!(time(&mut m, A, 103.2), Some(105.6));
    m.on_cast(104.1, H, 100.0);
    assert_eq!(time(&mut m, A, 104.2), Some(105.6)); // both used: nothing left ahead of Heave
}

#[test]
fn equal_priority_once_a_fight_twins_are_a_choice_not_openers() {
    // Soa's Final Hurl Target: many variants, same priority and stages, one is cast
    let mind_trap = with(ab(A, 320, 18.0), json!({"stages": [6]}));
    let hurl = |id: i64| with(ab(id, 1000, 3600.0), json!({"stages": [6, 7, 8]}));
    let mut m = started(json!({
        "abilities": [mind_trap, hurl(R), hurl(H), ab(B, 900, 3600.0)],
        "rules": [{"on": {"kind": "combat_start"}, "steps": [{"stage": 6}]}],
    }));
    m.on_cast(10.0, A, 100.0);
    assert_eq!(time(&mut m, A, 10.0), Some(28.0));
}

#[test]
fn a_higher_rival_ready_within_one_swing_of_an_idle_slot_is_a_near_tie() {
    // Revan: Force Bond ends, Overcharge is up 0.3s before Trail of Agony: either may go first
    let trail = with(ab(B, 70, 30.0), json!({"cast": 2.0, "gcd_missing": true}));
    for (filler, tied) in [(true, true), (false, false)] {
        let mut abilities = vec![ab(A, 40, 15.0), trail.clone()];
        if filler {
            abilities.push(ab(X, 10, 0.0));
        }
        let mut m = started(json!({ "abilities": abilities }));
        m.on_cast(0.0, B, 100.0);
        m.on_cast(16.7, A, 100.0);
        m.on_cast(29.0, X, 100.0);
        let p = m.predict(A, 30.0, 100.0).unwrap();
        assert_eq!(
            (p.time, p.contested, p.tied),
            (Some(31.7), false, tied),
            "filler {filler}"
        );
    }
}

#[test]
fn barrage_gate_holds_for_the_window_until_the_stage_leaves() {
    // XRR-3: Allow Missile Attack opens a 9s hidden barrage that outranks everything; its logged side
    // (Groundfire, not picked by priority) comes every 0.3s and must not push past the window
    const G: i64 = 7;
    const BARRAGE: i64 = 8;
    const GROUNDFIRE: i64 = 9;
    let mut m = started(json!({
        "abilities": [
            with(ab(A, 50, 10.0), json!({"stages": [4, 5]})),
            with(ab(G, 110, 40.0), json!({"stages": [5]})),
            with(ab(BARRAGE, 120, 0.0), json!({"stages": [5], "lockout": 0.25, "hidden": true,
                "requires": {"ability": G, "window": 9.0}})),
            with(ab(H, 1000, 3000.0), json!({"gate": "hp"})),
            {"id": GROUNDFIRE, "cd": 0.0},
        ],
        "rules": [
            {"on": {"kind": "combat_start"}, "steps": [{"stage": 5}]},
            {"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 4}]},
        ],
    }));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(15.0, G, 100.0);
    m.on_cast(16.5, GROUNDFIRE, 100.0);
    m.on_cast(16.8, GROUNDFIRE, 100.0);
    assert_eq!(time(&mut m, A, 17.0), Some(24.25));
    // health phase: stage 4 has no barrage, the window is over; the gate takes its own turn
    m.on_cast(18.0, H, 100.0);
    assert_eq!(time(&mut m, A, 18.0), Some(19.5));
}

// ─── Cooldown steps and equal-priority ties (Propagator Core XR-53) ──────────

#[test]
fn cooldown_step_sets_the_opening_order_and_a_cast_clears_it() {
    // combat start sets a cooldown table; after its cast an ability runs its own cooldown again
    let mut m = started(json!({
        "forward": true,
        "abilities": [ab(A, 50, 30.0), ab(B, 30, 20.0)],
        "rules": [{"on": {"kind": "combat_start"}, "steps": [{"cooldowns": {"1": 2.0, "2": 0.0}}]}],
    }));
    assert_eq!(time(&mut m, B, 0.0), Some(0.0));
    assert_eq!(time(&mut m, A, 0.0), Some(2.0));
    m.on_cast(0.0, B, 100.0);
    m.on_cast(2.0, A, 100.0);
    assert_eq!(time(&mut m, A, 2.0), Some(32.0));
}

#[test]
fn locked_ability_is_freed_by_a_reset_and_locked_again_after_its_cast() {
    // XR-53: Hungering Bite (R) is locked at combat start; its hidden root (A) resets it
    let mut m = started(json!({
        "forward": true,
        "abilities": [with(ab(A, 20, 22.5), json!({"lockout": 0.1})), ab(R, 40, 9999.0), ab(B, 20, 60.0)],
        "rules": [
            {"on": {"kind": "combat_start"}, "steps": [{"cooldowns": {"4": null}}]},
            {"on": {"kind": "cast", "ability": A}, "steps": [{"reset": [R]}]},
        ],
    }));
    assert_eq!(time(&mut m, R, 0.0), None);
    m.on_cast(5.0, A, 100.0);
    assert_eq!(time(&mut m, R, 5.0), Some(5.1));
    m.on_cast(5.1, R, 100.0);
    assert_eq!(time(&mut m, R, 6.0), None);
    // forward play frees it again at the root's next turn: B's bar waits behind root and bite
    m.on_cast(6.6, B, 100.0);
    assert_eq!(time(&mut m, B, 60.0), Some(66.6));
}

#[test]
fn future_cooldown_step_is_seen_by_forward_play() {
    // a cast rule returns to stage 1 after 30s and sets the table then (Recovery Protocol)
    let mut m = started(json!({
        "forward": true,
        "abilities": [with(ab(A, 50, 30.0), json!({"stages": [1]})), {"id": Q, "cd": 9999.0, "stages": [2]}],
        "rules": [
            {"on": {"kind": "combat_start"}, "steps": [{"wait": 120.0}, {"stage": 2}]},
            {"on": {"kind": "cast", "ability": Q, "delay": 30.0}, "steps": [{"stage": 1}, {"cooldowns": {"1": 2.0}}]},
        ],
    }));
    m.on_cast(100.0, A, 100.0);
    // the next cast would fall in stage 2 and nothing returns to stage 1 yet
    assert_eq!(time(&mut m, A, 101.0), None);
    m.on_cast(131.0, Q, 100.0);
    assert_eq!(time(&mut m, A, 131.0), Some(163.0));
}

#[test]
fn equal_priority_tie_is_played_as_won_and_counts_its_rivals() {
    let npc = |ties: bool| {
        json!({
            "forward": true, "ties": ties,
            "abilities": [ab(A, 20, 20.0), ab(B, 20, 25.0), ab(X, 20, 60.0), ab(H, 50, 30.0)],
        })
    };
    let mut m = started(npc(true));
    m.on_cast(0.0, H, 100.0);
    m.on_cast(1.5, A, 100.0);
    m.on_cast(3.0, B, 100.0);
    m.on_cast(4.5, X, 100.0);
    // A alone at 21.5; B comes ready at 28.0 with nothing else; H at 30 goes before the 60s one
    let a = m.predict(A, 6.0, 100.0).unwrap();
    assert_eq!((a.time, a.rivals, a.contested), (Some(21.5), 0, false));
    // both off cooldown and the boss busy until 40: each takes the slot in its own forecast, one rival
    m.on_cast(38.5, H, 100.0);
    let (a, b) = (m.predict(A, 39.0, 100.0).unwrap(), m.predict(B, 39.0, 100.0).unwrap());
    assert_eq!((a.time, a.rivals), (Some(40.0), 1));
    assert_eq!((b.time, b.rivals), (Some(40.0), 1));
    // without `ties` the same slot is contested and the bar keeps its static length
    let mut plain = started(npc(false));
    for (t, id) in [(0.0, H), (1.5, A), (3.0, B), (4.5, X), (38.5, H)] {
        plain.on_cast(t, id, 100.0);
    }
    assert!(plain.predict(A, 39.0, 100.0).unwrap().contested);
}

#[test]
fn idle_turn_starts_late_by_the_measured_delay() {
    let mut m = started(json!({"forward": true, "idle_delay": 0.5, "abilities": [ab(A, 50, 30.0), ab(B, 20, 10.0)]}));
    m.on_cast(0.0, A, 100.0);
    m.on_cast(1.5, B, 100.0);
    // B comes off cooldown at 11.5 in an idle gap
    assert_eq!(time(&mut m, B, 3.0), Some(12.0));
    // A is ready at 30; B's turn at 22.0 is long over
    assert_eq!(time(&mut m, A, 3.0), Some(30.5));
}

#[test]
fn off_gcd_ability_skips_a_long_gcd_but_not_a_channel() {
    // Ruugar: Hostage's 8s GCD holds Dart, not Land Mine (no GCD field); Cull's channel holds both
    let mut m = started(json!({"abilities": [
        with(ab(A, 30, 10.0), json!({"off_gcd": true})),
        ab(B, 40, 10.0),
        with(ab(H, 10, 60.0), json!({"lockout": 8.0})),
        with(ab(X, 20, 20.0), json!({"channel": 3.0})),
    ]}));
    m.on_cast(0.0, H, 100.0);
    assert_eq!(time(&mut m, A, 0.0), Some(1.5));
    assert_eq!(time(&mut m, B, 0.0), Some(8.0));
    m.on_cast(25.0, B, 100.0); // on cooldown past the channel's end: no push
    m.on_cast(30.0, X, 100.0);
    assert_eq!(time(&mut m, A, 30.0), Some(33.0));
}

#[test]
fn cd_mod_shortens_next_cast_once() {
    let mut m = started(json!({
        "abilities": [ab(A, 50, 30.0)],
        "tag_effects": [{"effect": 9, "cast": X, "cd_mod": {"ability": A, "secs": -10.0}}],
    }));
    m.on_cast(5.0, X, 100.0);
    m.on_cast(10.0, A, 100.0);
    assert_eq!(time(&mut m, A, 11.0), Some(30.0));
    m.on_cast(30.0, A, 100.0);
    assert_eq!(time(&mut m, A, 31.0), Some(60.0));
}

#[test]
fn stacking_tag_gates_by_charges() {
    // Raptus: each challenge spin end adds a health_50 charge; Driving Thrust needs two
    let needs =
        |count: u32| json!({"tags": {"requires": [{"tag": "h", "on": "caster", "count": count}], "blocked": []}});
    let mut m = started(json!({
        "abilities": [with(ab(A, 50, 15.0), needs(2)), with(ab(B, 40, 20.0), needs(1))],
        "tag_effects": [tagged("h", 0.0, json!({"after": 7, "stacks": 3}))],
    }));
    assert_eq!(time(&mut m, A, 1.0), None);
    m.on_effect(10.0, false, 7, 100.0);
    assert_eq!(time(&mut m, B, 10.0), Some(10.0));
    assert_eq!(time(&mut m, A, 10.0), None);
    m.on_effect(50.0, false, 7, 100.0);
    assert_eq!(time(&mut m, A, 50.0), Some(50.0));
}

#[test]
fn effect_end_ends_mode_and_holds() {
    // Raptus: Phase 3 (avoid_mode) has no logged end; the challenge spin's end shows it is gone and holds 3s
    let swing = with(ab(A, 50, 10.0), blocked_by("avoid"));
    let spin = with(ab(B, 10, 65.0), json!({"cast": 3.0, "end_gcd": 3.0}));
    let mut m = started(json!({
        "abilities": [swing, spin],
        "tag_effects": [tagged("avoid", 0.0, json!({"cast": Q, "offset": 60.0, "ended_after": B}))],
    }));
    m.on_cast(0.0, Q, 100.0);
    m.on_cast(61.0, B, 100.0);
    assert_eq!(time(&mut m, A, 70.0), None);
    m.on_effect(100.0, false, B, 100.0);
    assert_eq!(time(&mut m, A, 100.0), Some(103.0));
}
