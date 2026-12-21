//! What the service sends to the alerts overlay

use std::time::Instant;

use crate::icons::IconData;

/// A single alert entry for display
#[derive(Debug, Clone)]
pub struct AlertEntry {
    /// Stable identifier for dedup. When two alerts share the same
    /// `Some(id)`, the newer one replaces the older one in-place instead of
    /// stacking. Used for live-updating countdown alerts.
    pub id: Option<String>,
    /// Alert display text
    pub text: String,
    /// Text color (RGBA)
    pub color: [u8; 4],
    /// When this alert was created
    pub created_at: Instant,
    /// Duration to show at full opacity (seconds)
    pub duration_secs: f32,
    /// When `Some`, this entry represents a live-updating countdown whose
    /// natural lifetime is the carried value (in seconds from `created_at`).
    /// Once `created_at.elapsed()` exceeds this, the entry is suppressed
    /// instantly — no fade. None means use the normal duration+fade flow.
    pub remaining_secs: Option<f32>,
    /// Optional ability ID for icon lookup
    pub icon_ability_id: Option<u64>,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes)
    pub icon: Option<IconData>,
}

impl AlertEntry {
    /// Create a new alert entry with current timestamp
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

    /// Calculate opacity based on elapsed time and fade duration
    /// Returns 1.0 during duration, then fades to 0.0 over fade_duration.
    /// Countdown-bound entries (`remaining_secs.is_some()`) skip the fade —
    /// they're either fully visible or suppressed.
    pub(crate) fn opacity(&self, fade_duration: f32) -> f32 {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return if elapsed >= remaining { 0.0 } else { 1.0 };
        }
        if elapsed < self.duration_secs {
            1.0 // Full opacity during main duration
        } else {
            let fade_elapsed = elapsed - self.duration_secs;
            (1.0 - fade_elapsed / fade_duration).max(0.0)
        }
    }

    /// Check if this alert has fully expired (past duration + fade).
    /// For countdown-bound entries, expired the moment `remaining_secs`
    /// elapses since `created_at`.
    pub(crate) fn is_expired(&self, fade_duration: f32) -> bool {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return elapsed >= remaining;
        }
        elapsed > self.duration_secs + fade_duration
    }
}

/// Data sent from service to alerts overlay
/// Contains new alerts to append (not replace)
#[derive(Debug, Clone, Default)]
pub struct AlertsData {
    /// New alerts to display
    pub entries: Vec<AlertEntry>,
}
