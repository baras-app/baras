use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Query Result Types (shared between backend and frontend)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DataTab {
    #[default]
    Damage,
    Healing,
    DamageTaken,
    HealingTaken,
    Charts,
}

impl DataTab {
    pub fn is_outgoing(&self) -> bool {
        matches!(self, DataTab::Damage | DataTab::Healing)
    }

    pub fn is_healing(&self) -> bool {
        matches!(self, DataTab::Healing | DataTab::HealingTaken)
    }

    pub fn value_column(&self) -> &'static str {
        if self.is_healing() { "heal_amount" } else { "dmg_amount" }
    }

    pub fn rate_label(&self) -> &'static str {
        match self {
            DataTab::Damage => "DPS",
            DataTab::Healing => "HPS",
            DataTab::DamageTaken => "DTPS",
            DataTab::HealingTaken => "HTPS",
            DataTab::Charts => "Rate", // Charts tab doesn't use this
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct BreakdownMode {
    pub by_ability: bool,
    pub by_target_type: bool,
    pub by_target_instance: bool,
    /// Split each ability by the entity (dealer or taker); replaces the target/source grouping
    #[serde(default)]
    pub by_entity: bool,
}

impl BreakdownMode {
    pub fn ability_only() -> Self {
        Self {
            by_ability: true,
            by_target_type: false,
            by_target_instance: false,
            by_entity: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AbilityBreakdown {
    pub ability_name: String,
    pub ability_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_class_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_log_id: Option<i64>,
    /// Distinguishes target instances
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_first_hit_secs: Option<f32>,
    pub total_value: f64,
    pub hit_count: i64,
    pub crit_count: i64,
    pub crit_rate: f64,
    pub max_hit: f64,
    pub avg_hit: f64,
    #[serde(default)]
    pub miss_count: i64,
    #[serde(default)]
    pub activation_count: i64,
    #[serde(default)]
    pub crit_total: f64,
    #[serde(default)]
    pub effective_total: f64,
    #[serde(default)]
    pub is_shield: bool,
    #[serde(default)]
    pub attack_type: String,
    #[serde(default)]
    pub damage_type: String,
    #[serde(default)]
    pub shield_count: i64,
    #[serde(default)]
    pub absorbed_total: f64,
    #[serde(default)]
    pub dps: f64,
    #[serde(default)]
    pub percent_of_total: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageTakenSummary {
    pub internal_elemental_total: f64,
    pub internal_elemental_pct: f64,
    pub kinetic_energy_total: f64,
    pub kinetic_energy_pct: f64,
    pub force_tech_total: f64,
    pub force_tech_pct: f64,
    pub melee_ranged_total: f64,
    pub melee_ranged_pct: f64,
    pub avoided_pct: f64,
    pub shielded_pct: f64,
    pub absorbed_self_total: f64,
    pub absorbed_self_pct: f64,
    pub absorbed_given_total: f64,
    pub absorbed_given_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityBreakdown {
    pub source_name: String,
    pub source_id: i64,
    pub entity_type: String, // "Player", "Npc", "Companion"
    pub total_value: f64,
    pub abilities_used: i64,
    /// First combat second this entity acted (distinguishes same-named NPC spawns)
    #[serde(default)]
    pub first_hit_secs: Option<f32>,
}

/// Which side of a PvP match a player is on, relative to the local player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvpFaction {
    Friendly,
    Enemy,
}

impl PvpFaction {
    pub fn opposite(self) -> Self {
        match self {
            Self::Friendly => Self::Enemy,
            Self::Enemy => Self::Friendly,
        }
    }
}

/// `Republic`/`Imperial` swap mirror-class abilities to that faction's name; unmirrored ones show as logged
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityNaming {
    #[default]
    AsLogged,
    Republic,
    Imperial,
}

/// Renamed variants and named effects share the upper 32 bits (975399957823824 → 975399957823488)
pub const fn base_ability_id(id: i64) -> i64 {
    id & !0xFFFF_FFFF
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorAbility {
    pub id: i64,
    pub mirror_id: i64,
    pub mirror_name: String,
    pub is_imperial: bool,
}

/// Parsely percentile (1-100) per rated metric vs the discipline on that boss; 0 = unrated or below 1st
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingPercentiles {
    pub dps: u8,
    pub boss_dps: u8,
    pub hps: u8,
    pub ehps: u8,
    pub dtps: u8,
    pub apm: u8,
    /// Parses the discipline's percentiles are drawn from (mirror included)
    #[serde(default)]
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EncounterRatings {
    pub players: std::collections::HashMap<String, RatingPercentiles>,
    /// UTC day (`YYYY-MM-DD`) of the rating table when today's couldn't be fetched
    pub stale_as_of: Option<String>,
    /// A rated kill whose rating table couldn't be fetched at all
    pub unavailable: bool,
    #[serde(default)]
    pub source: RatingSource,
    /// String key: the frontend can't read integer object keys
    #[serde(default)]
    pub challenges: std::collections::HashMap<String, ChallengeRatings>,
}

/// Unrated players are absent
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChallengeRatings {
    pub total: std::collections::HashMap<String, ChallengeRating>,
    /// One map per window, for per-occurrence challenges
    #[serde(default)]
    pub windows: Vec<std::collections::HashMap<String, ChallengeRating>>,
    /// The challenge's table (the per-window one when there are two)
    #[serde(default)]
    pub source: RatingSource,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ChallengeRating {
    pub pct: u8,
    /// Parses the discipline's percentiles are drawn from (mirror included)
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingSource {
    /// Player parses in the table, across every discipline
    pub total: u32,
    /// UTC day (`YYYY-MM-DD`) Parsely last rebuilt the table; empty if unknown
    pub updated: String,
}

impl RatingSource {
    pub fn updated_note(&self) -> String {
        if self.updated.is_empty() {
            String::new()
        } else {
            format!("Parsely data last updated: {}", self.updated)
        }
    }
}

pub fn percentile_label(pct: u8) -> String {
    let suffix = match (pct % 10, pct % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("Estimated Percentile: {pct}{suffix}")
}

/// Parsely percentile (1-100) of one kill's time among all rated kills;
/// `source.total` is the estimated number of those kills.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TtkRating {
    pub pct: u8,
    pub source: RatingSource,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RaidOverviewRow {
    pub name: String,
    pub entity_type: String,
    /// PvP only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<PvpFaction>,
    pub class_name: Option<String>,
    /// For display only: may be the name as logged, in the client's language
    pub discipline_name: Option<String>,
    /// The discipline's GUID: compare by this, not by the (localized) name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline_id: Option<i64>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
    pub damage_total: f64,
    pub dps: f64,
    pub threat_total: f64,
    pub tps: f64,
    pub damage_taken_total: f64,
    pub dtps: f64,
    pub aps: f64,
    pub shielding_given_total: f64,
    pub sps: f64,
    pub healing_total: f64,
    pub hps: f64,
    pub healing_effective: f64,
    pub ehps: f64,
    /// Share of raid effective healing
    pub healing_pct: f64,
    pub apm: f64,
    /// Interrupt ability casts
    #[serde(default)]
    pub interrupts: f64,
    /// Cleanse ability casts
    #[serde(default)]
    pub cleanses: f64,

    /// Share of damaging hits that crit (0-100)
    #[serde(default)]
    pub damage_crit_pct: f64,
    #[serde(default)]
    pub boss_damage_total: f64,
    #[serde(default)]
    pub boss_dps: f64,
    /// Share of heals that crit (0-100)
    #[serde(default)]
    pub healing_crit_pct: f64,
    /// Share of damage dealt by crits (0-100)
    #[serde(default)]
    pub crit_damage_pct: f64,
    /// Share of healing done by crits, overheal included (0-100)
    #[serde(default)]
    pub healing_crit_damage_pct: f64,
    /// Healing received, overheal included
    #[serde(default)]
    pub healing_taken_total: f64,
    #[serde(default)]
    pub htps: f64,
    #[serde(default)]
    pub ehtps: f64,
    /// Damage taken per second after mitigation
    #[serde(default)]
    pub edtps: f64,
    #[serde(default)]
    pub absorbed_total: f64,
    /// Share of incoming attacks missed, dodged, parried, deflected or resisted (0-100)
    #[serde(default)]
    pub defense_pct: f64,
    /// Share of landed hits that were shielded (0-100)
    #[serde(default)]
    pub shield_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeSeriesPoint {
    pub bucket_start_ms: i64,
    pub total_value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupMetric {
    #[default]
    Damage,
    BossDamage,
    Healing,
    HealingTaken,
    DamageTaken,
    Threat,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GroupTimeSeries {
    /// Start of the first bucket, in combat seconds
    pub start_secs: f64,
    pub bucket_secs: f64,
    pub series: Vec<(String, Vec<f64>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HpPoint {
    pub bucket_start_ms: i64,
    pub hp_pct: f64,
    pub current_hp: i64,
    pub max_hp: i64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EntityTimeSeries {
    pub dps: Vec<TimeSeriesPoint>,
    pub hps: Vec<TimeSeriesPoint>,
    pub ehps: Vec<TimeSeriesPoint>,
    pub dtps: Vec<TimeSeriesPoint>,
    pub eht: Vec<TimeSeriesPoint>,
    pub hp: Vec<HpPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectWindow {
    pub start_secs: f32,
    pub end_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectChartData {
    pub effect_id: i64,
    pub effect_name: String,
    pub ability_id: Option<i64>,
    /// True if triggered by ability activation (active), false if passive/proc
    pub is_active: bool,
    pub count: i64,
    pub total_duration_secs: f32,
    pub uptime_pct: f32,
    #[serde(default)]
    pub is_defensive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectUptimeCell {
    pub target_name: String,
    /// "Player" / "Companion" / "Npc" / "Self"
    pub target_type: String,
    pub effect_id: i64,
    pub effect_name: String,
    /// 0 = unknown
    pub ability_id: i64,
    /// Applications inside the range
    pub count: i64,
    pub uptime_pct: f32,
    /// When it was up: merged (start, end) combat seconds, clipped to the range
    pub windows: Vec<(f32, f32)>,
    #[serde(default)]
    pub is_defensive: bool,
}
