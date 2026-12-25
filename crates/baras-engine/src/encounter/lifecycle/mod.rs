mod outcome;
mod pve;
mod pvp;
mod tick;
#[cfg(test)]
mod tick_tests;

use chrono::{NaiveDateTime, TimeDelta};

use crate::encounter::{CombatEncounter, identification, metrics, roster};
use crate::log::CombatEvent;
use crate::session::Session;
use crate::signal::GameSignal;

pub(crate) use outcome::{determine_success, is_likely_wipe, revoke_victory_on_wipe, victory_trigger_armed};
pub(crate) use pve::advance_combat_state;
pub(crate) use tick::tick_combat_state;

const COMBAT_TIMEOUT_SECONDS: i64 = 60;

/// Merges fake combat splits (loot chest "enemies", Kephess SM walker)
const BOSS_COMBAT_EXIT_GRACE_SECS: i64 = 3;

const TRASH_COMBAT_EXIT_GRACE_SECS: i64 = 1;

/// After the local player gets revive immunity in a boss fight, kill targets still alive after this = wipe.
const REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS: i64 = 5;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum EncounterState {
    #[default]
    NotStarted,
    InCombat,
    PostCombat {
        exit_time: NaiveDateTime,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Lifecycle {
    pub state: EncounterState,
    pub enter_combat_time: Option<NaiveDateTime>,
    pub exit_combat_time: Option<NaiveDateTime>,
    /// Last combat activity
    pub last_damage_time: Option<NaiveDateTime>,
    pub combat_time_secs: f32,
    /// Part of the kill or wipe verdict
    pub ended: Option<EndReason>,
    /// Decides success; for `hold_combat_until_victory` bosses it also lets ExitCombat end the pull.
    pub victory_triggered: bool,
    /// Used as the encounter end time
    pub victory_triggered_at: Option<NaiveDateTime>,
    /// Warzones only: they never split on ExitCombat, so zoning out backdates the end to the final ExitCombat.
    pub last_exit_combat_time: Option<NaiveDateTime>,
    /// Stays set when an EnterCombat inside the window restores combat (a fake split: loot chest "enemies", Kephess
    /// SM walker), so a second exit inside it ends the pull.
    pub grace_exit: Option<NaiveDateTime>,
    /// Dummy parses only: local player's last damage after ExitCombat, so duration/APM match Parsely (EnterCombat →
    /// last damage).
    pub grace_damage_end: Option<NaiveDateTime>,
}

impl Lifecycle {
    pub fn is_active(&self) -> bool {
        matches!(self.state, EncounterState::InCombat | EncounterState::PostCombat { .. })
    }

    pub(crate) fn ended_as_wipe(&self) -> bool {
        match self.ended {
            Some(EndReason::ReviveTimeout | EndReason::Repull) => true,
            // Leaving mid-fight is a wipe unless the victory trigger already fired
            Some(EndReason::ZoneOut) => !self.victory_triggered,
            _ => false,
        }
    }

    // ─── Combat time ────────────────────────────────────────────────────────

    /// 0 before EnterCombat
    pub fn combat_secs_at(&self, timestamp: NaiveDateTime) -> f32 {
        self.enter_combat_time
            .map(|start| (timestamp - start).num_milliseconds().max(0) as f32 / 1000.0)
            .unwrap_or(0.0)
    }

    /// Capped at `effective_end_time()` once combat has ended, so grace-period events don't inflate
    /// `MAX(combat_time_secs)` (the query layer's duration). `None` before combat starts.
    pub fn compute_combat_time_secs(&self, event_timestamp: NaiveDateTime) -> Option<f32> {
        self.enter_combat_time.map(|start| {
            let effective_ts = self
                .effective_end_time()
                .map(|end| event_timestamp.min(end))
                .unwrap_or(event_timestamp);
            (effective_ts - start).num_milliseconds() as f32 / 1000.0
        })
    }

    /// Returns (old_time, new_time) for threshold checking. Never goes back: a line written late would cross a
    /// threshold twice
    pub(crate) fn update_combat_time(&mut self, current_timestamp: NaiveDateTime) -> (f32, f32) {
        let old_time = self.combat_time_secs;
        self.combat_time_secs = old_time.max(self.combat_secs_at(current_timestamp));
        (old_time, self.combat_time_secs)
    }

    // ─── Duration ───────────────────────────────────────────────────────────

    /// The victory trigger time when set (when the boss actually died), else exit_combat_time, extended on dummy
    /// parses to the local player's last grace-window damage.
    pub(crate) fn effective_end_time(&self) -> Option<NaiveDateTime> {
        self.victory_triggered_at.or_else(|| {
            self.exit_combat_time
                .map(|exit| self.grace_damage_end.map_or(exit, |d| d.max(exit)))
        })
    }

    /// `now` is game time, used while the fight is in progress. `None` before EnterCombat
    pub(crate) fn duration_ms(&self, now: NaiveDateTime) -> Option<i64> {
        let enter = self.enter_combat_time?;
        let mut duration = self.effective_end_time().unwrap_or(now).signed_duration_since(enter);

        if duration.num_milliseconds().is_negative() {
            duration = duration.checked_add(&TimeDelta::days(1))?;
        }

        Some(duration.num_milliseconds())
    }

    pub fn duration_seconds(&self, now: NaiveDateTime) -> Option<i64> {
        Some(self.duration_ms(now)? / 1000)
    }
}

/// Gives `event` to the encounter still waiting for combat: as the event that starts it, or as one of the lines
/// before it. Returns the `CombatStarted`.
pub(crate) fn open_with(event: &CombatEvent, cache: &mut Session, starts_combat: bool) -> Option<GameSignal> {
    let local_player_id = cache.player.id;
    let enc = cache.current_encounter_mut();
    if starts_combat {
        enc.ident.boss_engaged = identification::detect_boss_pull(enc, event);
        enc.lifecycle.state = EncounterState::InCombat;
        enc.lifecycle.enter_combat_time = Some(event.timestamp);
        tracing::info!(fight = enc.id, at = %event.timestamp, area = enc.ident.area_name.as_deref(), "Fight started");
        roster::track_event_entities(enc, event);
        // A rez cast before the pull is only still coming if the local player is down
        if !enc.roster.players.get(&local_player_id).is_some_and(|p| p.is_dead) {
            enc.revives.battle_rez_casters.clear();
        }
    }
    metrics::accumulate_data(enc, event, local_player_id);
    starts_combat.then_some(GameSignal::CombatStarted {
        timestamp: event.timestamp,
        encounter_id: enc.id,
    })
}

// ─── Time rules, shared by the event path and the wall-clock tick ───────────

pub(crate) fn within_grace_window(enc: &CombatEncounter, now: NaiveDateTime) -> bool {
    let Some(exit_time) = enc.lifecycle.grace_exit else {
        return false;
    };
    now < grace_over_at(enc, exit_time)
}

/// The window counts whole seconds, so its last one is included
fn grace_over_at(enc: &CombatEncounter, exit_time: NaiveDateTime) -> NaiveDateTime {
    let grace_secs = if enc.active_boss_idx().is_some() {
        BOSS_COMBAT_EXIT_GRACE_SECS
    } else {
        TRASH_COMBAT_EXIT_GRACE_SECS
    };
    exit_time + TimeDelta::seconds(grace_secs + 1)
}

struct Timeout {
    due: NaiveDateTime,
    exit_time: NaiveDateTime,
    reason: EndReason,
}

/// The first one decides when both are due
fn timeouts(enc: &CombatEncounter) -> impl Iterator<Item = Timeout> {
    // No damage for a minute. Bosses that hold combat until victory have long quiet phases (e.g. Coratanni) and never
    // time out.
    let quiet = enc
        .lifecycle
        .last_damage_time
        .filter(|_| !enc.ident.holds_until_victory())
        .map(|last_activity| Timeout {
            due: last_activity + TimeDelta::seconds(COMBAT_TIMEOUT_SECONDS),
            exit_time: last_activity,
            reason: EndReason::Timeout,
        });
    // Medcenter revive: trash always ends. A boss pull ends if kill targets are alive, or if it holds combat until a
    // victory that has not come.
    let revived = enc
        .revives
        .immunity_time
        .filter(|_| {
            enc.active_boss_idx().is_none()
                || is_likely_wipe(enc)
                || (enc.ident.holds_until_victory() && !enc.lifecycle.victory_triggered)
        })
        .map(|revive_time| Timeout {
            due: revive_time + TimeDelta::seconds(REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS),
            exit_time: revive_time,
            reason: EndReason::ReviveTimeout,
        });
    quiet.into_iter().chain(revived)
}

fn due_timeout(enc: &CombatEncounter, now: NaiveDateTime) -> Option<(NaiveDateTime, EndReason)> {
    timeouts(enc)
        .find(|timeout| now >= timeout.due)
        .map(|timeout| (timeout.exit_time, timeout.reason))
}

/// When the fight ends if no more lines come
pub(crate) fn ends_quietly_at(enc: &CombatEncounter) -> Option<NaiveDateTime> {
    match enc.lifecycle.state {
        EncounterState::NotStarted => None,
        EncounterState::InCombat if enc.is_pvp() => None,
        EncounterState::InCombat => {
            // An out-of-combat revive opens the grace window at the next line or tick
            let revived = enc
                .revives
                .ooc_revive_time
                .filter(|_| enc.lifecycle.grace_exit.is_none());
            timeouts(enc)
                .map(|timeout| timeout.due)
                .chain(revived.map(|exit_time| grace_over_at(enc, exit_time)))
                .min()
        }
        EncounterState::PostCombat { .. } => enc.lifecycle.grace_exit.map(|exit_time| grace_over_at(enc, exit_time)),
    }
}

/// `determine_success` reads it for the kill or wipe verdict.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EndReason {
    /// ExitCombat, kill targets dead or a raid wipe: the encounter state decides
    Exit,
    /// No damage for `COMBAT_TIMEOUT_SECONDS`
    Timeout,
    /// Local player took a medcenter revive and the fight did not go on
    ReviveTimeout,
    /// Local player entered combat again after a medcenter revive
    Repull,
    /// The boss reset and was pulled again without a wipe
    Reset,
    /// A boss engaged while the raid was still on the pack before it
    PulledDuringTrash,
    /// Local player left the area
    ZoneOut,
    /// Client quit, crash
    LogEnd,
    /// With the result the PvP rules worked out
    Pvp { success: bool },
}

/// Leaves combat unless a grace window already did, emits `CombatEnded` and makes a fresh encounter current.
fn end_combat(cache: &mut Session, signals: &mut Vec<GameSignal>, exit_time: NaiveDateTime, reason: EndReason) {
    let enc = cache.current_encounter_mut();
    enc.lifecycle.ended = Some(reason);
    if reason == EndReason::PulledDuringTrash {
        identification::demote_to_trash(enc);
    }
    if !matches!(enc.lifecycle.state, EncounterState::PostCombat { .. }) {
        // A match quit in the middle keeps the deaths up to the zone-out
        if !matches!(reason, EndReason::Pvp { .. }) {
            roster::drop_deaths_after(enc, exit_time);
        }
        exit_combat(enc, exit_time);
    }

    // The demoted trash fight keeps its own verdict in the summary, but the signal must not report a kill: handlers
    // saw a boss detected in this pull.
    let success = reason != EndReason::PulledDuringTrash && determine_success(enc);
    if !success {
        enc.challenges.drop_after_exit();
    }
    tracing::info!(
        fight = enc.id,
        boss = enc.boss_or_trash(),
        reason = ended_because(enc, reason, success),
        success,
        at = %exit_time,
        "Fight ended"
    );
    signals.push(GameSignal::CombatEnded {
        timestamp: exit_time,
        end_time: enc.lifecycle.effective_end_time().unwrap_or(exit_time),
        encounter_id: enc.id,
        success,
    });
    cache.push_new_encounter();
}

/// For the log line: what a person would call it
fn ended_because(enc: &CombatEncounter, reason: EndReason, success: bool) -> &'static str {
    match reason {
        EndReason::Exit if enc.roster.all_players_dead => "everyone died",
        EndReason::Exit if enc.lifecycle.victory_triggered => "victory trigger",
        EndReason::Exit if success && enc.active_boss_definition().is_some() => "boss killed",
        EndReason::Exit => "left combat",
        EndReason::Timeout => "no damage for too long",
        EndReason::ReviveTimeout => "medcenter revive, the fight did not go on",
        EndReason::Repull => "entered combat again after a medcenter revive",
        EndReason::Reset => "boss reset",
        EndReason::PulledDuringTrash => "boss pulled during trash",
        EndReason::ZoneOut => "left the area",
        EndReason::LogEnd => "log ended",
        EndReason::Pvp { .. } => "pvp match rules",
    }
}

