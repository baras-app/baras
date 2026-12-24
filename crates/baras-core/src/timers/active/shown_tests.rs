use chrono::{NaiveDate, NaiveDateTime};

use super::shown::{BarChange, ShownBar};

fn at(secs: f32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 1, 1)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap()
        + chrono::Duration::milliseconds((secs * 1000.0).round() as i64)
}

/// A bar started at 0 whose zero shows at `zero`, window 1 GCD
fn bar(zero: f32) -> ShownBar {
    ShownBar::new(at(0.0), at(zero), 1.0)
}

#[test]
fn small_move_ignored() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(20.5), at(5.0)), BarChange::Unchanged);
    assert_eq!(b.zero(), at(20.0));
}

#[test]
fn small_moves_add_up() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(20.5), at(5.0)), BarChange::Unchanged);
    assert_eq!(b.update(at(20.9), at(6.0)), BarChange::Moved);
    assert_eq!(b.zero(), at(20.9));
}

#[test]
fn earlier_inside_window_keeps_bar() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(18.6), at(12.0)), BarChange::Unchanged);
    assert_eq!(b.zero(), at(20.0));
}

#[test]
fn earlier_beyond_window_jumps() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(17.0), at(12.0)), BarChange::Moved);
    assert_eq!(b.zero(), at(17.0));
}

#[test]
fn later_near_end_absorbed() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(24.0), at(14.0)), BarChange::Unchanged);
    assert!(!b.is_held(at(19.9)));
    assert!(b.is_held(at(21.0)));
}

#[test]
fn later_past_three_gcds_jumps() {
    let mut b = bar(20.0);
    assert_eq!(b.update(at(25.0), at(14.0)), BarChange::Moved);
    assert_eq!(b.zero(), at(25.0));
}

#[test]
fn later_far_out_jumps() {
    let mut b = bar(40.0);
    assert_eq!(b.update(at(42.0), at(10.0)), BarChange::Moved);
    assert_eq!(b.zero(), at(42.0));
}

#[test]
fn hold_limit_over() {
    let mut b = bar(20.0);
    b.update(at(24.0), at(14.0));
    assert_eq!(b.update(at(24.0), at(24.5)), BarChange::Over);
}

#[test]
fn hold_limit_follows_forecast() {
    let mut b = bar(20.0);
    b.update(at(24.0), at(14.0));
    assert_eq!(b.update(at(27.0), at(24.5)), BarChange::Moved);
    assert_eq!(b.zero(), at(27.0));
}

#[test]
fn window_clamped_to_bar() {
    let b = ShownBar::new(at(10.0), at(11.0), 2.0);
    assert_eq!(b.window_start(), at(10.0));
    assert_eq!(b.window_secs(), 1.0);
}
