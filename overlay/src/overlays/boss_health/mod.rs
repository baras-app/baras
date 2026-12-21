//! Boss Health Bar Overlay
//!
//! Displays real-time health bars for boss NPCs in the current encounter.
//! Supports HP threshold markers (vertical lines at key HP%) and shield bars.

mod data;
mod entry;
mod layout;
mod samples;

use std::hash::{DefaultHasher, Hash, Hasher};

use baras_core::OverlayHealthEntry;
use baras_types::{BossHealthConfig, bosses_that_fit, formatting};

pub use data::{BossEffectIcon, BossHealthData};
use entry::{BossEntry, EntryIcons, Shield};
use layout::EntryLayout;
use samples::sample_entries;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{share_of, visible_time};

/// Boss health bar overlay
pub struct BossHealthOverlay {
    frame: OverlayFrame,
    config: BossHealthConfig,
    data: BossHealthData,
    european_number_format: bool,
    /// `visible_state()` of the last data
    last_state: u64,
}

impl BossHealthOverlay {
    /// Create a new boss health overlay
    pub fn new(window_config: OverlayConfig, config: BossHealthConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Boss Health");

        Ok(Self {
            frame,
            config,
            data: BossHealthData::default(),
            european_number_format: false,
            last_state: 0,
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: BossHealthConfig) {
        self.config = config;
    }

    /// Update the data
    pub fn set_data(&mut self, data: BossHealthData) {
        self.data = data;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        let scale = self.frame.scale_factor();
        let window = (self.frame.width() as f32, self.frame.height() as f32);
        // Move mode always shows samples, as many as fit at full size
        let mut entries = if self.frame.is_in_move_mode() {
            sample_entries(bosses_that_fit(&self.config, scale, window.1))
        } else {
            live_entries(&self.data, self.european_number_format)
        };

        // Past the smallest squeeze, the last bosses are left out rather than cut off
        let layout = loop {
            let layout = EntryLayout::new(&self.config, scale, self.frame.font_scale(), window, entries.len());
            if entries.len() <= 1 || layout.content_height(entries.len()) <= window.1 + 0.5 {
                break layout;
            }
            entries.pop();
        };
        let content_height = layout.content_height(entries.len());
        self.frame
            .begin_content(self.config.dynamic_background, 0.0, content_height);

        let mut y_cursor = layout.padding;
        for entry in &entries {
            entry.draw(&mut self.frame, &self.config, &layout, y_cursor);
            y_cursor += layout.entry_height() + layout.spacing;
        }
        self.frame.end_frame();
    }

    /// Changes when the bars would look different
    fn visible_state(&self) -> u64 {
        /// About the size icons are drawn at: decides how often their wipe redraws
        const ICON_PIXELS: f32 = 32.0;
        let mut state = DefaultHasher::new();
        for entry in &self.data.entries {
            (entry.entity_id, entry.current, entry.max, &entry.target_name).hash(&mut state);
            for shield in &entry.active_shields {
                shield.remaining.hash(&mut state);
            }
            for icon in self.data.boss_icons.get(&entry.entity_id).into_iter().flatten() {
                let time = visible_time(icon.remaining_secs, icon.total_secs, ICON_PIXELS);
                (icon.effect_id, time).hash(&mut state);
            }
        }
        state.finish()
    }
}

/// Living bosses, without those pushed to their next phase
fn live_entries(data: &BossHealthData, european: bool) -> Vec<BossEntry<'_>> {
    data.entries
        .iter()
        .filter(|e| e.percent() > 0.0 && !e.is_pushed())
        .map(|entry| BossEntry {
            name: &entry.name,
            progress: entry.percent() / 100.0,
            health: formatting::format_compact(entry.current as i64, european),
            percent: formatting::format_pct(entry.percent() as f64, european),
            marker: next_marker(entry),
            shield: entry.active_shields.first().map(|shield| Shield {
                progress: share_of(shield.remaining as f32, shield.total as f32).unwrap_or(0.0),
                amount: formatting::format_compact(shield.remaining, european),
                icon: shield
                    .icon_ability_id
                    .and_then(|id| Some((id, data.shield_icons.get(&id)?))),
            }),
            target: entry.target_name.as_deref().map(|name| (name, entry.target_role)),
            icons: EntryIcons::Effects(
                data.boss_icons
                    .get(&entry.entity_id)
                    .into_iter()
                    .flatten()
                    .map(|icon| (icon, icon.format_time(european)))
                    .collect(),
            ),
        })
        .collect()
}

/// The next HP marker the boss will cross: the highest one at or below its current HP
fn next_marker(entry: &OverlayHealthEntry) -> Option<(f32, &str)> {
    let current = entry.percent();
    entry
        .hp_markers
        .iter()
        .filter(|m| m.hp_percent <= current)
        .max_by(|a, b| a.hp_percent.total_cmp(&b.hp_percent))
        .map(|m| (m.hp_percent, m.label.as_str()))
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for BossHealthOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::BossHealth(boss_data) = data {
            // When clear_after_combat is disabled, ignore empty clears so the last
            // boss health remains visible — unless force_clear is set, which marks
            // the start of a new encounter and must always wipe the stale bar.
            if boss_data.entries.is_empty() && !self.config.clear_after_combat && !boss_data.force_clear {
                return false;
            }

            self.set_data(boss_data);
            let state = self.visible_state();
            std::mem::replace(&mut self.last_state, state) != state
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::BossHealth(boss_config, european) = config {
            self.set_config(boss_config);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        BossHealthOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
