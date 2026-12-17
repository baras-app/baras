//! One boss: bar, gutter and effect icons

use std::sync::Arc;

use baras_core::game_data::Role;
use baras_types::BossHealthConfig;
use tiny_skia::Color;

use super::BossEffectIcon;
use super::layout::EntryLayout;
use crate::class_icons::get_role_icon;
use crate::frame::OverlayFrame;
use crate::utils::{IconRgba, color_from_rgba};
use crate::widgets::{IconBorder, IconText, IconTile, ProgressBar, colors, draw_icon_placeholder};

const SHIELD_COLOR: [u8; 4] = [100, 180, 255, 200];
const MARKER_LINE_COLOR: [u8; 4] = [255, 255, 255, 180];
/// Icon slots shown in move mode when the icons have a full row
const PLACEHOLDER_ICONS: usize = 3;

/// What one boss shows, live or as a sample. The config decides which parts are drawn
pub(super) struct BossEntry<'a> {
    pub name: &'a str,
    /// Health left, 0 to 1
    pub progress: f32,
    pub health: String,
    pub percent: String,
    /// HP percent and label of the next phase marker
    pub marker: Option<(f32, &'a str)>,
    pub shield: Option<Shield<'a>>,
    pub target: Option<(&'a str, Option<Role>)>,
    pub icons: EntryIcons<'a>,
}

pub(super) struct Shield<'a> {
    /// Share of the shield left
    pub progress: f32,
    pub amount: String,
    pub icon: Option<&'a Arc<IconRgba>>,
}

