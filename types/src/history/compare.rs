//! Which pulls may be compared with one another

use super::{PullRow, difficulty_parts};

impl PullRow {
    /// Same boss, instance size and difficulty; a different pull; log still on
    /// disk. Size is read from the difficulty ("8 Player Veteran"), never from
    /// `raid_size`, which is a head count: an undermanned pull stays comparable.
    pub fn is_compare_candidate_for(&self, a: &PullRow) -> bool {
        let same_difficulty = match (difficulty_parts(&self.difficulty), difficulty_parts(&a.difficulty)) {
            (("", _), _) | (_, ("", _)) => self.difficulty == a.difficulty,
            (mine, theirs) => mine == theirs,
        };
        self.path.is_some()
            && self.operation == a.operation
            && self.boss == a.boss
            && same_difficulty
            && (self.filename.as_str(), self.start_ms) != (a.filename.as_str(), a.start_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(boss: &str, difficulty: &str, players: u8, start_ms: i64, path: Option<&str>) -> PullRow {
        PullRow {
            filename: "combat_a.txt".into(),
            path: path.map(str::to_string),
            operation: "Dread Fortress".into(),
            boss: boss.into(),
            difficulty: difficulty.into(),
            raid_size: players,
            start_ms,
            ..Default::default()
        }
    }

    const VET8: &str = "8 Player Veteran";

    #[test]
    fn candidate_needs_same_boss_size_and_difficulty() {
        let a = row("Brontes", VET8, 8, 1, Some("a"));
        assert!(row("Brontes", VET8, 8, 2, Some("a")).is_compare_candidate_for(&a));
        assert!(!row("Nefra", VET8, 8, 2, Some("a")).is_compare_candidate_for(&a));
        assert!(!row("Brontes", "16 Player Veteran", 8, 2, Some("a")).is_compare_candidate_for(&a));
        assert!(!row("Brontes", "8 Player Master", 8, 2, Some("a")).is_compare_candidate_for(&a));
    }

    #[test]
    fn pull_is_not_its_own_candidate() {
        let a = row("Brontes", VET8, 8, 1, Some("a"));
        assert!(!a.clone().is_compare_candidate_for(&a));
    }

    #[test]
    fn same_start_in_another_log_is_a_candidate() {
        let a = row("Brontes", VET8, 8, 1, Some("a"));
        let mut b = a.clone();
        b.filename = "combat_b.txt".into();
        assert!(b.is_compare_candidate_for(&a));
    }

    #[test]
    fn archived_or_missing_log_is_not_offered() {
        let a = row("Brontes", VET8, 8, 1, Some("a"));
        assert!(!row("Brontes", VET8, 8, 2, None).is_compare_candidate_for(&a));
    }

    #[test]
    fn undermanned_pull_is_still_a_candidate() {
        let a = row("Brontes", VET8, 8, 1, Some("a"));
        assert!(row("Brontes", VET8, 6, 2, Some("a")).is_compare_candidate_for(&a));
    }

    #[test]
    fn unrecognized_difficulty_compares_as_logged() {
        let a = row("Brontes", "8 Jugadores Veterano", 8, 1, Some("a"));
        assert!(row("Brontes", "8 Jugadores Veterano", 8, 2, Some("a")).is_compare_candidate_for(&a));
        assert!(!row("Brontes", "8 Jugadores Maestro", 8, 2, Some("a")).is_compare_candidate_for(&a));
    }
}
