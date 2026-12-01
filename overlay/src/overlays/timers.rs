//! Timer Bar Overlay
//!
//! Displays countdown timers for boss mechanics, ability cooldowns, etc.

use std::sync::Arc;

use baras_core::context::TimerOverlayConfig;

use super::samples::{SAMPLE_ICON_ID, rows_that_fit, sample_icon};
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, shared_scaled_icons};
use crate::widgets::{IconBarRow, ProgressBar, RowIcon, colors, lighten_color};

/// A single timer entry for display
#[derive(Debug, Clone)]
pub struct TimerEntry {
    /// Timer display name
    pub name: String,
    /// Remaining time in seconds
    pub remaining_secs: f32,
    /// Total duration in seconds (for progress calculation)
    pub total_secs: f32,
    /// Bar color (RGBA)
    pub color: [u8; 4],
    /// Optional ability ID for icon display
    pub icon_ability_id: Option<u64>,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

impl TimerEntry {
    /// Progress as 0.0 (expired) to 1.0 (full)
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 0.0;
        }
        (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// Format remaining time as MM:SS or S.s
    pub fn format_time(&self, european: bool) -> String {
        baras_types::formatting::format_countdown(self.remaining_secs, "", "0:00", european)
    }
}

/// Data sent from service to timer overlay
#[derive(Debug, Clone, Default)]
pub struct TimerData {
    /// Current active timers
    pub entries: Vec<TimerEntry>,
}

/// A single entry in the ability queue overlay.
///
/// - GCD entries: `is_pinned = true` → tier-1 accent bar (pinned top)
/// - Queued/ready entries: `is_queued = true` → tier-2 "READY" label
/// - Active countdown entries: both flags false → tier-3 progress bar
#[derive(Debug, Clone)]
pub struct AbilityQueueEntry {
    /// Stable identifier from the source `TimerDefinition`. Use this for any
    /// downstream lookups — names are display strings and not guaranteed unique.
    pub definition_id: String,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub color: [u8; 4],
    /// Sort priority for tier-2 queued entries (higher = higher on screen).
    pub queue_priority: u8,
    /// True for the synthetic GCD entry — pinned at tier 1.
    pub is_pinned: bool,
    /// True when the timer has expired and is held in ready/queued state.
    pub is_queued: bool,
    /// True when one or more of this entry's configured blocking timers is
    /// currently active. Blocked entries are dimmed in the overlay and
    /// excluded from the "next cast" highlight set.
    pub is_blocked: bool,
    /// When true, this row's bar renders as a trickling-down bar (full → empty
    /// as the cooldown elapses) instead of the default filling-up progress bar.
    pub countdown_bar: bool,
    /// When true, this row is excluded from the "next cast" highlight set —
    /// used for display-only rows that aren't castable abilities.
    pub hide_from_next: bool,
    pub icon_ability_id: Option<u64>,
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

impl AbilityQueueEntry {
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 1.0;
        }
        let elapsed = self.total_secs - self.remaining_secs;
        (elapsed / self.total_secs).clamp(0.0, 1.0)
    }
}

/// Snapshot delivered to the Ability Queue overlay on every timer tick.
#[derive(Debug, Clone, Default)]
pub struct AbilityQueueData {
    pub entries: Vec<AbilityQueueEntry>,
}

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 220.0;
const BASE_HEIGHT: f32 = 150.0;

/// Base layout values (at BASE_WIDTH x BASE_HEIGHT)
const BASE_BAR_HEIGHT: f32 = 18.0;
const BASE_ENTRY_SPACING: f32 = 2.0;
const BASE_FONT_SIZE: f32 = 11.0;
/// How much an emphasized timer's bar is lightened (0-1)
const EMPHASIS_LIGHTEN: f32 = 0.35;
/// The flash on entering the emphasis window: peak lightening, and how long
/// it takes to settle to `EMPHASIS_LIGHTEN`
const EMPHASIS_FLASH_LIGHTEN: f32 = 0.85;
const EMPHASIS_FLASH_SECS: f32 = 0.4;

fn sample_timers(n: usize) -> Vec<TimerEntry> {
    const REMAINING: [f32; 3] = [45.0, 24.0, 6.0];
    (0..n)
        .map(|i| TimerEntry {
            name: format!("Timer {}", i + 1),
            remaining_secs: REMAINING[i % REMAINING.len()],
            total_secs: 60.0,
            color: [90, 140, 200, 255],
            icon_ability_id: Some(SAMPLE_ICON_ID),
            icon: Some(sample_icon()),
        })
        .collect()
}

/// Timer bar overlay
pub struct TimerOverlay {
    frame: OverlayFrame,
    config: TimerOverlayConfig,
    data: TimerData,
    european_number_format: bool,
}

impl TimerOverlay {
    /// Create a new timer overlay
    pub fn new(window_config: OverlayConfig, config: TimerOverlayConfig, label: &str) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label(label);