pub(super) enum EntryIcons<'a> {
    Effects(Vec<(&'a BossEffectIcon, String)>),
    /// Empty slots, in move mode
    Placeholders,
}

impl BossEntry<'_> {
    /// Draw the entry with its top at `y`
    pub fn draw(&self, frame: &mut OverlayFrame, config: &BossHealthConfig, layout: &EntryLayout, y: f32) {
        let (x, width, bar_height) = (layout.bar_x, layout.bar_width, layout.bar_height);
        let bar_y = layout.bar_y(y);
        let radius = frame.element_radius() * layout.radius_scale;

        // One background and one outline around bar and gutter, so they read as one shape
        let background = Color::from_rgba(0.10, 0.10, 0.10, 0.88).unwrap_or(Color::BLACK);
        frame.fill_rounded_rect(x, bar_y, width, layout.unit_height(), radius, background);
        ProgressBar::new("", self.progress)
            .with_fill_color(color_from_rgba(config.bar_color))
            .with_gradient(config.bar_gradient)
            .render(frame, x, bar_y, width, bar_height, layout.font_size, radius);

        if let Some((percent, _)) = self.marker.filter(|_| config.show_hp_markers) {
            // Slightly thinner than the border
            let line_width = 0.6 * layout.scale;
            let line_x = x + percent / 100.0 * width - line_width / 2.0;
            let color = color_from_rgba(MARKER_LINE_COLOR);
            frame.fill_rect(line_x, bar_y, line_width, bar_height, color);
        }
        self.draw_bar_text(frame, config, layout, bar_y);

        let gutter_y = bar_y + bar_height;
        if layout.gutter_height > 0.0 {
            self.draw_gutter(frame, config, layout, gutter_y, radius);
        }

        if config.show_border {
            let line_width = 0.8 * layout.scale;
            let color = color_from_rgba(config.border_color);
            if layout.gutter_height > 0.0 {
                frame.fill_rect(x, gutter_y - line_width / 2.0, width, line_width, color);
            }
            frame.stroke_rounded_rect(x, bar_y, width, layout.unit_height(), radius, line_width, color);
        }

        if config.show_icons {
            self.draw_icons(frame, config, layout, y);
        }
    }

    /// Name above the HP value on the left, the percent large on the right.
    /// Without the HP value the name takes the bar's full height.
    fn draw_bar_text(&self, frame: &mut OverlayFrame, config: &BossHealthConfig, layout: &EntryLayout, bar_y: f32) {
        let color = frame.text_color();
        let padding = 4.0 * layout.scale;
        let x = layout.bar_x + padding;
        let (height, font_size) = (layout.bar_height, layout.font_size);
        let large = |font_size: f32| (font_size * 1.45).min(height * 0.55);

        let mut max_width = layout.bar_width - padding * 2.0;
        if config.show_percent {
            let percent_font_size = large(font_size);
            let width = frame.measure_icon_text(&self.percent, percent_font_size);
            let percent_x = layout.bar_x + layout.bar_width - width - padding * 2.0;
            draw_centered(
                frame,
                &self.percent,
                percent_x,
                bar_y + height / 2.0,
                percent_font_size,
                color,
            );
            // Reserved at full width, so the text beside it doesn't move as the number shrinks
            max_width -= width.max(frame.measure_icon_text("100.0%", percent_font_size)) + padding;
        }

        let mut draw_line = |text: &str, middle: f32, font_size: f32| {
            let text = frame.truncate_to_width(text, max_width, font_size, true);
            draw_centered(frame, &text, x, middle, font_size, color);
        };
        let name_font_size = font_size * 0.79;
        if config.show_hp_value {
            draw_line(self.name, bar_y + height * 0.25, name_font_size);
            // Raised so the text doesn't hug the bar's bottom edge
            let middle = bar_y + height * 0.75 - 2.0 * layout.scale;
            draw_line(&self.health, middle, font_size);
        } else {
            draw_line(self.name, bar_y + height / 2.0, large(name_font_size));
        }
    }

    /// Next phase marker on the left, shield in the center over its fill,
    /// target on the right. Missing parts leave their place empty.
    fn draw_gutter(
        &self,
        frame: &mut OverlayFrame,
        config: &BossHealthConfig,
        layout: &EntryLayout,
        y: f32,
        radius: f32,
    ) {
        let (x, width, height) = (layout.bar_x, layout.bar_width, layout.gutter_height);
        let (font_size, color) = (layout.gutter_font_size, frame.text_color());
        let padding = 4.0 * layout.scale;
        let middle = y + height / 2.0;
        let icon_size = height * 0.8;
        let icon_y = middle - icon_size / 2.0;
        let icon_gap = 2.0 * layout.scale;
        let shield = self.shield.as_ref().filter(|_| config.show_shield);
        let target = self.target.filter(|_| config.show_target);

        if let Some(shield) = shield
            && shield.progress > 0.0
        {
            let fill = color_from_rgba(SHIELD_COLOR);
            frame.fill_rounded_rect(x, y, width * shield.progress, height, radius, fill);
        }

        if let Some((percent, label)) = self.marker.filter(|_| config.show_hp_markers) {
            // Only make room for what is there
            let max_width = if shield.is_some() {
                width * 0.4
            } else if target.is_some() {
                width * 0.5
            } else {
                width - padding * 2.0
            };
            let text = format!("{}% {}", percent as u32, label);
            let text = frame.truncate_to_width(&text, max_width, font_size, true);
            draw_centered(frame, &text, x + padding, middle, font_size, color);
        }

        if let Some((name, role)) = target {
            let icon = role.and_then(|role| get_role_icon(role.icon_name()));
            let text = match icon {
                Some(_) => name.to_string(),
                None => format!("⌖ {name}"),
            };
            let text = frame.truncate_to_width(&text, width * 0.4, font_size, true);
            let text_x = x + width - frame.measure_icon_text(&text, font_size) - padding;
            if let Some(icon) = icon {
                let icon_x = text_x - icon_gap - icon_size;
                frame.draw_image(
                    &icon.rgba,
                    icon.width,
                    icon.height,
                    icon_x,
                    icon_y,
                    icon_size,
                    icon_size,
                );
            }
            draw_centered(frame, &text, text_x, middle, font_size, color);
        }

        if let Some(shield) = shield {
            // Icon and amount centered together
            let icon_width = shield.icon.map_or(0.0, |_| icon_size + icon_gap);
            let text_width = frame.measure_icon_text(&shield.amount, font_size);
            let group_x = x + (width - icon_width - text_width) / 2.0;
            if let Some(icon) = shield.icon {
                let (icon_w, icon_h, rgba) = &**icon;
                frame.draw_image(rgba, *icon_w, *icon_h, group_x, icon_y, icon_size, icon_size);
            }
            draw_centered(frame, &shield.amount, group_x + icon_width, middle, font_size, color);
        }
    }

    fn draw_icons(&self, frame: &mut OverlayFrame, config: &BossHealthConfig, layout: &EntryLayout, y: f32) {
        let strip = layout.icon_strip(y);
        let mut x_cursor = strip.x;
        match &self.icons {
            EntryIcons::Effects(icons) => {
                for (effect, time) in icons.iter().take(strip.slots.unwrap_or(usize::MAX)) {
                    let tile = IconTile {
                        icon: effect
                            .icon
                            .as_ref()
                            .filter(|_| effect.show_icon)
                            .map(|icon| (effect.icon_ability_id, icon)),
                        gray: false,
                        color: color_from_rgba(effect.color),
                        // The time elapsed
                        dimmed: 1.0 - effect.progress(),
                        border: IconBorder::Auto,
                        center: Some(IconText {
                            text: time,
                            font_size: strip.size * 0.38,
                            color: colors::countdown(effect.remaining_secs),
                        }),
                        badges: &[],
                    };
                    tile.render(frame, x_cursor, strip.y, strip.size);
                    x_cursor += strip.advance;
                }
            }
            EntryIcons::Placeholders => {
                let tint = color_from_rgba(config.bar_color);
                for _ in 0..strip.slots.unwrap_or(PLACEHOLDER_ICONS) {
                    draw_icon_placeholder(frame, x_cursor, strip.y, strip.size, strip.size, 2.0, tint);
                    x_cursor += strip.advance;
                }
            }
        }
    }
}

/// Bold text vertically centered on `middle`
fn draw_centered(frame: &mut OverlayFrame, text: &str, x: f32, middle: f32, font_size: f32, color: Color) {
    frame.draw_text_with_glow(text, x, middle + font_size / 3.0, font_size, color, true, false);
}
