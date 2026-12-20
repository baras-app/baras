//! Card sizes of the challenge overlay, shared by the renderer and the
//! one-time move from Sized to Fit to a stored scale.

use super::challenge::ChallengeLayout;
use super::metric_layout::header_height;
use super::settings::OverlaySettings;
use crate::EDGE_MARGIN;
use crate::frame_style::MAX_BORDER_WIDTH;

/// Card width at 100% scale that fonts are sized for; narrower cards shrink them
pub const CHALLENGE_NATURAL_WIDTH: f32 = 320.0;
pub const CARD_SPACING: f32 = 8.0;
/// Most player bars on one card
pub const CARD_MAX_PLAYERS: usize = 8;
const BASE_BAR_HEIGHT: f32 = 18.0;
const BASE_FONT_SIZE: f32 = 13.0;
const BASE_HEADER_FONT_SIZE: f32 = 12.0;
/// Smaller than the header
const BASE_DURATION_FONT_SIZE: f32 = 10.0;

/// Sizes inside a card
#[derive(Debug, Clone, Copy)]
pub struct CardSizes {
    pub scale: f32,
    pub title_font_size: f32,
    pub duration_font_size: f32,
    pub font_size: f32,
    pub bar_height: f32,
    /// Gap after every bar, also used around the title's line and the footer
    pub spacing: f32,
    pub radius: f32,
    pub show_footer: bool,
}

impl CardSizes {
    /// Sizes at `scale`; `bar_gap` stays in flat pixels
    pub fn new(scale: f32, font_scale: f32, bar_gap: f32, radius: f32, show_footer: bool) -> Self {
        let font_scale = font_scale * scale;
        Self {
            scale,
            title_font_size: BASE_HEADER_FONT_SIZE * font_scale,
            duration_font_size: BASE_DURATION_FONT_SIZE * font_scale,
            font_size: BASE_FONT_SIZE * font_scale,
            bar_height: BASE_BAR_HEIGHT * scale,
            spacing: bar_gap,
            radius: radius * scale,
            show_footer,
        }
    }

    /// Bars and footer are slightly smaller than the configured font
    pub fn bar_font_size(&self) -> f32 {
        self.font_size - 2.0
    }

    pub fn title_height(&self) -> f32 {
        header_height(self.title_font_size, self.spacing, self.scale)
    }

    /// A card with this many player bars
    pub fn card_height(&self, players: usize) -> f32 {
        let footer = if self.show_footer {
            self.bar_font_size() + self.spacing
        } else {
            0.0
        };
        let players = players.min(CARD_MAX_PLAYERS) as f32;
        self.title_height() + players * (self.bar_height + self.spacing) + footer
    }

    /// Bars shrink with the window height; fonts are also limited by the card width
    pub fn shrunk(self, bars: f32, fonts: f32) -> Self {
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

impl OverlaySettings {
    /// Challenges once stretched full cards so the Sized to Fit count filled
    /// the window. Cards now keep their scale and that count becomes `cards`;
    /// the scale is multiplied by the old stretch, so those cards keep about
    /// the size they had. Runs after `freeze_list_scales`, which stores the
    /// scale it multiplies.
    pub(super) fn migrate_challenge_scale(&mut self) {
        /// Old limits of the stretch with a reserved count
        const STRETCH: (f32, f32) = (0.8, 2.5);
        let Some(sized_for) = self.challenge_overlay.legacy_visible_challenges.take() else {
            return;
        };
        let (Some(scale), true) = (self.list_scale("challenges"), sized_for > 0) else {
            return;
        };
        self.challenge_overlay.cards = sized_for.min(8);
        let style = self.frame_style_for("challenges");
        let appearance = self.get_appearance("challenges");
        let gap = appearance.bar_gap.unwrap_or(self.metric_bar_gap);
        let sizes = CardSizes::new(scale, style.font_scale, gap, 0.0, appearance.show_footer);
        let rows = match self.challenge_overlay.layout {
            ChallengeLayout::Vertical => sized_for.min(8) as usize,
            ChallengeLayout::Horizontal => 1,
        };
        let card = sizes.card_height(CARD_MAX_PLAYERS);
        let padding = EDGE_MARGIN + style.border_width.clamp(0.0, MAX_BORDER_WIDTH);
        let stack = rows as f32 * card + (rows - 1) as f32 * CARD_SPACING + padding * 2.0;
        let height = self.get_position("challenges").height as f32;
        let stretch = (height / stack).clamp(STRETCH.0, STRETCH.1);
        self.set_list_scale("challenges", scale * stretch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "[challenge_overlay]\nvisible_challenges = 2\n[scales]\nchallenges = 1.0\n[positions.challenges]\nx = 0\ny = 0\nwidth = 320\nheight = 700\nmonitor_id = \"m\"\n";

    #[test]
    fn reserved_cards_keep_their_stretch_in_the_scale() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        let scale = s.list_scale("challenges").unwrap();
        // Two full cards stretched into a tall window: bigger cards, both still fit
        assert!(scale > 1.0);
        let style = s.frame_style_for("challenges");
        let a = s.get_appearance("challenges");
        let sizes = CardSizes::new(
            scale,
            style.font_scale,
            a.bar_gap.unwrap_or(s.metric_bar_gap),
            0.0,
            a.show_footer,
        );
        assert!(2.0 * sizes.card_height(CARD_MAX_PLAYERS) + CARD_SPACING <= 700.0);

        // Stored now: a second load changes nothing
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("visible_challenges"));
        assert_eq!(s.challenge_overlay.cards, 2);
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.list_scale("challenges"), Some(scale));
    }

    #[test]
    fn auto_keeps_its_scale() {
        let mut s: OverlaySettings =
            toml::from_str(&OLD.replace("visible_challenges = 2", "visible_challenges = 0")).unwrap();
        s.migrate_legacy();
        assert_eq!(s.list_scale("challenges"), Some(1.0));
    }
}
