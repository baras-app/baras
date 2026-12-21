use super::signal::GameSignal;
use crate::encounter::CombatEncounter;

pub trait SignalHandler {
    fn handle_signal(&mut self, signal: &GameSignal, encounter: &CombatEncounter);

    fn handle_signals(&mut self, signals: &[GameSignal], encounter: &CombatEncounter) {
        for signal in signals {
            self.handle_signal(signal, encounter);
        }
    }
}
