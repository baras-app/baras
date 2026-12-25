use serde::{Deserialize, Serialize};

/// Damage type ids as logged
pub mod damage_type {
    pub const KINETIC: i64 = 836045448940873;
    pub const ENERGY: i64 = 836045448940874;
    pub const ELEMENTAL: i64 = 836045448940875;
    pub const INTERNAL: i64 = 836045448940876;
}
use damage_type::*;

/// A hit's attack type (as in `attack_types.csv`) and damage type id → whether
/// a debuff raises it
type RaisesHit = fn(&str, i64) -> bool;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidDebuff {
    Sundered,
    Marked,
    BeatDown,
    Susceptible,
    Vulnerable,
    Assailable,
    Overwhelmed,
    Trauma,
    Impaired,
    Weakened,
    Unsteady,
}

impl RaidDebuff {
    /// Display order: damage taken, healing, then the tank debuffs
    pub const ALL: [Self; 11] = [
        Self::Sundered,
        Self::Marked,
        Self::BeatDown,
        Self::Susceptible,
        Self::Vulnerable,
        Self::Assailable,
        Self::Overwhelmed,
        Self::Trauma,
        Self::Impaired,
        Self::Weakened,
        Self::Unsteady,
    ];

    /// Name as logged, without the "(Physical)" style suffix
    pub fn name(self) -> &'static str {
        match self {
            Self::BeatDown => "Beat Down",
            Self::Sundered => "Sundered",
            Self::Marked => "Marked",
            Self::Susceptible => "Susceptible",
            Self::Vulnerable => "Vulnerable",
            Self::Assailable => "Assailable",
            Self::Overwhelmed => "Overwhelmed",
            Self::Trauma => "Trauma",
            Self::Impaired => "Impaired",
            Self::Weakened => "Weakened",
            Self::Unsteady => "Unsteady",
        }
    }

    /// One effect ID that applies it; every effect of a debuff shares its icon
    pub fn icon_effect_id(self) -> i64 {
        match self {
            Self::Sundered => 3394699201085734,
            Self::Marked => 3465720780292447,
            Self::BeatDown => 3478012976693516,
            Self::Susceptible => 814884145070400,
            Self::Vulnerable => 3347334301745440,
            Self::Assailable => 3403448049467654,
            Self::Overwhelmed => 993073748247163,
            Self::Trauma => 987812413309363,
            Self::Impaired => 3178507727274302,
            Self::Weakened => 991390121066781,
            Self::Unsteady => 4056656740614482,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Sundered => "-20% armor rating",
            Self::Marked => "+5% ranged damage taken",
            Self::BeatDown => "+5% melee damage taken",
            Self::Susceptible => "+5% tech damage taken",
            Self::Vulnerable => "+5% force damage taken",
            Self::Assailable => "+7% internal/elemental damage taken",
            Self::Overwhelmed => "+10% area damage taken",
            Self::Trauma => "-20% healing received",
            Self::Impaired => "-5% force and tech damage dealt",
            Self::Weakened => "-5% melee and ranged damage dealt",
            Self::Unsteady => "-5% melee and ranged accuracy",
        }
    }

    /// Where the log tells that kind of hit apart: its label and the test. None for area damage, healing and offense
    /// debuffs
    fn boost(self) -> Option<(&'static str, RaisesHit)> {
        let boost: (&'static str, RaisesHit) = match self {
            Self::Sundered => ("kinetic and energy", |_, d| matches!(d, KINETIC | ENERGY)),
            Self::Marked => ("ranged", |a, _| a == "Ranged"),
            Self::BeatDown => ("melee", |a, _| a == "Melee"),
            Self::Susceptible => ("tech", |a, _| a == "Tech"),
            Self::Vulnerable => ("force", |a, _| a == "Force"),
            Self::Assailable => ("internal and elemental", |_, d| matches!(d, INTERNAL | ELEMENTAL)),
            _ => return None,
        };
        Some(boost)
    }

    /// None where the log cannot tell
    pub fn boosts(self) -> Option<&'static str> {
        self.boost().map(|b| b.0)
    }

    pub fn raises(self, attack_type: &str, damage_type: i64) -> bool {
        self.boost().is_some_and(|b| (b.1)(attack_type, damage_type))
    }

    pub fn group(self) -> &'static str {
        match self {
            Self::Trauma => "Healing",
            Self::Impaired | Self::Weakened | Self::Unsteady => "Offense",
            _ => "Damage Taken",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaidDebuffSource {
    pub name: String,
    pub ability_id: i64,
    pub ability_name: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaidDebuffCell {
    pub debuff: RaidDebuff,
    /// 0-100
    pub uptime_pct: f32,
    /// Merged (start, end) combat seconds
    pub windows: Vec<(f32, f32)>,
    pub sources: Vec<RaidDebuffSource>,
}

/// Same-named enemies share a row: a debuff counts as up while on at least one
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaidDebuffTarget {
    pub name: String,
    pub is_boss: bool,
    /// First seen to last seen (or death), within the queried range
    pub present_secs: f32,
    pub cells: Vec<RaidDebuffCell>,
    /// Only the debuffs with a `boosts` kind the group dealt to this enemy
    pub worth: Vec<RaidDebuffWorth>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaidDebuffWorth {
    pub debuff: RaidDebuff,
    /// All of it, within the queried range
    pub affected_dmg: f64,
    /// The part that landed while the debuff was not on the enemy
    pub unbuffed_dmg: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RaidDebuffReport {
    pub targets: Vec<RaidDebuffTarget>,
    /// Allowed by game data and seen in real logs
    pub able: Vec<(RaidDebuff, Vec<i64>)>,
}
