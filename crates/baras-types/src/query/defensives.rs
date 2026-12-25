//! Buckets incoming hits by the set of the player's own defensives up at the time

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DefenseCounts {
    pub attempts: u32,
    pub miss: u32,
    pub dodge: u32,
    pub parry: u32,
    pub deflect: u32,
    pub resist: u32,
    pub immune: u32,
    /// Partial absorb by the player's shield chance
    pub shielded: u32,
    pub damage: f64,
    pub absorbed: f64,
}

impl DefenseCounts {
    pub fn add(&mut self, o: &Self) {
        self.attempts += o.attempts;
        self.miss += o.miss;
        self.dodge += o.dodge;
        self.parry += o.parry;
        self.deflect += o.deflect;
        self.resist += o.resist;
        self.immune += o.immune;
        self.shielded += o.shielded;
        self.damage += o.damage;
        self.absorbed += o.absorbed;
    }

    pub fn avoided(&self) -> u32 {
        self.miss + self.dodge + self.parry + self.deflect + self.resist + self.immune
    }

    pub fn hits(&self) -> u32 {
        self.attempts - self.avoided()
    }

    /// None without any
    pub fn pct_of_attempts(&self, n: u32) -> Option<f64> {
        (self.attempts > 0).then_some(n as f64 * 100.0 / self.attempts as f64)
    }

    pub fn shield_pct(&self) -> Option<f64> {
        let hits = self.hits();
        (hits > 0).then_some(self.shielded as f64 * 100.0 / hits as f64)
    }

    pub fn avg_hit(&self) -> Option<f64> {
        let hits = self.hits();
        (hits > 0).then_some(self.damage / hits as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefensiveUse {
    pub effect_id: i64,
    pub ability_id: i64,
    pub name: String,
    pub uses: u32,
    pub secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefensiveAbilityRow {
    pub ability_id: i64,
    pub ability_name: String,
    /// Empty when unknown
    pub attack_type: String,
    pub counts: DefenseCounts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefensiveBucket {
    /// Empty is the no-defensive baseline
    pub effect_ids: Vec<i64>,
    pub secs: f32,
    pub total: DefenseCounts,
    pub melee_ranged: DefenseCounts,
    pub force_tech: DefenseCounts,
    pub abilities: Vec<DefensiveAbilityRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DefensiveReport {
    pub defensives: Vec<DefensiveUse>,
    /// Baseline (no defensive) first, then by time up
    pub buckets: Vec<DefensiveBucket>,
}
