//! The cues of a live run in a form that two runs can be compared by

use std::collections::HashSet;

use chrono::NaiveDateTime;

use baras_core::context::resolve;
use baras_core::effects::NewTargetInfo;
use baras_core::timers::{Cue, CueKind};

#[derive(Default)]
pub struct CueLog {
    /// Cues at or before it are left out
    pub stale_cutoff: NaiveDateTime,
    /// Countdown alerts come again on every tick; written once
    counting: HashSet<String>,
    pub lines: Vec<String>,
}

impl CueLog {
    pub fn add(&mut self, at: NaiveDateTime, cues: Vec<Cue>, targets: Vec<NewTargetInfo>) {
        let mut heard: Vec<String> = targets
            .iter()
            .map(|target| format!("target {} {}", target.entity_id, resolve(target.name)))
            .collect();
        let mut counting = HashSet::new();
        for cue in cues.into_iter().filter(|cue| cue.time.naive() > self.stale_cutoff) {
            let what = match &cue.kind {
                CueKind::Countdown { seconds, .. } => format!("count {seconds}"),
                CueKind::Sound { file } => format!("sound {file:?} {:?}", cue.speech),
                CueKind::Text(alert) => {
                    if alert.remaining_secs.is_some() {
                        counting.insert(cue.id.clone());
                        if self.counting.contains(&cue.id) {
                            continue;
                        }
                    }
                    format!("text {:?}", alert.text)
                }
            };
            let time = cue.time.naive().format("%H:%M:%S%.3f");
            heard.push(format!("{:?} {} due {time} {what}", cue.source, cue.id));
        }
        self.counting = counting;

        // Within one tick the order is that of a hash map
        heard.sort();
        let at = at.format("%H:%M:%S%.3f");
        self.lines.extend(heard.into_iter().map(|line| format!("{at} {line}")));
    }
}
