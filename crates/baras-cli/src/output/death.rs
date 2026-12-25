use baras_types::history::FightDeath;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathReport {
    pub player_id: i64,
    pub name: String,
    /// Seconds into the fight
    pub at_secs: f32,
    /// Source of the log's death line; None when the death was read off 0 HP
    pub killer_id: Option<i64>,
    pub killing_blow: Option<KillingBlow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KillingBlow {
    /// Empty when the damage credits the victim (falls, lava)
    pub source_name: String,
    pub ability_id: i64,
    pub ability_name: String,
    pub amount: i64,
}

impl DeathReport {
    /// The log's own death line can come milliseconds after the 0 HP that ended the fight
    pub(super) fn new(death: &FightDeath, fight_secs: f32) -> Self {
        Self {
            player_id: death.entity_id,
            name: death.name.clone(),
            at_secs: death.secs.min(fight_secs),
            killer_id: Some(death.killer).filter(|id| *id != 0),
            killing_blow: None,
        }
    }
}
