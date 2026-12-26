use std::ops::Deref;

use baras_types::{AlertMoment, EffectAlert, SPEAK_TEXT};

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
    /// Those of the game effects that start it. One that a cast or a hit can start too has none
    pub has_stacks: bool,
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
            has_stacks: def.trigger.branches().iter().all(|t| t.abilities().is_empty()),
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
    /// `def.alerts` with the audio switch worked in
    pub live_alerts: Vec<EffectAlert>,
}

fn live_alerts(def: &EffectDefinition) -> Vec<EffectAlert> {
    let mut alerts = def.alerts.clone();
    if !def.audio.enabled {
        alerts.retain(|alert| alert.text.is_some() || !alert.is_audible());
        for alert in &mut alerts {
            alert.sound = None;
            alert.countdown_voice = None;
        }
    } else if !alerts.iter().any(EffectAlert::is_audible) {
        let last = if def.is_alert {
            AlertMoment::Start
        } else {
            AlertMoment::End
        };
        let speaks = |alert: &&mut EffectAlert| {
            alert.on == last
                && alert.text.is_some()
                && alert.conditions.is_empty()
                && alert.retrigger_lockout_secs.is_none()
        };
        let sound = Some(SPEAK_TEXT.to_string());
        match alerts.iter_mut().find(speaks) {
            Some(alert) => alert.sound = sound,
            None => alerts.push(EffectAlert {
                sound,
                ..EffectAlert::new(last)
            }),
        }
    }
    alerts
}

impl LoadedEffect {
    pub fn new(def: EffectDefinition) -> Self {
        Self {
            tracking: Tracking::of(&def),
            live_alerts: live_alerts(&def),
            def,
        }
    }

    pub fn has_alert_on(&self, moment: AlertMoment) -> bool {
        self.live_alerts.iter().any(|alert| alert.on == moment)
    }
}

impl Deref for LoadedEffect {
    type Target = EffectDefinition;

    fn deref(&self) -> &EffectDefinition {
        &self.def
    }
}
