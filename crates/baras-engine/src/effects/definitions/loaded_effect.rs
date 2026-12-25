use std::ops::Deref;

use super::{DisplayTarget, EffectDefinition};

/// Who has an effect that an ability cast starts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastHolder {
    /// Procs and cooldowns
    Caster,
    Target,
    /// A friendly cast with a non-player targeted lands on the caster
    PlayerElseCaster,
}

/// How an effect is tracked, which follows from the overlays it is shown on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tracking {
    /// Whoever gets it needs a raid frame, and a refresh makes up for an application the log missed
    pub on_raid_frames: bool,
    /// Applied again, it runs on until a hit confirms the new one
    pub refreshes_on_hit: bool,
    /// The game removing it does not end it
    pub outlives_removal: bool,
    pub cast_holder: CastHolder,
}

impl Tracking {
    fn of(def: &EffectDefinition) -> Self {
        let on_raid_frames = def.displays_on(DisplayTarget::RaidFrames);
        let on_dot_tracker = def.displays_on(DisplayTarget::DotTracker);
        Self {
            on_raid_frames,
            refreshes_on_hit: on_dot_tracker,
            outlives_removal: def.ignore_effect_removed
                || def.displays_on(DisplayTarget::Cooldowns)
                || def.displays_on(DisplayTarget::CooldownsB),
            cast_holder: if on_raid_frames {
                CastHolder::PlayerElseCaster
            } else if on_dot_tracker || def.displays_on(DisplayTarget::BossHealth) {
                CastHolder::Target
            } else {
                CastHolder::Caster
            },
        }
    }
}

/// An effect as its file has it, ready to track
#[derive(Debug, Clone)]
pub(crate) struct LoadedEffect {
    pub def: EffectDefinition,
    pub tracking: Tracking,
}

impl LoadedEffect {
    pub fn new(def: EffectDefinition) -> Self {
        let tracking = Tracking::of(&def);
        Self { def, tracking }
    }
}

impl Deref for LoadedEffect {
    type Target = EffectDefinition;

    fn deref(&self) -> &EffectDefinition {
        &self.def
    }
}
