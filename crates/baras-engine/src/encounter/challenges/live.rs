use chrono::NaiveDateTime;

use crate::dsl::ChallengeDefinition;
use crate::encounter::CombatEncounter;
use crate::encounter::summary::{ChallengeSummary, challenge_summary};

/// A challenge of a fight that may still go on
#[derive(Debug, Clone)]
pub struct LiveChallenge<'a> {
    pub definition: &'a ChallengeDefinition,
    /// What the fight's summary would say now
    pub so_far: ChallengeSummary,
}

/// Those with a value, in the order of the definitions
pub(crate) fn live_challenges(enc: &CombatEncounter, now: NaiveDateTime) -> Vec<LiveChallenge<'_>> {
    let definitions = enc.challenges.definitions();
    enc.challenges
        .snapshot_live(now)
        .into_iter()
        .filter_map(|value| {
            let definition = definitions.iter().find(|d| d.id == value.id)?;
            Some(LiveChallenge {
                definition,
                so_far: challenge_summary(enc, definition, value, Some(now)),
            })
        })
        .collect()
}
