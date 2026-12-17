//! What the service sends to the enemy frames overlay

/// One enemy player's frame state
#[derive(Debug, Clone, PartialEq)]
pub struct EnemyFrame {
    pub entity_id: i64,
    pub name: String,
    /// Class name for HP bar color (e.g., "Sorcerer"); None until detected
    pub class_name: Option<String>,
    /// Discipline icon name (e.g., "lightning.png"); None until detected
    pub discipline_icon: Option<String>,
    pub current_hp: i64,
    pub max_hp: i64,
    /// Resolved name of this enemy's current target
    pub target_name: Option<String>,
    /// True when this enemy is targeting the local player
    pub targeting_you: bool,
    pub is_dead: bool,
    /// Blue accent border (guard highlight — data wiring lands later)
    pub guarded: bool,
    /// Seconds since this enemy last appeared in the log, once that is long
    /// enough to suggest they left; the frame dims and shows the count.
    pub stale_secs: Option<u32>,
}

impl EnemyFrame {
    /// Health left, 0 to 1; 0 when dead or unknown
    pub(super) fn hp_fraction(&self) -> f32 {
        if self.is_dead || self.max_hp <= 0 {
            return 0.0;
        }
        (self.current_hp as f32 / self.max_hp as f32).clamp(0.0, 1.0)
    }
}

/// Data update for the enemy frames overlay
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnemyFramesData {
    pub frames: Vec<EnemyFrame>,
}
