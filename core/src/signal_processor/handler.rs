use super::signal::GameSignal;
use crate::encounter::CombatEncounter;

/// Trait for systems that react to game signals.
/// Implement this for timers, effect trackers, overlays, etc.
pub trait SignalHandler {
    /// Handle a single signal.
    ///
    /// The encounter provides read access to phase, counters, HP, and combat time
    /// so handlers don't need to maintain duplicate state.
    fn handle_signal(&mut self, signal: &GameSignal, encounter: &CombatEncounter);

    /// Handle multiple signals (default implementation calls handle_signal for each)
    fn handle_signals(&mut self, signals: &[GameSignal], encounter: &CombatEncounter) {
        for signal in signals {
            self.handle_signal(signal, encounter);
        }
    }
}
