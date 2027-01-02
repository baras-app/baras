use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FightEnd {
    Kill,
    Wipe,
    /// New single-instance boss seen without a wipe
    Reset,
    /// File truncated or still being written
    LogEnd,
    /// Boss alive and the raid not all dead
    LeftCombat,
    Loss,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossHpRecord {
    pub name: String,
    pub npc_id: i64,
    pub lowest_pct: f32,
    pub lowest_at_secs: f32,
    /// 100 after a reset
    pub last_pct: f32,
    pub dead: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseRef {
    pub id: String,
    pub name: String,
    pub index: u16,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FightProgress {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bosses: Vec<BossHpRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_reached: Option<PhaseRef>,
    /// In entry order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases_seen: Vec<(String, f32)>,
}

impl FightProgress {
    /// Lowest health reached; None unless exactly one boss NPC was tracked
    pub fn single_boss_pct(&self) -> Option<f32> {
        match self.bosses.as_slice() {
            [boss] => Some(boss.lowest_pct),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FightDeath {
    pub entity_id: i64,
    pub name: String,
    pub secs: f32,
    /// Source of the Death event; 0 when unknown. PvP K/D counts players killing players
    #[serde(default, skip_serializing_if = "is_zero")]
    pub killer: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}
