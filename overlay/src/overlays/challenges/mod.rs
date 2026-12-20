//! Challenge tracking overlay
//!
//! Displays challenge metrics during boss encounters. Each challenge is rendered
//! as its own "card" showing the challenge title, duration, and per-player bars
//! with contribution percentages.

mod data;
mod samples;

use baras_core::context::{
    ChallengeColumns, ChallengeLayout, ChallengeOverlayConfig, OverlayAppearanceConfig, OverlaySettings,
};
use tiny_skia::Color;

pub use data::{ChallengeData, ChallengeEntry, PlayerContribution};
use samples::sample_challenges;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{Footer, Header, PlayerBar, PlayerBars, lighten_color, stacked_height};
use baras_types::{
    CARD_MAX_PLAYERS, CARD_SPACING, CHALLENGE_NATURAL_WIDTH, CardSizes, ClassColorConfig, MAX_BAR_GAP, MAX_BAR_RADIUS,
    MetricOptions, formatting,
};

/// Smallest squeeze, so cards stay readable when more are running than fit
const MIN_SHRINK: f32 = 0.5;

/// A card's height at these sizes
fn card_height(sizes: &CardSizes, challenge: &ChallengeEntry) -> f32 {
    sizes.card_height(challenge.by_player.len())
}

fn tallest_card(sizes: &CardSizes, challenges: &[&ChallengeEntry]) -> f32 {
    challenges.iter().map(|c| card_height(sizes, c)).fold(0.0, f32::max)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Challenge Overlay
// ═══════════════════════════════════════════════════════════════════════════════

/// Overlay displaying multiple challenge metrics as stacked cards
pub struct ChallengeOverlay {
    frame: OverlayFrame,
    data: ChallengeData,
    config: ChallengeOverlayConfig,
    /// Bar style shared with the metric overlays (spacing and radius resolved)
    appearance: OverlayAppearanceConfig,
    options: MetricOptions,
    class_colors: ClassColorConfig,
    european_number_format: bool,
}

impl ChallengeOverlay {
    pub fn new(overlay_config: OverlayConfig, config: ChallengeOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(overlay_config)?;
        frame.set_label("Challenges");

        Ok(Self {
            frame,
            data: ChallengeData::default(),
            config,
            appearance: OverlayAppearanceConfig::default(),
            options: OverlaySettings::default().metric_options_for(&Default::default()),
            class_colors: ClassColorConfig::default(),
            european_number_format: false,
        })
    }

    pub fn set_data(&mut self, data: ChallengeData) {
        self.data = data;
    }

    pub fn set_config(&mut self, config: ChallengeOverlayConfig) {
        self.config = config;
    }

    /// Sizes at the user's scale
    fn base_sizes(&self) -> CardSizes {
        CardSizes::new(
            self.frame.scale_factor(),
            self.frame.font_scale(),
            // Flat pixels, not scaled. 0 = connected
            self.appearance.bar_gap.unwrap_or(2.0).clamp(0.0, MAX_BAR_GAP),
            self.appearance.bar_radius.unwrap_or(2.0).clamp(0.0, MAX_BAR_RADIUS),
            self.appearance.show_footer,
        )
    }

    /// Width of every card: the whole window stacked; side by side the
    /// card's own width, narrowed only when they would overflow the window
    fn card_width(&self, count: usize) -> f32 {
        let area = self.frame.content_width();
        match self.config.layout {
            ChallengeLayout::Vertical => area,
            ChallengeLayout::Horizontal => {
                let count = count.max(1) as f32;
                let share = (area - CARD_SPACING * (count - 1.0)) / count;
                self.frame.scaled(CHALLENGE_NATURAL_WIDTH).min(share)
            }
        }
    }

    /// Sizes at the user's scale, shrunk when the cards overflow the window
    fn sizes(&self, challenges: &[&ChallengeEntry], card_width: f32) -> CardSizes {
        let sizes = self.base_sizes();
        if challenges.is_empty() {
            return sizes;
        }
        let padding = self.frame.edge_margin();
        let cards = match self.config.layout {
            ChallengeLayout::Vertical => {
                let heights: f32 = challenges.iter().map(|c| card_height(&sizes, c)).sum();
                heights + (challenges.len() - 1) as f32 * CARD_SPACING
            }
            ChallengeLayout::Horizontal => tallest_card(&sizes, challenges),
        };
        let shrink = ((self.frame.height() as f32 - padding * 2.0) / cards).clamp(MIN_SHRINK, 1.0);

        // Narrow side-by-side cards make the bar text (name / value / percent)
        // collide and truncate. The 1.5 slack keeps full-width cards at their sizing.
        let natural_width = (self.frame.scaled(CHALLENGE_NATURAL_WIDTH) - padding * 2.0).max(1.0);
        let font_shrink = shrink.min((card_width / natural_width * 1.5).max(0.5));
        sizes.shrunk(shrink, font_shrink)
    }

    pub fn render_overlay(&mut self) {
        // Move mode shows the full cards the window is meant to hold
        let samples = self
            .frame
            .is_in_move_mode()
            .then(|| sample_challenges(self.config.cards.clamp(1, 8) as usize));
        let live = std::mem::take(&mut self.data.entries);
        let challenges: Vec<&ChallengeEntry> = match &samples {
            Some(samples) => samples.iter().collect(),
            None => live.iter().filter(|c| c.enabled).collect(),
        };
        self.render_cards(&challenges);
        self.data.entries = live;
    }

    fn render_cards(&mut self, challenges: &[&ChallengeEntry]) {
        let count = challenges.len();
        let card_width = self.card_width(count);
        let sizes = self.sizes(challenges, card_width);

        let padding = self.frame.edge_margin();
        let cards_height = match self.config.layout {
            ChallengeLayout::Vertical => {
                let cards: f32 = challenges.iter().map(|c| card_height(&sizes, c)).sum();
                cards + count.saturating_sub(1) as f32 * CARD_SPACING
            }
            ChallengeLayout::Horizontal => tallest_card(&sizes, challenges),
        };
        let content_height = match cards_height {
            0.0 => 0.0,
            height => height + padding * 2.0,
        };

        // Stacking from the end: the bottom, or the right side by side.
        // Content that overflows the window starts at the top
        let (mut x_cursor, mut content_y) = (padding, 0.0);
        if self.config.stack_from_end && count > 0 {
            match self.config.layout {
                ChallengeLayout::Vertical => {
                    content_y = (self.frame.height() as f32 - content_height).max(0.0);
                }
                ChallengeLayout::Horizontal => {
                    let cards_width = stacked_height(count, card_width, CARD_SPACING);
                    x_cursor = self.frame.width() as f32 - padding - cards_width;
                }
            }
        }

        self.frame
            .begin_content(self.options.dynamic_background, content_y, content_height);
        let mut y_cursor = content_y + padding;
        for challenge in challenges {
            self.draw_card(challenge, x_cursor, y_cursor, card_width, &sizes);
            match self.config.layout {
                ChallengeLayout::Vertical => y_cursor += card_height(&sizes, challenge) + CARD_SPACING,
                ChallengeLayout::Horizontal => x_cursor += card_width + CARD_SPACING,
            }
        }
        self.frame.end_frame();
    }

    /// Title, a bar per player and the group's total
    fn draw_card(&mut self, challenge: &ChallengeEntry, x: f32, y: f32, width: f32, sizes: &CardSizes) {
        let eu = self.european_number_format;
        self.draw_title(challenge, x, y, width, sizes);

        let players = shown_players(&challenge.by_player);
        let max_value = players.iter().map(|(_, p)| p.value).fold(1, i64::max);
        let default_color = challenge_color(challenge, color_from_rgba(self.appearance.bar_color));
        let mut bars = PlayerBars {
            x,
            width,
            height: sizes.bar_height,
            radius: sizes.radius,
            font_size: sizes.bar_font_size(),
            icon_mode: self.options.class_icon_mode,
            role_counts: [0; 4],
        };
        let mut y_cursor = y + sizes.title_height();
        for (rank, player) in players {
            let per_second = player.per_second.unwrap_or(0.0);
            let percent = formatting::format_pct(player.percent as f64, eu);
            let (center_text, right_text) = column_texts(challenge.columns, player.value, per_second, percent, eu);
            let class_color = player
                .class_name
                .as_deref()
                .filter(|_| self.appearance.use_class_color)
                .and_then(|name| self.class_colors.for_class_name(name));
            let bar = PlayerBar {
                name: &player.name,
                rank: Some(rank),
                role: player.role,
                class_icon: player.class_icon.as_deref(),
                discipline_icon: player.discipline_icon.as_deref(),
                is_local: player.is_local,
                progress: player.value as f32 / max_value as f32,
                color: class_color.map_or(default_color, color_from_rgba),
                split: None,
                center_text,
                right_text: Some(right_text),
            };
            bars.draw(&mut self.frame, y_cursor, &bar);
            y_cursor += sizes.bar_height + sizes.spacing;
        }

        if sizes.show_footer {
            let total: i64 = challenge.by_player.iter().map(|p| p.value).sum();
            let per_second: f32 = challenge.by_player.iter().filter_map(|p| p.per_second).sum();
            let percent = "100%".to_string();
            let (center_text, right_text) = column_texts(challenge.columns, total, per_second, percent, eu);
            let mut footer = Footer::new(right_text).with_color(self.frame.text_color());
            footer.secondary_value = center_text;
            footer.render(&mut self.frame, x, y_cursor, width, sizes.bar_font_size());
        }
    }

    /// Challenge name with the duration on its right
    fn draw_title(&mut self, challenge: &ChallengeEntry, x: f32, y: f32, width: f32, sizes: &CardSizes) {
        let mut header = Header::new(&challenge.name).with_color(self.frame.text_color());
        if self.appearance.show_duration {
            let duration = format!("({})", formatting::format_duration_f32(challenge.duration_secs));
            header = header.with_right_text(duration, sizes.duration_font_size);
        }
        header.render(&mut self.frame, x, y, width, sizes.title_font_size, sizes.spacing);
    }
}

/// The best players with their rank. The local player always shows: pinned in
/// the last row with their real rank when outside
fn shown_players(by_player: &[PlayerContribution]) -> Vec<(usize, &PlayerContribution)> {
    // Sorted by value, so position is rank
    let mut ranked = (1..).zip(by_player);
    let mut players: Vec<_> = ranked.by_ref().take(CARD_MAX_PLAYERS).collect();
    if let Some(own) = ranked.find(|(_, p)| p.is_local)
        && let Some(last) = players.last_mut()
    {
        *last = own;
    }
    players
}

/// Center and right column of a player's bar or the footer
fn column_texts(
    columns: ChallengeColumns,
    total: i64,
    per_second: f32,
    percent: String,
    eu: bool,
) -> (Option<String>, String) {
    let total = || formatting::format_compact(total, eu);
    let per_second = || formatting::format_compact(per_second as i64, eu);
    match columns {
        ChallengeColumns::TotalPercent => (Some(total()), percent),
        ChallengeColumns::TotalPerSecond => (Some(total()), per_second()),
        ChallengeColumns::PerSecondPercent => (Some(per_second()), percent),
        ChallengeColumns::TotalOnly => (None, total()),
        ChallengeColumns::PerSecondOnly => (None, per_second()),
        ChallengeColumns::PercentOnly => (None, percent),
    }
}

/// The challenge's bar color; a window's card is lighter so it reads apart
/// from its total at a glance
fn challenge_color(challenge: &ChallengeEntry, default: Color) -> Color {
    let c = challenge.color.unwrap_or(default);
    if !challenge.is_occurrence {
        return c;
    }
    lighten_color(c, 0.45)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Overlay Trait Implementation
// ═══════════════════════════════════════════════════════════════════════════════

impl Overlay for ChallengeOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Challenges(challenge_data) = data {
            // Skip render if both old and new have no challenges
            let old_empty = self.data.entries.is_empty();
            let new_empty = challenge_data.entries.is_empty();
            self.set_data(challenge_data);
            !(old_empty && new_empty)
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Challenge(challenge_config, appearance, options, class_colors, european) = config {
            self.set_config(challenge_config);
            self.appearance = appearance;
            self.options = options;
            self.class_colors = class_colors;
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        self.render_overlay();
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
