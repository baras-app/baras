//! What each personal stat shows

use baras_core::context::{PersonalStat, PersonalStatCategory};
use baras_types::formatting;
use tiny_skia::Color;

use super::PersonalStats;
use crate::widgets::{CompoundValue, colors};

/// Size of single-letter value prefixes ("e" effective, "d" defense, "s" shield)
const LETTER_PREFIX_SCALE: f32 = 0.7;

/// One formatted value, and whether there is nothing to report yet
pub(super) struct StatValue {
    pub value: CompoundValue,
    is_empty: bool,
}

impl StatValue {
    fn new(text: String, is_empty: bool) -> Self {
        Self {
            value: CompoundValue::new(text),
            is_empty,
        }
    }

    /// Small letter in front of the value
    fn letter(mut self, prefix: &'static str) -> Self {
        self.value = self.value.with_prefix(prefix).with_prefix_scale(LETTER_PREFIX_SCALE);
        self
    }

    fn prefix(mut self, prefix: &'static str) -> Self {
        self.value = self.value.with_prefix(prefix);
        self
    }
}

/// A stat's label and values. Headings have no label
pub(super) struct StatRow {
    pub label: &'static str,
    pub values: Vec<StatValue>,
}

impl StatRow {
    pub fn is_empty(&self) -> bool {
        self.values.iter().all(|v| v.is_empty)
    }
}

impl PersonalStats {
    pub(super) fn row(&self, stat: PersonalStat, operation_time_secs: u64, european: bool) -> StatRow {
        use PersonalStat::*;

        let compact = |n: i64| StatValue::new(formatting::format_compact(n, european), n == 0);
        let rate = |n: i32| compact(n.into());
        let pct = |n: f32| StatValue::new(formatting::format_pct_f32(n, european), n == 0.0);
        let time = |secs: u64| StatValue::new(formatting::format_duration(secs as i64), secs == 0);
        let text = |text: &Option<String>| {
            let text = text.clone().unwrap_or_default();
            let is_empty = text.is_empty();
            StatValue::new(text, is_empty)
        };

        let (label, values) = match stat {
            EncounterName => ("", vec![text(&self.encounter_name)]),
            Difficulty => ("", vec![text(&self.difficulty)]),
            ClassDiscipline => match &self.class_discipline {
                Some(_) => ("", vec![text(&self.class_discipline)]),
                None => ("", vec![StatValue::new("Unknown".into(), true)]),
            },
            EncounterTime => ("Combat Time", vec![time(self.encounter_time_secs)]),
            OperationTime => ("Op Time", vec![time(operation_time_secs)]),
            // 0 encounters is worth showing
            EncounterCount => (
                "Encounters",
                vec![StatValue::new(self.encounter_count.to_string(), false)],
            ),
            Apm => (
                "APM",
                vec![StatValue::new(
                    formatting::format_f32_1(self.apm, european),
                    self.apm == 0.0,
                )],
            ),
            DamageCritPct => ("Dmg Crit", vec![pct(self.damage_crit_pct)]),

            DamageGroup => ("Damage", vec![compact(self.total_damage), rate(self.dps)]),
            BossDamageGroup => ("Boss Dmg", vec![compact(self.total_damage_boss), rate(self.bossdps)]),
            HealingGroup => ("HPS", vec![rate(self.hps), rate(self.ehps).letter("e")]),
            HealingAdvanced => (
                "Total Heal",
                vec![
                    compact(self.total_healing),
                    compact(self.total_healing_effective).letter("e"),
                ],
            ),
            HealPctGroup => (
                "Heal %",
                vec![
                    pct(self.effective_heal_pct).letter("e"),
                    pct(self.heal_crit_pct).prefix("*"),
                ],
            ),
            HealingTakenGroup => (
                "Heal Taken",
                vec![compact(self.total_healing_received_effective), rate(self.ehtps)],
            ),
            ThreatGroup => ("Threat", vec![compact(self.total_threat), rate(self.tps)]),
            MitigationGroup => (
                "DTPS",
                vec![compact(self.total_damage_taken_effective), rate(self.edtps)],
            ),
            DefensiveGroup => (
                "Defense",
                vec![pct(self.defense_pct).letter("d"), pct(self.shield_pct).letter("s")],
            ),
            PhaseGroup => {
                let phase_time = match self.current_phase {
                    Some(_) => time(self.phase_time_secs as u64),
                    None => text(&None),
                };
                ("Phase", vec![text(&self.current_phase), phase_time])
            }

            // Separators and the legacy stats show no values
            _ => ("", Vec::new()),
        };
        StatRow { label, values }
    }
}

pub(super) fn category_color(stat: PersonalStat, fallback: Color) -> Color {
    match stat.category() {
        PersonalStatCategory::Damage => colors::stat_damage(),
        PersonalStatCategory::Healing => colors::stat_healing(),
        PersonalStatCategory::Mitigation => colors::stat_mitigation(),
        // Blue for both
        PersonalStatCategory::Threat | PersonalStatCategory::Defensive => colors::stat_threat(),
        PersonalStatCategory::Utility | PersonalStatCategory::Info => fallback,
    }
}

/// Byte length of an encounter name's pull count with its separator
/// (" - 3" or " 3"), 0 without one
pub(super) fn pull_count_len(name: &str) -> usize {
    let head = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if head.len() == name.len() {
        return 0;
    }
    let head = head.strip_suffix(" - ").or_else(|| head.strip_suffix(' '));
    head.map_or(0, |h| name.len() - h.len())
}
