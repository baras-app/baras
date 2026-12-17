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
use crate::widgets::{Footer, Header, PlayerBar, PlayerBars, draw_separator, stacked_height};
use baras_types::{ClassColorConfig, MAX_BAR_GAP, MAX_BAR_RADIUS, MetricOptions, formatting};

// ═══════════════════════════════════════════════════════════════════════════════
// Layout Constants
// ═══════════════════════════════════════════════════════════════════════════════

/// Card area width at 100% scale that fonts are sized for; narrower cards shrink them
const NATURAL_WIDTH: f32 = 320.0;
const CARD_SPACING: f32 = 8.0;
const BASE_BAR_HEIGHT: f32 = 18.0;
const BASE_FONT_SIZE: f32 = 13.0;
const BASE_HEADER_FONT_SIZE: f32 = 12.0;
const BASE_DURATION_FONT_SIZE: f32 = 10.0; // Smaller than header

const MAX_PLAYERS: usize = 8;
/// Most cards the window can be divided for
const MAX_SLOTS: usize = 8;

/// Sizes inside a card
#[derive(Debug, Clone, Copy)]
struct CardSizes {
    scale: f32,
    title_font_size: f32,
    duration_font_size: f32,
    font_size: f32,
    bar_height: f32,
    /// Gap after every bar, also used around the title's line and the footer
    spacing: f32,
    radius: f32,
    show_footer: bool,
}

impl CardSizes {
    /// Bars and footer are slightly smaller than the configured font
    fn bar_font_size(&self) -> f32 {
        self.font_size - 2.0
    }

    fn title_height(&self) -> f32 {
        Header::height(self.title_font_size, self.spacing, self.scale)
    }

    fn card_height(&self, challenge: &ChallengeEntry) -> f32 {
        let players = challenge.by_player.len().min(MAX_PLAYERS);
        let footer = if self.show_footer {
            self.bar_font_size() + self.spacing
        } else {
            0.0
        };
        self.title_height() + players as f32 * (self.bar_height + self.spacing) + footer
    }

    fn tallest_card(&self, challenges: &[&ChallengeEntry]) -> f32 {
        challenges.iter().map(|c| self.card_height(c)).fold(0.0, f32::max)
    }

    /// Bars grow with the window height; fonts are also limited by the card width
    fn grown(self, bars: f32, fonts: f32) -> Self {
        Self {
            title_font_size: self.title_font_size * fonts,
            duration_font_size: self.duration_font_size * fonts,
            font_size: self.font_size * fonts,
            bar_height: self.bar_height * bars,
            spacing: self.spacing * bars,
            radius: self.radius * bars,
            ..self
        }
    }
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

    /// Card slots reserved by the config, 0 = auto
    fn reserved_slots(&self) -> usize {
        (self.config.visible_challenges as usize).min(MAX_SLOTS)
    }

    /// Number of card slots the window is divided into: the reserved count
    /// when configured, growing only when more challenges than that are
    /// visible (which compresses cards, like the boss HP overlay).
    fn slot_count(&self, num_visible: usize) -> usize {
        self.reserved_slots().max(num_visible).max(1)
    }

    /// Sizes at the user's scale, before they follow the window
    fn base_sizes(&self) -> CardSizes {
        let scale = self.frame.scale_factor();
        let font_scale = self.options.font_scale.clamp(0.3, 3.0) * scale;
        CardSizes {
            scale,
            title_font_size: BASE_HEADER_FONT_SIZE * font_scale,
            duration_font_size: BASE_DURATION_FONT_SIZE * font_scale,
            font_size: BASE_FONT_SIZE * font_scale,
            bar_height: BASE_BAR_HEIGHT * self.options.scaling_factor.clamp(0.3, 2.0) * scale,
            // Flat pixels, not scaled. 0 = connected
            spacing: self.appearance.bar_gap.unwrap_or(2.0).clamp(0.0, MAX_BAR_GAP),
            radius: self.appearance.bar_radius.unwrap_or(2.0).clamp(0.0, MAX_BAR_RADIUS) * scale,
            show_footer: self.appearance.show_footer,
        }
    }

    /// Width of every card: the whole window, or one slot of it side by side,
    /// so a lone card keeps its share instead of stretching
    fn card_width(&self, slots: usize) -> f32 {
        let area = self.frame.width() as f32 - self.frame.edge_margin() * 2.0;
        match self.config.layout {
            ChallengeLayout::Vertical => area,
            ChallengeLayout::Horizontal => (area - CARD_SPACING * (slots - 1) as f32) / slots as f32,
        }
    }

