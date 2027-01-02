pub use baras_types::{Difficulty, Tier, difficulty_id, difficulty_key_matches, difficulty_parts};

/// What a list of difficulties says while the difficulty is not known (a log without its area line)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unknown {
    Allowed,
    Refused,
}

/// Config keys as in `Difficulty::matches_config_key`; an empty list allows every difficulty
pub(crate) fn difficulty_allows(keys: &[String], difficulty: Option<Difficulty>, unknown: Unknown) -> bool {
    keys.is_empty()
        || match difficulty {
            Some(difficulty) => keys.iter().any(|key| difficulty.matches_config_key(key)),
            None => unknown == Unknown::Allowed,
        }
}
