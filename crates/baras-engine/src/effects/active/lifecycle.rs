use crate::game_time::GameTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lifecycle {
    #[default]
    Live,
    /// Past its duration estimate: hidden, but a refresh can still revive it
    /// until the grace period ends (the in-game effect may outlast our timer)
    TimerExpired,
    /// Dropped on the next tick
    Ended(EndCause),
    /// Wiped by tracker housekeeping (combat end, zone change, death) with its
    /// end alerts suppressed. Holds the flag it overrode, restored if the game
    /// confirms the removal before the drop.
    Discarded { alert_fired: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndCause {
    /// Its removal is in the log
    ByGame(GameTime),
    /// By a modifier
    Reset,
    /// What started it is no longer true
    StateOver,
    /// Its time and the grace period ran out
    Expired,
}
