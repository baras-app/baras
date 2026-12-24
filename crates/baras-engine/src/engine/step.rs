use crate::combat_log::CombatEvent;
use crate::signal_processor::GameSignal;

/// What one event, tick or `finish` did
#[derive(Debug, Clone, Default)]
pub struct Step {
    /// The entry lines a log resumed after a crash never got, run before this one. Almost always empty
    pub before: Vec<Step>,
    /// `None` for a tick and `finish`
    pub event: Option<CombatEvent>,
    /// In the order they happened, those caused by timers included
    pub signals: Vec<GameSignal>,
    /// The event counts for a fight: the one going on, or the next while the raid waits for it
    pub recorded: bool,
    pub closed: Option<ClosedPull>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedPull {
    /// `Engine::finished_fight` has its summary
    pub encounter_id: u64,
    pub opening: Opening,
}

/// Where the next pull begins
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// The step's own line, if it has one, ended the pull and is used up
    NextLine,
    /// The step's own line is the first of the next pull
    ThisLine { starts_combat: bool },
}

impl ClosedPull {
    pub(super) fn find(signals: &[GameSignal], recorded: bool) -> Option<Self> {
        let closed = signals.iter().find_map(|signal| match signal {
            GameSignal::CombatEnded { encounter_id, .. } => Some(*encounter_id),
            _ => None,
        })?;
        // A line that decides the end is never recorded, so a recorded one went to the encounter after it
        let opening = if recorded {
            let starts_combat = signals
                .iter()
                .any(|s| matches!(s, GameSignal::CombatStarted { encounter_id, .. } if *encounter_id != closed));
            Opening::ThisLine { starts_combat }
        } else {
            Opening::NextLine
        };
        Some(Self {
            encounter_id: closed,
            opening,
        })
    }
}
