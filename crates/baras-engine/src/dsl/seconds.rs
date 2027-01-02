//! Seconds from a definition as durations. The ones in a file are checked when it is read; a definition built in
//! code can hold anything

use std::time::Duration;

use jiff::SignedDuration;

/// 31 years: far past any real use, far below where a date overflows
pub(crate) const MAX_SECS: f32 = 1e9;

pub(crate) fn bounded(secs: f32) -> f32 {
    match secs.is_nan() {
        true => 0.0,
        false => secs.clamp(-MAX_SECS, MAX_SECS),
    }
}

pub(crate) fn duration(secs: f32) -> Duration {
    Duration::from_secs_f32(bounded(secs).max(0.0))
}

pub(crate) fn delta(secs: f32) -> SignedDuration {
    SignedDuration::from_millis((bounded(secs) * 1000.0) as i64)
}