/// Once no more events can arrive. Returns its `CombatEnded` for the caller to dispatch.
pub fn end_open_combat(cache: &mut Session, exit_time: NaiveDateTime) -> Option<GameSignal> {
    let (exit_time, reason) = match cache.current_encounter().lifecycle.state {
        EncounterState::NotStarted => return None,
        EncounterState::InCombat => (exit_time, EndReason::LogEnd),
        EncounterState::PostCombat { exit_time } => (exit_time, EndReason::Exit),
    };
    let mut signals = Vec::new();
    end_combat(cache, &mut signals, exit_time, reason);
    signals.pop()
}

/// An EnterCombat inside the grace window restores combat, otherwise the window running out ends the pull.
fn open_grace_window(enc: &mut CombatEncounter, exit_time: NaiveDateTime) {
    enc.lifecycle.grace_exit = Some(exit_time);
    exit_combat(enc, exit_time);
}

/// Combat went on past the window, so the exit was a fake one. After a victory only the chest is left to fight.
fn forget_corrected_exit(enc: &mut CombatEncounter) {
    enc.lifecycle.grace_exit = None;
    if !enc.lifecycle.victory_triggered {
        enc.challenges.resume();
    }
}

fn exit_combat(enc: &mut CombatEncounter, exit_time: NaiveDateTime) {
    enc.lifecycle.exit_combat_time = Some(exit_time);
    enc.lifecycle.state = EncounterState::PostCombat { exit_time };
    let duration = enc.lifecycle.duration_seconds(exit_time).unwrap_or(0) as f32;
    enc.challenges.finalize(exit_time, duration);
}
