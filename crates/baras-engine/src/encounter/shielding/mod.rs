//! Splits each absorbed amount across the target's live shields and credits their casters.

mod events;

pub(crate) use events::track_shields;

use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::game_data::{base_ability_id, get_shield_info};
use crate::game_time::GameTime;

/// Removed shields stay creditable this long
const REMOVED_GRACE_MS: i64 = 1_000;
/// Window after a removal for a breaking hit with no absorbed amount
const UNLOGGED_BREAK_MS: i64 = 50;
/// Unremoved shields stay creditable this long after their last apply or recast
const UNREMOVED_TIMEOUT_MS: i64 = 30_000;
/// Window for a shield cast's ApplyEffect after its AbilityActivate
const RECAST_APPLY_MS: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldCredit {
    pub effect_id: i64,
    pub source_id: i64,
    pub amount: i64,
}

/// An absorb on somebody, as far as the log shows: what it still holds is an estimate
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbsorbShield {
    pub target_id: i64,
    pub source_id: i64,
    pub effect_id: i64,
    pub applied_at: GameTime,
    /// None = unlimited
    pub remaining: Option<i64>,
    /// Hits left, for one that counts them
    pub charges: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ShieldInstance {
    effect_id: i64,
    source_id: i64,
    source_rating: Option<u16>,
    applied_at: NaiveDateTime,
    removed_at: Option<NaiveDateTime>,
    /// Estimated; `i64::MAX` for unlimited shields
    remaining: i64,
    /// Fully absorbed hits left for charge-based shields (Decoy, Ballistic Dampers)
    charges: Option<u32>,
}

impl ShieldInstance {
    fn is_live(&self, at: NaiveDateTime) -> bool {
        let removed_ok = self
            .removed_at
            .is_none_or(|r| at.signed_duration_since(r).num_milliseconds() <= REMOVED_GRACE_MS);
        removed_ok
            && self.charges != Some(0)
            && at.signed_duration_since(self.applied_at).num_milliseconds() <= UNREMOVED_TIMEOUT_MS
    }
}

/// Session-scoped, so shields cast before a pull still count in it
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShieldTracker {
    /// Target log id → its shields in cast order
    targets: BTreeMap<i64, Vec<ShieldInstance>>,
    /// Of the current event (cleared on every damage line)
    credits: Vec<ShieldCredit>,
    /// (caster, ability id, time) still waiting for its ApplyEffect
    pending_recast: Option<(i64, i64, NaiveDateTime)>,
}

impl ShieldTracker {
    /// `charges`: the apply line's charge count (0 when it has none)
    pub(crate) fn apply(
        &mut self,
        target_id: i64,
        effect_id: i64,
        source_id: i64,
        charges: i32,
        caster_rating: Option<u16>,
        at: NaiveDateTime,
    ) {
        let Some(info) = get_shield_info(effect_id) else {
            return;
        };
        if self
            .pending_recast
            .is_some_and(|(src, ability, _)| src == source_id && base_ability_id(ability) == base_ability_id(effect_id))
        {
            self.pending_recast = None;
        }
        let shields = self.targets.entry(target_id).or_default();
        shields.retain(|s| s.is_live(at) && !(s.effect_id == effect_id && s.source_id == source_id));
        shields.push(ShieldInstance {
            effect_id,
            source_id,
            source_rating: caster_rating,
            applied_at: at,
            removed_at: None,
            remaining: info.capacity(caster_rating).unwrap_or(i64::MAX),
            charges: (charges > 0).then_some(charges as u32),
        });
    }

    /// A shield cast with no ApplyEffect following it refreshes the caster's most recently applied instance
    pub(crate) fn recast(&mut self, source_id: i64, ability_id: i64, at: NaiveDateTime) {
        if get_shield_info(ability_id).is_some() {
            self.pending_recast = Some((source_id, ability_id, at));
        }
    }

    pub(crate) fn resolve_recast(&mut self, at: NaiveDateTime) {
        let Some((source_id, ability_id, cast_at)) = self.pending_recast else {
            return;
        };
        if at.signed_duration_since(cast_at).num_milliseconds() <= RECAST_APPLY_MS {
            return;
        }
        self.pending_recast = None;
        let base = base_ability_id(ability_id);
        let latest = self
            .targets
            .values_mut()
            .flat_map(|shields| shields.iter_mut())
            .filter(|s| s.source_id == source_id && s.removed_at.is_none() && base_ability_id(s.effect_id) == base)
            .max_by_key(|s| s.applied_at);
        if let Some(shield) = latest
            && let Some(info) = get_shield_info(shield.effect_id)
        {
            shield.applied_at = cast_at;
            shield.remaining = info.capacity(shield.source_rating).unwrap_or(i64::MAX);
        }
    }

    pub fn remove(&mut self, target_id: i64, effect_id: i64, source_id: i64, at: NaiveDateTime) {
        if let Some(shield) = self.targets.get_mut(&target_id).and_then(|shields| {
            shields
                .iter_mut()
                .find(|s| s.effect_id == effect_id && s.source_id == source_id && s.removed_at.is_none())
        }) {
            shield.removed_at = Some(at);
        }
    }

    /// `full`: the whole hit was absorbed (spends a charge). Credits stay readable through [`Self::credits`] until
    /// the next call.
    pub fn attribute(&mut self, target_id: i64, absorbed: i64, full: bool, at: NaiveDateTime) -> &[ShieldCredit] {
        self.credits.clear();
        if absorbed <= 0 {
            return &self.credits;
        }
        let Some(shields) = self.targets.get_mut(&target_id) else {
            return &self.credits;
        };
        shields.retain(|s| s.is_live(at));
        if shields.is_empty() {
            self.targets.remove(&target_id);
            return &self.credits;
        }
        // Unlimited first, then cast order (stable sort)
        shields.sort_by_key(|s| s.remaining != i64::MAX);

        let last = shields.len() - 1;
        let mut left = absorbed;
        for (i, shield) in shields.iter_mut().enumerate() {
            let take = if i == last { left } else { left.min(shield.remaining) };
            if take <= 0 {
                continue;
            }
            if shield.remaining != i64::MAX {
                shield.remaining -= take;
            }
            if full && let Some(c) = &mut shield.charges {
                *c = c.saturating_sub(1);
            }
            left -= take;
            match self
                .credits
                .iter_mut()
                .find(|c| c.source_id == shield.source_id && c.effect_id == shield.effect_id)
            {
                Some(c) => c.amount += take,
                None => self.credits.push(ShieldCredit {
                    effect_id: shield.effect_id,
                    source_id: shield.source_id,
                    amount: take,
                }),
            }
            if left == 0 {
                break;
            }
        }
        &self.credits
    }

    pub fn attribute_unlogged_break(&mut self, target_id: i64, at: NaiveDateTime) -> &[ShieldCredit] {
        self.credits.clear();
        let Some(shields) = self.targets.get_mut(&target_id) else {
            return &self.credits;
        };
        for shield in shields.iter_mut() {
            let broke = shield
                .removed_at
                .is_some_and(|r| at.signed_duration_since(r).num_milliseconds() <= UNLOGGED_BREAK_MS);
            if broke && shield.remaining > 0 && shield.remaining != i64::MAX {
                self.credits.push(ShieldCredit {
                    effect_id: shield.effect_id,
                    source_id: shield.source_id,
                    amount: shield.remaining,
                });
                shield.remaining = 0;
            }
        }
        &self.credits
    }

    pub(crate) fn active(&self, at: NaiveDateTime) -> impl Iterator<Item = AbsorbShield> {
        self.targets.iter().flat_map(move |(&target_id, shields)| {
            shields
                .iter()
                .filter(move |s| s.removed_at.is_none() && s.is_live(at))
                .map(move |s| AbsorbShield {
                    target_id,
                    source_id: s.source_id,
                    effect_id: s.effect_id,
                    applied_at: GameTime::from_log(s.applied_at),
                    remaining: Some(s.remaining).filter(|left| *left != i64::MAX),
                    charges: s.charges,
                })
        })
    }

    pub fn credits(&self) -> &[ShieldCredit] {
        &self.credits
    }

    pub(crate) fn clear_credits(&mut self) {
        self.credits.clear();
    }

    pub fn clear(&mut self) {
        self.targets.clear();
        self.credits.clear();
    }
}
