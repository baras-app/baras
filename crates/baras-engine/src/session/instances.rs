use baras_types::history::{AreaSeen, InstanceVisit, TimerStart};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::{AreaInfo, InstanceLineage};
use crate::encounter::lifecycle::determine_success;
use crate::encounter::{CombatEncounter, PhaseType};
use crate::log::EntityType;

/// Where the player has been, and which visits were to the same instance
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstanceLog {
    pub visits: Vec<InstanceVisit>,
    pub roaming: Option<InstanceVisit>,
    pub areas_seen: Vec<AreaSeen>,
    pub timer_starts: Vec<TimerStart>,
    /// The current area's
    pub timer_start_fired: bool,
    /// A visit that is not a return to it (a reset) starts a new encounter section and restarts the run clock.
    pub(super) lineage: Option<LiveInstance>,
    instance_reset: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct LiveInstance {
    pub judged: usize,
    pub facts: InstanceLineage,
    pub entered: String,
    pub opens_section: bool,
}

impl InstanceLog {
    /// An instanced entry (carrying its difficulty) opens a visit, anything else is roaming.
    pub fn enter_area(&mut self, area: &AreaInfo, at: NaiveDateTime, instanced: bool) {
        let at_iso = to_iso(at);
        if let Some(prev) = self.visits.last_mut()
            && prev.left.is_empty()
        {
            prev.left = at_iso.clone();
        }
        let visit = InstanceVisit {
            area_id: area.area_id,
            difficulty_id: if instanced { area.difficulty_id } else { 0 },
            entered: at_iso,
            area_name: area.area_name.clone(),
            difficulty: if instanced {
                area.difficulty_name.clone()
            } else {
                String::new()
            },
            server: area.server.clone(),
            ..Default::default()
        };
        if !self
            .areas_seen
            .iter()
            .any(|a| a.area_id == visit.area_id && a.difficulty_id == visit.difficulty_id)
        {
            self.areas_seen.push(AreaSeen {
                area_id: visit.area_id,
                area_name: visit.area_name.clone(),
                difficulty_id: visit.difficulty_id,
                difficulty: visit.difficulty.clone(),
            });
        }
        if instanced {
            self.roaming = None;
            self.visits.push(visit);
        } else {
            self.roaming = Some(visit);
        }
    }

    pub fn record_timer_start(&mut self, area: &AreaInfo, at: NaiveDateTime) {
        self.timer_starts.push(TimerStart {
            area_id: area.area_id,
            difficulty_id: area.difficulty_id,
            time: to_iso(at),
        });
    }

    /// An id from another server process than the instance being played settles the visit on the spot.
    pub fn observe_npc(&mut self, area: &AreaInfo, log_id: i64) {
        if area.difficulty_id == 0 {
            if let Some(roaming) = self.roaming.as_mut().filter(|r| r.area_id == area.area_id) {
                roaming.observe_npc(log_id);
            }
            return;
        }
        let Some(idx) = self
            .visits
            .len()
            .checked_sub(1)
            .filter(|i| self.visits[*i].area_id == area.area_id)
        else {
            return;
        };
        self.visits[idx].observe_npc(log_id);
        if let Some(live) = &self.lineage
            && live.judged != idx
            && live.facts.prefix != 0
            && live.facts.prefix != self.visits[idx].prefix
        {
            self.judge_visit(idx);
        }
    }

    /// Whether `encounter` is the first in another instance of its area, and when that instance was entered
    pub(super) fn end_fight(&mut self, encounter: &CombatEncounter) -> (bool, Option<NaiveDateTime>) {
        let area_id = encounter.ident.area_id;
        let Some(idx) = self.visits.iter().rposition(|v| Some(v.area_id) == area_id) else {
            return (false, None);
        };
        self.record_dead(idx, encounter);
        self.judge_visit(idx);
        let Some(live) = &mut self.lineage else {
            return (false, None);
        };
        (std::mem::take(&mut live.opens_section), from_iso(&live.entered))
    }

    /// Kills identify the instance: trash and a killed boss never come back without a reset
    /// (a wiped boss does; adds are shared between fights)
    fn record_dead(&mut self, idx: usize, encounter: &CombatEncounter) {
        let is_boss = encounter.active_boss_idx().is_some();
        if is_boss && !determine_success(encounter) {
            return;
        }
        let visit = &mut self.visits[idx];
        let killed = if is_boss { &mut visit.bosses } else { &mut visit.trash };
        let mut dead: Vec<i64> = encounter
            .roster
            .npcs
            .values()
            .filter(|n| n.is_dead && n.entity_type == EntityType::Npc && n.is_boss == is_boss)
            .map(|n| n.class_id)
            .collect();
        dead.sort_unstable();
        dead.dedup();
        let mut is_new = vec![true; dead.len()];
        for known in killed.iter() {
            if let Ok(at) = dead.binary_search(known) {
                is_new[at] = false;
            }
        }
        killed.extend(
            dead.into_iter()
                .zip(is_new)
                .filter_map(|(id, is_new)| is_new.then_some(id)),
        );
    }

    pub(super) fn record_boss_kill(&mut self, kind: PhaseType) {
        if let Some(live) = &mut self.lineage {
            live.facts.record_kill(kind == PhaseType::Flashpoint);
        }
    }

    /// A return to the instance being played continues it, a reset replaces it; later calls only fold in new evidence.
    fn judge_visit(&mut self, idx: usize) {
        let visit = &self.visits[idx];
        match &mut self.lineage {
            Some(live) if self.visits[live.judged].area_id == visit.area_id => {
                if live.judged != idx {
                    let evidence = visit.prefix != 0 && live.facts.prefix != 0;
                    // Only newer NPCs on the same process and nothing dead yet:
                    // a reset would show as something dying again, so wait for it
                    if evidence
                        && self.visits[live.judged].difficulty_id == visit.difficulty_id
                        && visit.prefix == live.facts.prefix
                        && visit.min_ctr > live.facts.max_ctr
                        && visit.trash.is_empty()
                        && visit.bosses.is_empty()
                    {
                        return;
                    }
                    if evidence
                        && (self.visits[live.judged].difficulty_id != visit.difficulty_id
                            || !live.facts.continues(visit, true))
                    {
                        live.facts = InstanceLineage::default();
                        live.entered.clone_from(&visit.entered);
                        live.opens_section = true;
                        self.instance_reset = true;
                    }
                    live.judged = idx;
                }
                live.facts.absorb(visit);
            }
            lineage => {
                let mut facts = InstanceLineage::default();
                facts.absorb(visit);
                *lineage = Some(LiveInstance {
                    judged: idx,
                    facts,
                    entered: visit.entered.clone(),
                    opens_section: false,
                });
            }
        }
    }

    /// When its clock started, if the instance being played turned out to be a new one since the last call
    pub fn take_reset(&mut self) -> Option<Option<NaiveDateTime>> {
        if !std::mem::take(&mut self.instance_reset) {
            return None;
        }
        let live = self.lineage.as_ref()?;
        let area_id = self.visits[live.judged].area_id;
        Some(
            self.timer_starts
                .iter()
                .find(|t| t.area_id == area_id && t.time >= live.entered)
                .and_then(|t| from_iso(&t.time)),
        )
    }

    /// The lineage's first entry while in its area and difficulty (an unjudged reset is corrected by
    /// `GameSignal::InstanceReset` at the first fight), else the area's entry. ISO 8601.
    fn entered(&self, area: &AreaInfo) -> Option<String> {
        if let Some(live) = &self.lineage
            && let judged = &self.visits[live.judged]
            && area.difficulty_id != 0
            && judged.area_id == area.area_id
            && judged.difficulty_id == area.difficulty_id
        {
            return Some(live.entered.clone());
        }
        area.entered_at.map(to_iso)
    }

    /// The first start in the instance being played, or the first of `pulls` in it
    pub(super) fn run_start(
        &self,
        area: &AreaInfo,
        pulls: impl Iterator<Item = NaiveDateTime>,
    ) -> Option<NaiveDateTime> {
        let entered = self.entered(area)?;
        let entered_at = from_iso(&entered);
        self.timer_starts
            .iter()
            .filter(|t| t.area_id == area.area_id && t.time >= entered)
            .filter_map(|t| from_iso(&t.time))
            .chain(pulls.filter(|pull| entered_at.is_some_and(|entered| *pull >= entered)))
            .min()
    }
}

const ISO: &str = "%Y-%m-%dT%H:%M:%S";

fn to_iso(time: NaiveDateTime) -> String {
    time.format(ISO).to_string()
}

fn from_iso(time: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(time, ISO).ok()
}
