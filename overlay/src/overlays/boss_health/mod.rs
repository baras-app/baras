//! Boss Health Bar Overlay
//!
//! Displays real-time health bars for boss NPCs in the current encounter.
//! Supports HP threshold markers (vertical lines at key HP%) and shield bars.

mod data;
mod entry;
mod layout;
mod samples;

use baras_core::OverlayHealthEntry;
use baras_types::{BossHealthConfig, formatting};

pub use data::{BossEffectIcon, BossHealthData};
use entry::{BossEntry, EntryIcons, Shield};
use layout::{BASE_HEIGHT, BASE_WIDTH, EntryLayout, MAX_SUPPORTED_BOSSES};
use samples::sample_entries;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::widgets::stacked_height;

/// Boss health bar overlay
pub struct BossHealthOverlay {
    frame: OverlayFrame,
    config: BossHealthConfig,
    data: BossHealthData,
    european_number_format: bool,
    /// (current, max, shield_remaining_per_shield) per entry — used to skip re-renders
    /// when HP and shields are unchanged and no boss effects are ticking. Tracking
    /// per-shield `remaining` (not just count) lets the shield bar animate as it absorbs.
    last_hp_sig: Vec<(i32, i32, Vec<i64>)>,
    /// Total boss-effect icon count from the last frame. Forces one final re-render
    /// on the trailing edge when icons disappear, so a stale "0.0" countdown text
    /// doesn't remain on screen.
    last_icon_count: usize,
}

impl BossHealthOverlay {
    /// Create a new boss health overlay
    pub fn new(window_config: OverlayConfig, config: BossHealthConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Boss Health");

        Ok(Self {
            frame,
            config,
            data: BossHealthData::default(),
            european_number_format: false,
            last_hp_sig: Vec::new(),
            last_icon_count: 0,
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
        // Move mode always shows samples, as many as the window is sized for
        let entries = if self.frame.is_in_move_mode() {
            sample_entries((self.config.visible_bosses as usize).clamp(1, MAX_SUPPORTED_BOSSES))
        } else {
            live_entries(&self.data, self.european_number_format)
        };

        let window = (self.frame.width() as f32, self.frame.height() as f32);
        let layout = EntryLayout::new(&self.config, window, entries.len());
        let content_height = match stacked_height(entries.len(), layout.entry_height(), layout.spacing) {
            0.0 => 0.0,
            height => height + layout.padding * 2.0,
        };
        self.frame
            .begin_content(self.config.dynamic_background, 0.0, content_height);

        let mut y_cursor = layout.padding;
        for entry in &entries {
            entry.draw(&mut self.frame, &self.config, &layout, y_cursor);
            y_cursor += layout.entry_height() + layout.spacing;
        }
        self.frame.end_frame();
    }
}

/// Living bosses, without those pushed to their next phase
fn live_entries(data: &BossHealthData, european: bool) -> Vec<BossEntry<'_>> {
    data.entries
        .iter()
        .filter(|e| e.percent() > 0.0 && !e.is_pushed())
        .take(MAX_SUPPORTED_BOSSES)
        .map(|entry| BossEntry {
            name: &entry.name,
            progress: entry.percent() / 100.0,
            health: formatting::format_compact(entry.current as i64, european),
            percent: formatting::format_pct(entry.percent() as f64, european),
            marker: next_marker(entry),
            shield: entry.active_shields.first().map(|shield| Shield {
                progress: if shield.total > 0 {
                    (shield.remaining as f32 / shield.total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                },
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

            // Active effect icons tick every frame — render every frame while present.
            // Track total count so the trailing edge (last icon expires) forces one
            // final render to erase the stale "0.0" countdown text.
            let new_icon_count: usize = boss_data.boss_icons.values().map(|v| v.len()).sum();
            let icons_changed = new_icon_count != self.last_icon_count;
            let has_active_effects = new_icon_count > 0;
            self.last_icon_count = new_icon_count;

            // Re-render when HP or shield state changed. Per-shield `remaining` is
            // included so absorbing damage smoothly redraws the shield bar without
            // requiring a count change.
            let new_sig: Vec<(i32, i32, Vec<i64>)> = boss_data
                .entries
                .iter()
                .map(|e| (e.current, e.max, e.active_shields.iter().map(|s| s.remaining).collect()))
                .collect();
            let hp_changed = new_sig != self.last_hp_sig;
            self.last_hp_sig = new_sig;

            self.set_data(boss_data);
            has_active_effects || icons_changed || hp_changed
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
