//! Example challenge cards drawn in move mode

use baras_core::context::ChallengeColumns;

use super::{ChallengeEntry, PlayerContribution};
use crate::overlays::samples::SAMPLE_PLAYERS;

/// Build `n` sample challenge cards for the move-mode preview so the user
/// sees real card sizing — including reserved slots — while positioning the
/// window. Values are static; the normal render path draws them.
pub(super) fn sample_challenges(n: usize) -> Vec<ChallengeEntry> {
    const CARDS: [(&str, f32); 8] = [
        ("Add Damage", 154.0),
        ("Orb Healing", 154.0),
        ("Burn DPS", 62.0),
        ("Tank Damage Taken", 154.0),
        ("Kephess Burn", 45.0),
        ("Tentacle Damage", 90.0),
        ("Bulwark Damage", 120.0),
        ("Firebrand Damage", 120.0),
    ];

    CARDS
        .iter()
        .take(n.clamp(1, CARDS.len()))
        .enumerate()
        .map(|(card_idx, &(name, duration))| {
            let base = 1_850_000.0 * (1.0 - card_idx as f32 * 0.07);
            let total: f32 = SAMPLE_PLAYERS.iter().map(|p| p.1 * base).sum();
            let by_player = SAMPLE_PLAYERS
                .iter()
                .enumerate()
                .map(|(i, &(pname, frac, class, disc, role))| {
                    let value = (base * frac) as i64;
                    PlayerContribution {
                        entity_id: 0,
                        name: pname.to_string(),
                        value,
                        percent: value as f32 / total * 100.0,
                        per_second: Some(value as f32 / duration),
                        is_local: i == 1,
                        class_icon: Some(class.to_string()),
                        discipline_icon: Some(disc.to_string()),
                        role: Some(role),
                        class_name: None,
                    }
                })
                .collect::<Vec<_>>();
            ChallengeEntry {
                name: name.to_string(),
                value: total as i64,
                event_count: 128,
                per_second: Some(total / duration),
                by_player,
                duration_secs: duration,
                enabled: true,
                color: None,
                columns: ChallengeColumns::default(),
                is_occurrence: false,
            }
        })
        .collect()
}
