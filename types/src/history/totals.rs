//! Whole-fight totals for one player, summed across a run's fights.

use std::ops::{Add, AddAssign};

use serde::{Deserialize, Serialize};

/// Healing done and received are kept effective and raw; the effective
/// value is the one shown. Damage counts every target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Totals {
    #[serde(default)]
    pub damage: i64,
    #[serde(default)]
    pub healing: i64,
    #[serde(default)]
    pub healing_raw: i64,
    #[serde(default)]
    pub taken: i64,
    #[serde(default)]
    pub received: i64,
    #[serde(default)]
    pub received_raw: i64,
    /// Absorbs done, already inside `healing` (the PvP scoreboard shows them
    /// apart as protection)
    #[serde(default)]
    pub shielding: i64,
}

impl AddAssign for Totals {
    fn add_assign(&mut self, o: Self) {
        self.shielding += o.shielding;
        self.damage += o.damage;
        self.healing += o.healing;
        self.healing_raw += o.healing_raw;
        self.taken += o.taken;
        self.received += o.received;
        self.received_raw += o.received_raw;
    }
}

impl Add for Totals {
    type Output = Self;
    fn add(mut self, o: Self) -> Self {
        self += o;
        self
    }
}
