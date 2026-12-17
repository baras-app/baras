//! What a frame shows of its player: effect squares, role and class icon

use tiny_skia::Color;

use super::{RaidEffect, RaidFrame, RaidOverlay};
use crate::class_icons::{get_role_icon, get_white_class_icon};
use crate::widgets::{Align, TextLine, TextLook, colors, draw_icon_veil, draw_icon_wipe};

/// Effect size bounds (in pixels before scaling)
const EFFECT_SIZE_MIN: f32 = 8.0;
const EFFECT_SIZE_MAX: f32 = 36.0;

/// Effect offset bounds, from the frame's top left corner: negative = outside the frame
const EFFECT_OFFSET_MIN: f32 = -20.0;
const EFFECT_OFFSET_MAX: f32 = 30.0;

const EFFECT_RADIUS: f32 = 2.0;

/// Left and bottom margin of the role and class icon, and the gap after each
const ICON_MARGIN_X: f32 = 3.0;
const ICON_MARGIN_Y: f32 = 2.0;
const ICON_GAP: f32 = 2.0;

impl RaidOverlay {
    fn effect_size(&self) -> f32 {
        self.config.effect_size.clamp(EFFECT_SIZE_MIN, EFFECT_SIZE_MAX)
    }

    /// Where the first effect of a frame at `(x, y)` goes
    fn effects_origin(&self, x: f32, y: f32) -> (f32, f32) {
        let clamp = |offset: f32| offset.clamp(EFFECT_OFFSET_MIN, EFFECT_OFFSET_MAX);
        (
            x + clamp(self.config.effect_horizontal_offset),
            y + clamp(self.config.effect_vertical_offset),
        )
    }

    /// Dashed square where a frame's first effect goes, shown in move mode
    pub(super) fn draw_placeholder_effect(&mut self, x: f32, y: f32) {
        let size = self.effect_size();
        let (x, y) = self.effects_origin(x, y);
        self.frame
            .fill_rounded_rect(x, y, size, size, EFFECT_RADIUS, colors::effect_icon_bg());
        let (line_width, dash, gap) = (1.0, 3.0, 2.0);
        self.frame.stroke_rounded_rect_dashed(
            x,
            y,
            size,
            size,
            EFFECT_RADIUS,
            line_width,
            colors::effect_icon_border(),
            dash,
            gap,
        );
    }

    /// Effects from the top left growing rightward, where the game puts debuffs
    pub(super) fn draw_effects(&mut self, raid_frame: &RaidFrame, x: f32, y: f32) {
        let size = self.effect_size();
        let (x, y) = self.effects_origin(x, y);
        let max_effects = self.config.max_effects_per_frame as usize;
        for (i, effect) in raid_frame.effects.iter().take(max_effects).enumerate() {
            self.draw_effect(effect, x + i as f32 * size * 1.2, y, size);
        }
    }

    /// Icon, or a square that empties as time runs out
    fn draw_effect(&mut self, effect: &RaidEffect, x: f32, y: f32, size: f32) {
        // Overlay toggle AND per-effect flag
        let show_icon = self.config.show_effect_icons && effect.show_icon;
        let icon = effect.icon.as_deref().filter(|_| show_icon);
        let remaining = effect.fill_percent();
        match icon {
            Some((width, height, rgba)) => {
                self.frame.draw_image(rgba, *width, *height, x, y, size, size);
                draw_icon_wipe(&mut self.frame, x, y, size, 1.0 - remaining);
            }
            None => {
                self.draw_effect_fill(effect.color, remaining, x, y, size);
                // The square's own fill marks the front: no line
                draw_icon_veil(&mut self.frame, x, y, size, 1.0 - remaining);
            }
        }

        // Opt-in colored borders keep a square recognizable as its fill runs out
        let mut border = colors::effect_bar_border();
        if icon.is_none() && self.config.effect_colored_borders {
            border = effect.color;
            border.set_alpha(1.0);
        }
        self.frame
            .stroke_rounded_rect(x, y, size, size, EFFECT_RADIUS, 1.0, border);

        if effect.charges > 1 || (effect.show_single_stack && effect.charges >= 1) {
            let count = effect.charges.to_string();
            let font_size = (size * 0.7).max(8.0);
            // Thin outline, no plate: the squares are small and the frames already busy
            TextLine::new(&count, font_size, colors::white(), TextLook::HeavyThin)
                .with_bold(true)
                .with_align(Align::Center)
                .draw_middle(&mut self.frame, x + size / 2.0, y + size / 2.0);
        }
    }

    /// Dark square with a fill whose top edge sinks as `remaining` shrinks
    fn draw_effect_fill(&mut self, mut color: Color, remaining: f32, x: f32, y: f32, size: f32) {
        self.frame
            .fill_rounded_rect(x, y, size, size, EFFECT_RADIUS, colors::effect_bar_bg());
        if remaining <= 0.0 {
            return;
        }
        // Flush with the square's edges: the border overlaps the outer half
        // pixel, so no dark gap shows. The bottom edge snaps to the pixel grid;
        // the top stays fractional so it moves smoothly
        let size = size.round();
        let height = size * remaining;
        // The top only follows the square's rounding while full
        let top_radius = if height >= size { EFFECT_RADIUS } else { 0.0 };
        color.apply_opacity(f32::from(self.config.effect_fill_opacity) / 255.0);
        self.frame.fill_corner_rounded_rect(
            x.round(),
            y.round() + size - height,
            size,
            height,
            [top_radius, top_radius, EFFECT_RADIUS, EFFECT_RADIUS],
            color,
        );
    }

    fn role_icon_size(&self) -> f32 {
        (self.geometry().frame_height * 0.3).clamp(10.0, 20.0)
    }

    /// Names of the role icon (tanks and healers only) and class icon to show
    fn icon_names<'a>(&self, raid_frame: &'a RaidFrame) -> (Option<&'static str>, Option<&'a str>) {
        (
            raid_frame.role.icon_name().filter(|_| self.config.show_role_icons),
            raid_frame
                .class_icon
                .as_deref()
                .filter(|_| self.config.show_class_icons),
        )
    }

    /// Width the role and class icon take at the bottom left of a frame, 0 without any
    pub(super) fn icons_width(&self, raid_frame: &RaidFrame) -> f32 {
        let (role, class) = self.icon_names(raid_frame);
        match role.is_some() as u8 + class.is_some() as u8 {
            0 => 0.0,
            count => ICON_MARGIN_X + count as f32 * (self.role_icon_size() + ICON_GAP),
        }
    }

    /// Role and class icon side by side at the frame's bottom left, so they show
    /// whatever the effect size
    pub(super) fn draw_role_and_class(&mut self, raid_frame: &RaidFrame, (x, y, w, h): (f32, f32, f32, f32)) {
        let (role, class) = self.icon_names(raid_frame);
        let size = self.role_icon_size();
        let icon_y = y + h - size - ICON_MARGIN_Y;
        let mut x_cursor = x + ICON_MARGIN_X;
        if let Some(icon) = role.and_then(get_role_icon) {
            self.frame
                .draw_image(&icon.rgba, icon.width, icon.height, x_cursor, icon_y, size, size);
            x_cursor += size + ICON_GAP;
        }
        if let Some(icon) = class.and_then(get_white_class_icon)
            && x_cursor + size <= x + w - ICON_GAP
        {
            self.frame.draw_image_with_shadow(icon, x_cursor, icon_y, size, size);
        }
    }
}
