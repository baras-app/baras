use chrono::NaiveDateTime;

use super::{SignalConverter, SignalMessage};
use baras_engine::GameSignal;

/// Gives signals the fight they belong to. That is known only once the fight has ended: its end is often dated back,
/// and by then the run back and the seconds after it have been read too.
#[derive(Debug, Default)]
pub struct PullAttribution {
    converter: SignalConverter,
    open: Option<OpenPull>,
}

#[derive(Debug)]
struct OpenPull {
    id: u64,
    start: NaiveDateTime,
    held: Vec<SignalMessage>,
}

impl PullAttribution {
    /// The messages now settled, in log order. `is_boss_fight` is asked about a fight that just ended: one demoted
    /// to trash loses its boss signals.
    pub fn push(&mut self, signals: &[GameSignal], is_boss_fight: impl Fn(u64) -> bool) -> Vec<SignalMessage> {
        let mut out = Vec::new();
        for signal in signals {
            let Some(message) = self.converter.convert(signal) else {
                continue;
            };
            if let GameSignal::CombatStarted {
                timestamp,
                encounter_id,
            } = signal
            {
                out.extend(self.finish());
                self.open = Some(OpenPull {
                    id: *encounter_id,
                    start: *timestamp,
                    held: vec![message],
                });
                continue;
            }
            let Some(open) = &mut self.open else {
                out.push(message);
                continue;
            };
            open.held.push(message);
            if let GameSignal::CombatEnded { end_time, .. } = signal
                && let Some(ended) = self.open.take()
            {
                let boss_fight = is_boss_fight(ended.id);
                out.extend(ended.close(*end_time, boss_fight));
            }
        }
        out
    }

    /// What a fight that never ended still holds, without a pull
    pub fn finish(&mut self) -> Vec<SignalMessage> {
        self.open.take().map(|open| open.held).unwrap_or_default()
    }
}

impl OpenPull {
    fn close(self, end: NaiveDateTime, boss_fight: bool) -> impl Iterator<Item = SignalMessage> {
        let Self { id, start, held } = self;
        held.into_iter()
            .filter(move |m| boss_fight || !m.signal.needs_boss())
            .map(move |mut m| {
                let inside = !m.signal.is_session_wide() && (start..=end).contains(&m.t);
                m.pull = (inside || m.signal.bounds_fight()).then_some(id);
                m
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::signal::Signal;
    use baras_engine::intern;
    use baras_engine::log::{Entity, EntityType};

    fn at(sec: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 1, 26)
            .and_then(|d| d.and_hms_opt(20, 0, sec))
            .unwrap()
    }

    fn death(sec: u32) -> GameSignal {
        let player = Entity {
            log_id: sec as i64,
            name: intern("Vexa"),
            entity_type: EntityType::Player,
            ..Default::default()
        };
        GameSignal::EntityDeath {
            entity: (&player).into(),
            killer_id: 0,
            timestamp: at(sec),
        }
    }

    #[test]
    fn deaths_after_the_end_carry_no_pull() {
        let mut pulls = PullAttribution::default();
        let mut out = pulls.push(&[death(1)], |_| true);
        out.extend(pulls.push(
            &[GameSignal::CombatStarted {
                timestamp: at(10),
                encounter_id: 7,
            }],
            |_| true,
        ));
        // In the fight, on its last instant, in the grace window, on the run back
        for sec in [12, 20, 22, 40] {
            assert!(pulls.push(&[death(sec)], |_| true).is_empty());
        }
        out.extend(pulls.push(
            &[GameSignal::CombatEnded {
                timestamp: at(21),
                end_time: at(20),
                encounter_id: 7,
                success: true,
            }],
            |_| true,
        ));

        let deaths: Vec<_> = out
            .iter()
            .filter_map(|m| match m.signal {
                Signal::EntityDeath { entity_id, .. } => Some((entity_id, m.pull)),
                _ => None,
            })
            .collect();
        assert_eq!(
            deaths,
            [(1, None), (12, Some(7)), (20, Some(7)), (22, None), (40, None)]
        );
    }
}
