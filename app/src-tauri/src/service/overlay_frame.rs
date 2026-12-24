use super::boss_health::boss_health_data;
use super::effect_data::{cooldowns_data, dot_tracker_data, effects_data};
use super::live_session::{LiveView, Views};
use super::raid_frames::{provisional_raid_frame_data, raid_frame_data};
use super::timer_data::{LeadIns, TimerDataBundle, timer_data};
use crate::state::SharedState;
use baras_core::DisplayTarget;
use baras_overlay::icons::IconCache;
use baras_overlay::{BossHealthData, CooldownData, DotTrackerData, EffectsData, RaidFrameData};
use baras_types::OverlayType;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[derive(Clone, Copy)]
pub(super) struct Wanted {
    pub raid: bool,
    pub effects_a: bool,
    pub effects_b: bool,
    pub effects_c: bool,
    pub cooldowns: bool,
    pub cooldowns_b: bool,
    pub dot_tracker: bool,
    pub boss_health: bool,
    /// A and B are built together
    pub timers: bool,
    pub boss_priority: bool,
}

impl Wanted {
    pub fn open_overlays(shared: &SharedState) -> Self {
        let active = |kind| shared.is_overlay_active(kind);
        Self {
            raid: active(OverlayType::Raid),
            effects_a: active(OverlayType::EffectsA),
            effects_b: active(OverlayType::EffectsB),
            effects_c: active(OverlayType::EffectsC),
            cooldowns: active(OverlayType::Cooldowns),
            cooldowns_b: active(OverlayType::CooldownsB),
            dot_tracker: active(OverlayType::DotTracker),
            boss_health: active(OverlayType::BossHealth),
            timers: active(OverlayType::TimersA) || active(OverlayType::TimersB),
            boss_priority: active(OverlayType::BossPriority),
        }
    }

    pub fn any(self) -> bool {
        self.raid
            || self.effects_a
            || self.effects_b
            || self.effects_c
            || self.cooldowns
            || self.cooldowns_b
            || self.dot_tracker
            || self.boss_health
            || self.timers
            || self.boss_priority
    }
}

/// All overlays of one round, read under one lock. `None` = not wanted, or nothing to show
#[derive(Default)]
pub(super) struct OverlayFrame {
    pub raid: Option<RaidFrameData>,
    pub effects_a: Option<EffectsData>,
    pub effects_b: Option<EffectsData>,
    pub effects_c: Option<EffectsData>,
    pub cooldowns: Option<CooldownData>,
    pub cooldowns_b: Option<CooldownData>,
    pub dot_tracker: Option<DotTrackerData>,
    pub boss_health: Option<BossHealthData>,
    pub timers: Option<TimerDataBundle>,
}

impl OverlayFrame {
    pub async fn read(
        shared: &SharedState,
        wanted: Wanted,
        rearranging: bool,
        icon_cache: Option<&Arc<IconCache>>,
    ) -> Self {
        // Before the session lock
        let lead_ins = if wanted.timers {
            let config = shared.config.read().await;
            LeadIns {
                timers_a: config.overlay_settings.timers_a_overlay.lead_in,
                timers_b: config.overlay_settings.timers_b_overlay.lead_in,
            }
        } else {
            LeadIns::default()
        };
        shared
            .read_session(|session| {
                session.views(|views| Self::build(shared, views, wanted, rearranging, lead_ins, icon_cache))
            })
            .await
            .unwrap_or_else(|| Self {
                raid: wanted.raid.then(|| provisional_raid_frame_data(shared)).flatten(),
                ..Self::default()
            })
    }

    fn build(
        shared: &SharedState,
        views: &Views,
        wanted: Wanted,
        rearranging: bool,
        lead_ins: LeadIns,
        icon_cache: Option<&Arc<IconCache>>,
    ) -> Self {
        let now = views.effects_now();
        let effects = |wanted: bool, target| wanted.then(|| effects_data(views, now, icon_cache, target)).flatten();
        let cooldowns = |wanted: bool, target| wanted.then(|| cooldowns_data(views, now, icon_cache, target)).flatten();
        Self {
            raid: wanted
                .raid
                .then(|| raid_frame_data(shared, views, rearranging, icon_cache))
                .flatten(),
            effects_a: effects(wanted.effects_a, DisplayTarget::EffectsA),
            effects_b: effects(wanted.effects_b, DisplayTarget::EffectsB),
            effects_c: effects(wanted.effects_c, DisplayTarget::EffectsC),
            cooldowns: cooldowns(wanted.cooldowns, DisplayTarget::Cooldowns),
            cooldowns_b: cooldowns(wanted.cooldowns_b, DisplayTarget::CooldownsB),
            dot_tracker: wanted
                .dot_tracker
                .then(|| dot_tracker_data(views, now, icon_cache))
                .flatten(),
            boss_health: wanted.boss_health.then(|| {
                // Again: the fight may have ended since the round started
                let in_combat = shared.in_combat.load(Ordering::SeqCst);
                boss_health_data(views, now, icon_cache, in_combat)
            }),
            timers: (wanted.timers || wanted.boss_priority)
                .then(|| timer_data(views, views.timers_now(), icon_cache, lead_ins, wanted.boss_priority)),
        }
    }
}
