//! Semi-global alignment between an OCR reading and a log name. The reading may stop anywhere inside the
//! target for free (tail clipped or occluded), run past a fully consumed target at a discount (marker icon
//! junk), and a [`WILDCARD`] is a detected but unidentified glyph. Other edits cost one unit.

use super::MIN_OCR_NAME_CHARS;
use super::normalize::WILDCARD;

const WILDCARD_SUB: f32 = 0.15;

/// Crop's left edge sometimes yields a stray letter (`ISOA` for `SOA`); cheaper than an insertion, not free.
const LEADING_INSERT: f32 = 0.4;

/// Glyphs after the whole target was consumed (trailing marker icons). Must let a roster name beat its own
/// prefix (`ALPHARHO` over `ALPHA`) by the ambiguity margin; past ~0.35 a three-glyph marker on a short
/// name sinks below the confidence floor.
const JUNK_INSERT: f32 = 0.3;

/// Levenshtein DP, scored as the best cell of the last row (target's unread suffix free) and, for targets
/// long enough to be identity, of the last column (reading's suffix discounted). Each end point is
/// normalized by the length consumed, so a charitable alignment can't hide behind a short one.
pub(super) fn align_score(observed: &str, target: &str) -> f32 {
    let a = observed.as_bytes();
    let b = target.as_bytes();
    let (m, n) = (a.len(), b.len());
    debug_assert!(m > 0 && n > 0, "callers guard empty inputs");

    let score = |cost: f32, i: usize, j: usize| 1.0 - cost / i.max(j).max(1) as f32;
    let junk_suffix_ok = n >= MIN_OCR_NAME_CHARS;

    let mut best = f32::MIN;
    let mut prev: Vec<f32> = (0..=n).map(|j| j as f32).collect();
    let mut curr = vec![0.0f32; n + 1];

    for (i, &ac) in a.iter().enumerate() {
        curr[0] = LEADING_INSERT + i as f32;
        for (j, &bc) in b.iter().enumerate() {
            let sub = if ac == bc {
                0.0
            } else if ac == WILDCARD {
                WILDCARD_SUB
            } else {
                1.0
            };
            curr[j + 1] = (prev[j + 1] + 1.0).min(curr[j] + 1.0).min(prev[j] + sub);
        }
        if junk_suffix_ok {
            let junk = (m - (i + 1)) as f32 * JUNK_INSERT;
            best = best.max(score(curr[n] + junk, i + 1, n));
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    for (j, &cost) in prev.iter().enumerate() {
        best = best.max(score(cost, m, j));
    }
    best.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_prefix_is_a_full_match() {
        assert_eq!(align_score("TESTCHARL", "TESTCHARLIELONG"), 1.0);
    }

    #[test]
    fn trailing_junk_is_cheap_but_not_free() {
        let score = align_score("ALPHARXO", "ALPHA");
        assert!(score > 0.75, "marker noise must survive, got {score}");
        assert!(score < 1.0, "junk is not a perfect read");
    }

    #[test]
    fn a_longer_name_beats_its_own_prefix_by_the_margin() {
        let prefix = align_score("ALPHARHO", "ALPHA");
        assert!(1.0 - prefix > 0.10, "lead is only {}", 1.0 - prefix);
    }

    #[test]
    fn a_dropped_glyph_costs_one_omission() {
        let score = align_score("CAZOON", "CATZOON");
        assert!((score - (1.0 - 1.0 / 7.0)).abs() < 1e-6);
    }

    #[test]
    fn two_dropped_glyphs_cost_two_omissions() {
        let score = align_score("CAZON", "CATZOON");
        assert!((score - (1.0 - 2.0 / 7.0)).abs() < 1e-6);
    }

    #[test]
    fn a_wildcard_is_nearly_free_against_any_letter() {
        let score = align_score("CA?ZOON", "CATZOON");
        assert!(score > 0.95);
        assert_eq!(score, align_score("CA?ZOON", "CARZOON"));
    }

    #[test]
    fn a_wildcard_is_not_free_evidence() {
        assert!(align_score("CA?ZOON", "CATZOON") < 1.0);
    }

    #[test]
    fn unrelated_text_scores_low() {
        assert!(align_score("XQZRV", "ECHOFIVE") < 0.4);
    }

    #[test]
    fn short_target_does_not_get_the_free_junk_suffix() {
        assert!(align_score("AIXXXX", "AI") < 0.5);
    }

    #[test]
    fn a_short_name_is_not_claimed_from_the_start_of_unrelated_text() {
        assert!(align_score("NEWCOMER", "ONE") < 0.5);
    }

    #[test]
    fn leading_artifact_is_discounted_but_not_free() {
        let score = align_score("ISOA", "SOA");
        assert!(score > 0.85 && score < 1.0);
    }
}
