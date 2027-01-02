use crate::{AlertMoment, EffectAlert, SPEAK_TEXT};
use serde::{Deserialize, Serialize};

/// The switch for all sounds of an effect. On without a sound in its alerts, the effect speaks its text at the end
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectAudio {
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub enabled: bool,
}

impl EffectAudio {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// `alerts` as they are heard. `is_instant`: they all fire with the trigger
    pub fn live_alerts(&self, alerts: &[EffectAlert], is_instant: bool) -> Vec<EffectAlert> {
        let mut alerts = alerts.to_vec();
        if !self.enabled {
            alerts.retain(|alert| alert.text.is_some() || !alert.is_audible());
            for alert in &mut alerts {
                alert.sound = None;
                alert.countdown_voice = None;
            }
        } else if !alerts.iter().any(EffectAlert::is_audible) {
            let last = if is_instant {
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
}
