use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggroSegment {
    pub start: f32,
    pub end: f32,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggroShare {
    pub name: String,
    pub is_player: bool,
    pub secs: f32,
}

/// Enemy names are numbered ("Name #2") when several instances share one, here and wherever an enemy is named
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggroRow {
    pub name: String,
    /// 0 for a player
    pub instance_id: i64,
    pub is_boss: bool,
    pub secs: f32,
    /// Longest first
    pub shares: Vec<AggroShare>,
    pub segments: Vec<AggroSegment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreatEventKind {
    Taunt,
    AoeTaunt,
    Drop,
}

/// Read from the enemy's next target change within `TAUNT_SETTLE_SECS`; no change is no outcome (the log doesn't say
/// why)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TauntOutcome {
    TookAggro,
    AlreadyHad,
    NoSwitch,
}

/// Enemies turn 0.5 s after a taunt on average, up to ~1.6 s (three raid logs); later is something else
pub const TAUNT_SETTLE_SECS: f32 = 3.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatEventTarget {
    pub name: String,
    /// Negative for a drop
    pub amount: f32,
    pub outcome: Option<TauntOutcome>,
    /// Who it was on before a taunt that took aggro, or who it turned to instead; empty for no target
    pub other: String,
    /// Empty for none
    pub overlapped: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatEvent {
    pub time_secs: f32,
    pub kind: ThreatEventKind,
    pub source: String,
    /// 0 when the log does not tie the taunt to an ability
    pub ability_id: i64,
    pub ability_name: String,
    pub targets: Vec<ThreatEventTarget>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreatReport {
    /// Bosses first, then by time with a target
    pub enemies: Vec<AggroRow>,
    pub players: Vec<AggroRow>,
    pub events: Vec<ThreatEvent>,
    pub deaths: Vec<(String, f32)>,
}

impl AggroRow {
    pub fn new(
        name: String,
        instance_id: i64,
        is_boss: bool,
        segments: Vec<AggroSegment>,
        is_player: impl Fn(&str) -> bool,
    ) -> Self {
        let mut shares: Vec<AggroShare> = Vec::new();
        for s in &segments {
            let secs = s.end - s.start;
            match shares.iter_mut().find(|x| x.name == s.target) {
                Some(share) => share.secs += secs,
                None => shares.push(AggroShare {
                    name: s.target.clone(),
                    is_player: is_player(&s.target),
                    secs,
                }),
            }
        }
        shares.sort_by(|a, b| b.secs.total_cmp(&a.secs));
        Self {
            name,
            instance_id,
            is_boss,
            secs: shares.iter().map(|s| s.secs).sum(),
            shares,
            segments,
        }
    }

    pub fn sort(rows: &mut [Self]) {
        rows.sort_by(|a, b| b.is_boss.cmp(&a.is_boss).then(b.secs.total_cmp(&a.secs)));
    }

    fn clipped(&self, start: f32, end: f32) -> Option<Self> {
        let segments: Vec<AggroSegment> = self
            .segments
            .iter()
            .filter(|s| s.end > start && s.start < end)
            .map(|s| AggroSegment {
                start: s.start.max(start),
                end: s.end.min(end),
                target: s.target.clone(),
            })
            .collect();
        (!segments.is_empty()).then(|| {
            let is_player = |n: &str| self.shares.iter().any(|s| s.name == n && s.is_player);
            Self::new(self.name.clone(), self.instance_id, self.is_boss, segments, is_player)
        })
    }
}

impl ThreatReport {
    /// Taunt outcomes stay as read over the whole fight, so a range edge never cuts one off
    pub fn clipped(&self, start: f32, end: f32) -> Self {
        let rows = |rows: &[AggroRow]| {
            let mut out: Vec<AggroRow> = rows.iter().filter_map(|r| r.clipped(start, end)).collect();
            AggroRow::sort(&mut out);
            out
        };
        let within = |t: f32| t >= start && t <= end;
        Self {
            enemies: rows(&self.enemies),
            players: rows(&self.players),
            events: self.events.iter().filter(|e| within(e.time_secs)).cloned().collect(),
            deaths: self.deaths.iter().filter(|d| within(d.1)).cloned().collect(),
        }
    }
}
