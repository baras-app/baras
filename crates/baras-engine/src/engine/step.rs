use crate::log::CombatEvent;
use crate::signal::Signal;

/// What one event, tick or `finish` did
#[derive(Debug, Clone, Default)]
pub struct Step {
    /// `None` for a tick and `finish`
    pub event: Option<CombatEvent>,
    /// In the order they happened, those caused by timers included
    pub signals: Vec<Signal>,
    /// The event counts for a fight: the one going on, or the next while the raid waits for it
    pub recorded: bool,
    pub closed: Option<ClosedFight>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedFight {
    /// `Engine::finished_fight` has its summary
    pub fight_id: u64,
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

impl ClosedFight {
    pub(super) fn find(signals: &[Signal], recorded: bool) -> Option<Self> {
        let closed = signals.iter().find_map(|signal| match signal {
            Signal::CombatEnded { fight_id, .. } => Some(*fight_id),
            _ => None,
        })?;
        // A line that decides the end is never recorded, so a recorded one went to the encounter after it
        let opening = if recorded {
            let starts_combat = signals
                .iter()
                .any(|s| matches!(s, Signal::CombatStarted { fight_id, .. } if *fight_id != closed));
            Opening::ThisLine { starts_combat }
        } else {
            Opening::NextLine
        };
        Some(Self {
            fight_id: closed,
            opening,
        })
    }
}
