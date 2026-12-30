use crate::Color;
use crate::serde_defaults::{default_scaling_factor, default_true};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Personal Stats
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PersonalStatCategory {
    Info,
    Damage,
    Healing,
    Mitigation,
    Threat,
    Defensive,
    Utility,
}

/// Legacy single-metric variants deserialize for config compatibility but render as no-ops
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PersonalStat {
    EncounterName,
    Difficulty,
    EncounterTime,
    OperationTime,
    EncounterCount,
    ClassDiscipline,
    DamageGroup,
    BossDamageGroup,
    HealingGroup,
    HealingAdvanced,
    HealPctGroup,
    HealingTakenGroup,
    ThreatGroup,
    MitigationGroup,
    DefensiveGroup,
    PhaseGroup,
    Apm,
    DamageCritPct,
    Separator,

    // Legacy no-ops kept for config compatibility; hidden from the "add stats" UI
    Dps,
    EDps,
    BossDps,
    TotalDamage,
    BossDamage,
    Hps,
    EHps,
    TotalHealing,
    Dtps,
    Tps,
    TotalThreat,
    HealCritPct,
    EffectiveHealPct,
    Phase,
    PhaseTime,
}

impl PersonalStat {
    pub fn label(&self) -> &'static str {
        match self {
            Self::EncounterName => "Encounter Name",
            Self::Difficulty => "Difficulty",
            Self::EncounterTime => "Duration",
            Self::OperationTime => "Operation Time",
            Self::EncounterCount => "Encounter",
            Self::ClassDiscipline => "Spec",
            Self::DamageGroup => "Damage",
            Self::BossDamageGroup => "Boss Dmg",
            Self::HealingGroup => "Healing",
            Self::HealingAdvanced => "Heal+",
            Self::HealPctGroup => "Heal %",
            Self::HealingTakenGroup => "Heal Taken",
            Self::ThreatGroup => "Threat",
            Self::MitigationGroup => "DTPS",
            Self::DefensiveGroup => "Defense",
            Self::PhaseGroup => "Phase",
            Self::Apm => "APM",
            Self::DamageCritPct => "Dmg Crit",
            Self::Separator => "── Separator ──",
            Self::Dps => "DPS (legacy)",
            Self::EDps => "eDPS (legacy)",
            Self::BossDps => "Boss DPS (legacy)",
            Self::TotalDamage => "Total Damage (legacy)",
            Self::BossDamage => "Boss Damage (legacy)",
            Self::Hps => "HPS (legacy)",
            Self::EHps => "eHPS (legacy)",
            Self::TotalHealing => "Total Healing (legacy)",
            Self::Dtps => "eDTPS (legacy)",
            Self::Tps => "TPS (legacy)",
            Self::TotalThreat => "Total Threat (legacy)",
            Self::HealCritPct => "Heal Crit % (legacy)",
            Self::EffectiveHealPct => "Eff Heal % (legacy)",
            Self::Phase => "Phase (legacy)",
            Self::PhaseTime => "Phase Time (legacy)",
        }
    }

    pub fn is_legacy(&self) -> bool {
        matches!(
            self,
            Self::Dps
                | Self::EDps
                | Self::BossDps
                | Self::TotalDamage
                | Self::BossDamage
                | Self::Hps
                | Self::EHps
                | Self::TotalHealing
                | Self::Dtps
                | Self::Tps
                | Self::TotalThreat
                | Self::HealCritPct
                | Self::EffectiveHealPct
                | Self::Phase
                | Self::PhaseTime
        )
    }

    pub fn category(&self) -> PersonalStatCategory {
        match self {
            Self::EncounterName
            | Self::Difficulty
            | Self::EncounterTime
            | Self::OperationTime
            | Self::EncounterCount
            | Self::ClassDiscipline => PersonalStatCategory::Info,

            Self::DamageGroup | Self::BossDamageGroup | Self::DamageCritPct => PersonalStatCategory::Damage,

            Self::HealingGroup | Self::HealingAdvanced | Self::HealPctGroup | Self::HealingTakenGroup => {
                PersonalStatCategory::Healing
            }

            Self::MitigationGroup => PersonalStatCategory::Mitigation,

            Self::ThreatGroup => PersonalStatCategory::Threat,

            Self::DefensiveGroup => PersonalStatCategory::Defensive,

            Self::PhaseGroup => PersonalStatCategory::Info,

            Self::Apm => PersonalStatCategory::Utility,

            Self::Separator => PersonalStatCategory::Info,
            Self::Dps | Self::EDps | Self::BossDps | Self::TotalDamage | Self::BossDamage => {
                PersonalStatCategory::Damage
            }
            Self::Hps | Self::EHps | Self::TotalHealing | Self::HealCritPct | Self::EffectiveHealPct => {
                PersonalStatCategory::Healing
            }
            Self::Dtps => PersonalStatCategory::Mitigation,
            Self::Tps | Self::TotalThreat => PersonalStatCategory::Threat,
            Self::Phase | Self::PhaseTime => PersonalStatCategory::Info,
        }
    }

    pub fn is_info(&self) -> bool {
        matches!(
            self,
            Self::EncounterName
                | Self::Difficulty
                | Self::EncounterTime
                | Self::OperationTime
                | Self::EncounterCount
                | Self::ClassDiscipline
        )
    }

    pub fn all() -> &'static [PersonalStat] {
        &[
            Self::EncounterName,
            Self::Difficulty,
            Self::EncounterTime,
            Self::OperationTime,
            Self::EncounterCount,
            Self::ClassDiscipline,
            Self::DamageGroup,
            Self::BossDamageGroup,
            Self::DamageCritPct,
            Self::HealingGroup,
            Self::HealingAdvanced,
            Self::HealPctGroup,
            Self::HealingTakenGroup,
            Self::ThreatGroup,
            Self::MitigationGroup,
            Self::DefensiveGroup,
            Self::PhaseGroup,
            Self::Apm,
            Self::Separator,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonalOverlayConfig {
    #[serde(default = "default_personal_stats")]
    pub visible_stats: Vec<PersonalStat>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// `None` follows the overlay's text color
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default = "default_true")]
    pub auto_color_values: bool,
    /// 0.7 - 1.5
    #[serde(default = "default_scaling_factor")]
    pub line_spacing: f32,
    #[serde(default)]
    pub hide_empty_values: bool,
}

fn default_personal_stats() -> Vec<PersonalStat> {
    vec![
        PersonalStat::EncounterName,
        PersonalStat::Difficulty,
        PersonalStat::EncounterTime,
        PersonalStat::Separator,
        PersonalStat::DamageGroup,
        PersonalStat::HealingGroup,
        PersonalStat::MitigationGroup,
        PersonalStat::Separator,
        PersonalStat::Apm,
    ]
}

impl Default for PersonalOverlayConfig {
    fn default() -> Self {
        Self {
            visible_stats: default_personal_stats(),
            legacy_font_color: None,
            label_color: None,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
            auto_color_values: true,
            line_spacing: 1.0,
            hide_empty_values: false,
        }
    }
}