        Ok(Self {
            frame,
            config,
            data: TimerData::default(),
            european_number_format: false,
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: TimerOverlayConfig) {
        self.config = config;
    }

    /// Update the data and pre-cache icons at current display size
    pub fn set_data(&mut self, data: TimerData) {
        let bar_height = self.frame.scaled(BASE_BAR_HEIGHT);
        let icon_size = bar_height.round() as u32;

        let cache = shared_scaled_icons();
        for entry in &data.entries {
            if let (Some(ability_id), Some(icon_arc)) = (entry.icon_ability_id, &entry.icon) {
                let (src_w, src_h, ref src_data) = **icon_arc;
                let _ = cache.get_or_scale(ability_id, icon_size, src_data, src_w, src_h);
            }
        }

        self.data = data;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        let width = self.frame.width() as f32;

        let padding = self.frame.edge_margin();
        let bar_height = self.frame.scaled(BASE_BAR_HEIGHT);
        let entry_spacing = BASE_ENTRY_SPACING;
        let font_scale = self.config.font_scale.clamp(0.3, 3.0);
        let font_size = self.frame.scaled(BASE_FONT_SIZE * font_scale);

        let font_color = color_from_rgba(self.config.font_color);

        // Sort entries soonest-first so max_display retains the most urgent
        // timers; rendering order is reversed below when stacking from bottom.
        if self.config.sort_by_remaining {
            self.data
                .entries
                .sort_by(|a, b| a.remaining_secs.partial_cmp(&b.remaining_secs).unwrap());
        }

        // Compute content height for dynamic background
        let max_display = self.config.max_display as usize;
        let samples;
        let entries: &[TimerEntry] = if self.frame.is_in_move_mode() && self.data.entries.is_empty() {
            let available = self.frame.height() as f32 - padding * 2.0;
            samples = sample_timers(rows_that_fit(available, bar_height, entry_spacing, max_display));
            &samples
        } else {
            &self.data.entries
        };
        let num_entries = entries.len().min(max_display);
        let total_bars_height = if num_entries > 0 {
            num_entries as f32 * bar_height + (num_entries - 1) as f32 * entry_spacing
        } else {
            0.0
        };
        let content_height = if num_entries > 0 {
            padding * 2.0 + total_bars_height
        } else {
            0.0
        };

        // Compute starting y based on stack direction (before begin_frame so we
        // can position the dynamic background)
        let window_height = self.frame.height() as f32;
        let bars_start_y = if self.config.stack_from_bottom {
            (window_height - padding - total_bars_height).max(padding)
        } else {
            padding
        };

        // Begin frame (clear, background, border)
        if self.config.dynamic_background {
            if self.config.stack_from_bottom {
                let content_y = (bars_start_y - padding).max(0.0);
                self.frame.begin_frame_with_content_rect(content_y, content_height);
            } else {
                self.frame.begin_frame_with_content_height(content_height);
            }
        } else {
            self.frame.begin_frame();
        }

        // Nothing to render if no timers
        if entries.is_empty() {
            self.frame.end_frame();
            return;
        }

        let scale = self.frame.scale_factor();
        let radius = self.frame.element_radius() * scale;
        let row = IconBarRow::new(padding, width - padding * 2.0, bar_height, radius, scale);
        let border = self
            .config
            .show_border
            .then(|| color_from_rgba(self.config.border_color));

        let mut y = bars_start_y;

        // When stacking from bottom, render the visible window in reverse so
        // the soonest-to-expire entry sits at the bottom (closest to the eye).
        let visible: Vec<&TimerEntry> = if self.config.stack_from_bottom {
            entries.iter().take(max_display).rev().collect()
        } else {
            entries.iter().take(max_display).collect()
        };

        let emphasis_secs = self.config.emphasize_under_secs;
        for entry in visible {
            // Last seconds: the bar flashes bright on entering the window, then
            // stays lightened, and the time turns yellow, then red
            let emphasized = entry.remaining_secs > 0.0 && entry.remaining_secs <= emphasis_secs;
            let bar_color = color_from_rgba(entry.color);
            let (bar_color, time_color) = if emphasized {
                // 1 on entering the window, 0 once the flash is over (or animations are off)
                let flash = if crate::animation::is_enabled() {
                    1.0 - ((emphasis_secs - entry.remaining_secs) / EMPHASIS_FLASH_SECS).min(1.0)
                } else {
                    0.0
                };
                let lighten = EMPHASIS_LIGHTEN + (EMPHASIS_FLASH_LIGHTEN - EMPHASIS_LIGHTEN) * flash;
                let time_color = if entry.remaining_secs <= colors::COUNTDOWN_URGENT_SECS {
                    colors::countdown_urgent()
                } else {
                    colors::icon_countdown()
                };
                (lighten_color(bar_color, lighten), time_color)
            } else {
                (bar_color, font_color)
            };
            let time_text = entry.format_time(self.european_number_format);

            let icon = match entry.icon_ability_id {
                Some(id) => RowIcon::lookup(id, row.icon_px(), entry.icon.as_deref()),
                None => RowIcon::None,
            };
            let bar = ProgressBar::new(&entry.name, entry.progress())
                .with_fill_color(bar_color)
                .with_bg_color(colors::dps_bar_bg())
                .with_text_color(font_color)
                .with_right_text(time_text)
                .with_right_text_color(time_color)
                .with_bold_text()
                .with_gradient(self.config.bar_gradient)
                .with_text_glow();
            row.render(&mut self.frame, y, icon, bar_color, &bar, font_size);
            if let Some(c) = border {
                row.outline(&mut self.frame, y, 0.8 * scale, c);
            }

            y += bar_height + entry_spacing;
        }

        // End frame (resize indicator, commit)
        self.frame.end_frame();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for TimerOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        // Handle both TimersA and TimersB data (same data structure)
        let timer_data = match data {
            OverlayData::TimersA(d) | OverlayData::TimersB(d) => d,
            _ => return false,
        };
        // Skip render only when transitioning empty → empty
        // Active timers need every frame for smooth bar animation
        let was_empty = self.data.entries.is_empty();
        let is_empty = timer_data.entries.is_empty();
        self.set_data(timer_data);
        !(was_empty && is_empty)
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        // Handle both TimersA and TimersB config (same config structure)
        let (OverlayConfigUpdate::TimersA(timer_config, european)
        | OverlayConfigUpdate::TimersB(timer_config, european)) = config
        else {
            return;
        };
        self.set_config(timer_config);
        self.european_number_format = european;
    }

    fn render(&mut self) {
        TimerOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
