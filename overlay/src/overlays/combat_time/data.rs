//! What the service sends to the combat time overlay

/// Data sent from the service layer to the combat time overlay
#[derive(Debug, Clone, Default)]
pub struct CombatTimeData {
    /// Duration of the current encounter in seconds (0 = cleared / no combat)
    pub encounter_time_secs: u64,
}
