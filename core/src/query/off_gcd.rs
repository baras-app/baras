//! Abilities a gear piece makes off-GCD (Retaliator implant), detected per
//! player from timing: an on-GCD press can't come well inside a GCD of the
//! previous one, an off-GCD weave often does.

use std::collections::{HashMap, HashSet};

use crate::game_data::{is_conditional_off_gcd, is_off_gcd};

/// Pressed this soon after the previous GCD press, it was woven, not a GCD
const WEAVE_SECS: f32 = 1.0;
/// Woven on at least this share of presses: off-GCD for this player
const WEAVE_SHARE: f32 = 0.25;
/// Fewer presses than this don't decide: off-GCD, as the meta setup runs it
const MIN_PRESSES: usize = 3;

/// The conditionally off-GCD abilities this player uses off-GCD: woven
/// often enough, or pressed too rarely to tell.
/// `presses`: every activation (time, ability id), chronological.
pub(super) fn player_off_gcd(presses: &[(f32, i64)]) -> HashSet<i64> {
    // Per ability: (presses, woven presses)
    let mut seen: HashMap<i64, (usize, usize)> = HashMap::new();
    let mut last_gcd: Option<f32> = None;
    for &(t, id) in presses {
        if is_conditional_off_gcd(id) {
            let entry = seen.entry(id).or_default();
            entry.0 += 1;
            if last_gcd.is_some_and(|g| t - g < WEAVE_SECS) {
                entry.1 += 1;
            }
        } else if !is_off_gcd(id) {
            last_gcd = Some(t);
        }
    }
    seen.into_iter()
        .filter(|(_, (n, woven))| *n < MIN_PRESSES || *woven as f32 >= *n as f32 * WEAVE_SHARE)
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETALIATION: i64 = 1582223002173440;
    const INSTANT: i64 = 1;

    /// Instants on a 1.4s GCD, with Retaliation `after` seconds past every other one
    fn presses(after: f32) -> Vec<(f32, i64)> {
        let mut out = Vec::new();
        for i in 0..12 {
            let t = i as f32 * 1.4;
            out.push((t, INSTANT));
            if i % 2 == 0 {
                out.push((t + after, RETALIATION));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    #[test]
    fn woven_inside_the_gcd_is_off_gcd() {
        assert!(player_off_gcd(&presses(0.5)).contains(&RETALIATION));
    }

    #[test]
    fn pressed_on_the_gcd_stays_on_gcd() {
        // Retaliation as its own GCD: 1.4s after the previous press
        let mut p: Vec<(f32, i64)> = (0..6).map(|i| (i as f32 * 2.8, INSTANT)).collect();
        p.extend((0..6).map(|i| (i as f32 * 2.8 + 1.4, RETALIATION)));
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(player_off_gcd(&p).is_empty());
    }

    #[test]
    fn too_few_presses_count_off_gcd() {
        assert!(player_off_gcd(&[(0.0, INSTANT), (1.5, RETALIATION)]).contains(&RETALIATION));
    }
}
