//! What the service sends to the PvP scorecard overlay

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PvpScorecardData {
    /// Header text, e.g. "Arena · Orbital Station"
    pub title: String,
    pub medals: u32,
    pub damage: i64,
    pub healing: i64,
    pub protection: i64,
    pub damage_taken: i64,
    pub killing_blows: u32,
    pub participation_kills: u32,
    pub deaths: u32,
}