    /// Sizes that make the tallest card fill its slot of the window
    fn sizes(&self, challenges: &[&ChallengeEntry], slots: usize, card_width: f32) -> CardSizes {
        let sizes = self.base_sizes();
        if challenges.is_empty() {
            return sizes;
        }
        let padding = self.frame.edge_margin();
        let rows = match self.config.layout {
            ChallengeLayout::Vertical => slots,
            ChallengeLayout::Horizontal => 1,
        };
        let natural_height = stacked_height(rows, sizes.tallest_card(challenges), CARD_SPACING) + padding * 2.0;

        // With reserved slots, allow more up-scaling than auto mode so a
        // card genuinely fills its 1/N share of the window instead of
        // stopping short and leaving whitespace.
        let max_growth = if self.reserved_slots() > 0 { 2.5 } else { 1.8 };
        let growth = (self.frame.height() as f32 / natural_height).clamp(0.8, max_growth);

        // Horizontal slots are narrow, and height-driven scaling alone makes
        // the bar text (name / value / percent) collide and truncate. The 1.5
        // slack keeps full-width vertical cards at their familiar sizing.
        let natural_width = (self.frame.scaled(NATURAL_WIDTH) - padding * 2.0).max(1.0);
        let font_growth = growth.min((card_width / natural_width * 1.5).max(0.5));
        sizes.grown(growth, font_growth)
    }

    pub fn render_overlay(&mut self) {
        let max_display = self.config.max_display as usize;
        // Move mode shows one sample per reserved slot, so the user sees the
        // true card size and where the slots sit
        let samples = self.frame.is_in_move_mode().then(|| {
            sample_challenges(match self.reserved_slots() {
                0 => max_display.clamp(1, 2),
                reserved => reserved,
            })
        });
        let live = std::mem::take(&mut self.data.entries);
        let challenges: Vec<&ChallengeEntry> = match &samples {
            Some(samples) => samples.iter().collect(),
            None => live.iter().filter(|c| c.enabled).take(max_display).collect(),
        };
        self.render_cards(&challenges);
        self.data.entries = live;
    }

    fn render_cards(&mut self, challenges: &[&ChallengeEntry]) {
        let count = challenges.len();
        let slots = self.slot_count(count);
        let card_width = self.card_width(slots);
        let sizes = self.sizes(challenges, slots, card_width);

        let padding = self.frame.edge_margin();
        let cards_height = match self.config.layout {
            ChallengeLayout::Vertical => {
                let cards: f32 = challenges.iter().map(|c| sizes.card_height(c)).sum();
                cards + count.saturating_sub(1) as f32 * CARD_SPACING
            }
            ChallengeLayout::Horizontal => sizes.tallest_card(challenges),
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
                ChallengeLayout::Vertical => y_cursor += sizes.card_height(challenge) + CARD_SPACING,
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
            show_background: self.options.show_background_bar,
            gradient: self.appearance.bar_gradient,
            gradient_intensity: self.options.gradient_intensity,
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

    /// Challenge name with the duration on its right, underlined. The name is
    /// cut to leave room for the duration
    fn draw_title(&mut self, challenge: &ChallengeEntry, x: f32, y: f32, width: f32, sizes: &CardSizes) {
        let color = self.frame.text_color();
        let baseline = y + sizes.title_font_size;
        // Smaller text is raised to look centered beside larger text
        let raised = |font_size: f32| baseline - (sizes.title_font_size - font_size) * 0.3;

        let mut max_width = width;
        if self.appearance.show_duration {
            let font_size = sizes.duration_font_size;
            let duration = format!("({})", formatting::format_duration_f32(challenge.duration_secs));
            let (duration_width, _) = self.frame.measure_text(&duration, font_size);
            let duration_x = x + width - duration_width;
            self.frame
                .draw_text_glowed(&duration, duration_x, raised(font_size), font_size, color);
            max_width -= duration_width + 4.0 * sizes.scale;
        }

        let (title, font_size) = self.fit_title(&challenge.name, max_width, sizes.title_font_size);
        self.frame
            .draw_text_glowed(&title, x, raised(font_size), font_size, color);
        draw_separator(&mut self.frame, x, baseline + sizes.spacing + 2.0, width, color);
    }

    /// Cut a title to `max_width`, shrinking the font down to ~70% when the
    /// cut leaves too little of the name to read (very narrow cards)
    fn fit_title(&mut self, title: &str, max_width: f32, font_size: f32) -> (String, f32) {
        const MIN_CHARS: usize = 4;
        const SHRINK_STEPS: usize = 6;
        let max_width = max_width.max(0.0);
        let mut size = font_size;
        let mut fitted = self.frame.truncate_to_width(title, max_width, size, false);
        for _ in 0..SHRINK_STEPS {
            if fitted == title || fitted.chars().count() >= MIN_CHARS {
                break;
            }
            size *= 0.95;
            fitted = self.frame.truncate_to_width(title, max_width, size, false);
        }
        (fitted, size)
    }
}

/// The best players with their rank. The local player always shows: pinned in
/// the last row with their real rank when outside
fn shown_players(by_player: &[PlayerContribution]) -> Vec<(usize, &PlayerContribution)> {
    // Sorted by value, so position is rank
    let mut ranked = (1..).zip(by_player);
    let mut players: Vec<_> = ranked.by_ref().take(MAX_PLAYERS).collect();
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
    let lift = |v: f32| v + (1.0 - v) * 0.45;
    Color::from_rgba(lift(c.red()), lift(c.green()), lift(c.blue()), c.alpha()).unwrap_or(c)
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
