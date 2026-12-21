use std::time::Instant;

use crate::icons::IconData;

#[derive(Debug, Clone)]
pub struct AlertEntry {
    /// A newer alert with the same `Some(id)` replaces the older one in place (live countdowns)
    pub id: Option<String>,
    pub text: String,
    pub color: [u8; 4],
    pub created_at: Instant,
    /// Seconds at full opacity
    pub duration_secs: f32,
    /// Live countdown lasting this many seconds from `created_at`, then gone without fading.
    /// None = normal duration + fade.
    pub remaining_secs: Option<f32>,
    pub icon_ability_id: Option<u64>,
    pub icon: Option<IconData>,
}

impl AlertEntry {
    pub fn new(text: String, color: [u8; 4], duration_secs: f32) -> Self {
        Self {
            id: None,
            text,
            color,
            created_at: Instant::now(),
            duration_secs,
            remaining_secs: None,
            icon_ability_id: None,
            icon: None,
        }
    }

    /// 1.0 during the duration, then fades over `fade_duration`; countdowns skip the fade
    pub(crate) fn opacity(&self, fade_duration: f32) -> f32 {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return if elapsed >= remaining { 0.0 } else { 1.0 };
        }
        if elapsed < self.duration_secs {
            1.0
        } else {
            let fade_elapsed = elapsed - self.duration_secs;
            (1.0 - fade_elapsed / fade_duration).max(0.0)
        }
    }

    /// Countdowns expire the moment `remaining_secs` elapses
    pub(crate) fn is_expired(&self, fade_duration: f32) -> bool {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return elapsed >= remaining;
        }
        elapsed > self.duration_secs + fade_duration
    }
}

#[derive(Debug, Clone, Default)]
pub struct AlertsData {
    pub entries: Vec<AlertEntry>,
}
