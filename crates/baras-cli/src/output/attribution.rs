use super::signal::SignalRecord;
use super::{SignalConverter, SignalMessage};
use baras_engine::{CombatEvent, GameTime, Signal};

/// As the engine takes it for a death's own line
const DEATH_LINE_DELAY_SECS: i64 = 3;

/// Gives signals the fight they belong to. That is known only once the fight has ended: its end is often dated back,
/// and by then the run back and the seconds after it have been read too.
#[derive(Debug, Default)]
pub struct FightAttribution {
    converter: SignalConverter,
    open: Option<OpenPull>,
}

#[derive(Debug)]
struct OpenPull {
    id: u64,
    start: GameTime,
    held: Vec<SignalMessage>,
}

impl FightAttribution {
    /// The messages now settled, in log order. `is_boss_fight` is asked about a fight that just ended: one demoted
    /// to trash loses its boss signals.
    pub fn push(&mut self, signals: &[Signal], is_boss_fight: impl Fn(u64) -> bool) -> Vec<SignalMessage> {
        let mut out = Vec::new();
        for signal in signals {
            let Some(message) = self.converter.convert(signal) else {
                continue;
            };
            if let Signal::CombatStarted { timestamp, fight_id } = signal {
                out.extend(self.finish());
                self.open = Some(OpenPull {
                    id: *fight_id,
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
            if let Signal::CombatEnded { end_time, .. } = signal
                && let Some(ended) = self.open.take()
            {
                let boss_fight = is_boss_fight(ended.id);
                out.extend(ended.close(*end_time, boss_fight));
            }
        }
        out
    }

    /// The log names the killer in a line of its own, after the 0 HP that already was the death
    pub fn death_line(&mut self, line: &CombatEvent) {
        let (dead, by) = (line.target.id, line.source.id);
        let Some(open) = self.open.as_mut().filter(|_| by != 0 && by != dead) else {
            return;
        };
        let mut lately = open.held.iter_mut().rev();
        let death = lately.find_map(|m| match &mut m.signal {
            SignalRecord::EntityDeath {
                entity_id, killer_id, ..
            } if *entity_id == dead => Some((m.t, killer_id)),
            _ => None,
        });
        if let Some((at, killer_id)) = death
            && (line.timestamp - at).num_seconds() <= DEATH_LINE_DELAY_SECS
        {
            killer_id.get_or_insert(by);
        }
    }

    /// What a fight that never ended still holds, without a fight
    pub fn finish(&mut self) -> Vec<SignalMessage> {
        self.open.take().map(|open| open.held).unwrap_or_default()
    }
}

impl OpenPull {
    fn close(self, end: GameTime, boss_fight: bool) -> impl Iterator<Item = SignalMessage> {
        let Self { id, start, held } = self;
        held.into_iter()
            .filter(move |m| boss_fight || !m.signal.needs_boss())
            .map(move |mut m| {
                let inside = !m.signal.is_session_wide() && (start..=end).contains(&m.t);
                m.fight_id = (inside || m.signal.bounds_fight()).then_some(id);
                m
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_engine::Name;
    use baras_engine::log::{Entity, EntityKind};

    fn at(sec: u32) -> GameTime {
        GameTime::from_iso(&format!("2026-01-26T20:00:{sec:02}")).unwrap()
    }

    fn death(sec: u32) -> Signal {
        let player = Entity {
            id: sec as i64,
            name: Name::new("Vexa"),
            kind: EntityKind::Player,
            ..Default::default()
        };
        Signal::EntityDeath {
            entity: (&player).into(),
            killer_id: None,
            timestamp: at(sec),
        }
    }

    #[test]
    fn deaths_after_the_end_carry_no_pull() {
        let mut fights = FightAttribution::default();
        let mut out = fights.push(&[death(1)], |_| true);
        out.extend(fights.push(
            &[Signal::CombatStarted {
                timestamp: at(10),
                fight_id: 7,
            }],
            |_| true,
        ));
        // In the fight, on its last instant, in the grace window, on the run back
        for sec in [12, 20, 22, 40] {
            assert!(fights.push(&[death(sec)], |_| true).is_empty());
        }
        out.extend(fights.push(
            &[Signal::CombatEnded {
                timestamp: at(21),
                end_time: at(20),
                fight_id: 7,
                success: true,
            }],
            |_| true,
        ));

        let deaths: Vec<_> = out
            .iter()
            .filter_map(|m| match m.signal {
                SignalRecord::EntityDeath { entity_id, .. } => Some((entity_id, m.fight_id)),
                _ => None,
            })
            .collect();
        assert_eq!(
            deaths,
            [(1, None), (12, Some(7)), (20, Some(7)), (22, None), (40, None)]
        );
    }
}
