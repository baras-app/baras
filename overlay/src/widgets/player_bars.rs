//! Bars of players with their class or discipline icon

use baras_types::ClassIconMode;
use tiny_skia::Color;

use crate::class_icons::{Role, get_discipline_icon, get_role_colored_class_icon, get_white_class_icon};
use crate::frame::OverlayFrame;
use crate::name_cover::NameAlias;
use crate::widgets::{ProgressBar, colors, draw_icon_placeholder};

/// Look shared by every player's bar in a list
#[derive(Debug, Clone, Copy)]
pub struct PlayerBars {
    pub x: f32,
    /// Icon and bar together
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub font_size: f32,
    pub icon_mode: ClassIconMode,
    /// Track behind the fill
    pub show_background: bool,
    pub gradient: bool,
    pub gradient_intensity: f32,
    /// Players drawn so far per role (tank, healer, damage, unknown), which
    /// number the names in the streaming mirror
    pub role_counts: [u8; 4],
}

#[derive(Debug, Clone)]
pub struct PlayerBar<'a> {
    pub name: &'a str,
    /// Drawn before the name ("1. ")
    pub rank: Option<usize>,
    pub role: Option<Role>,
    pub class_icon: Option<&'a str>,
    pub discipline_icon: Option<&'a str>,
    /// The local player's text is bold
    pub is_local: bool,
    pub progress: f32,
    pub color: Color,
    /// Share of the fill in `color`, and the color of the rest
    pub split: Option<(f32, Option<Color>)>,
    pub center_text: Option<String>,
    pub right_text: Option<String>,
}

impl PlayerBars {
    /// Draw one player with the top at `y`
    pub fn draw(&mut self, frame: &mut OverlayFrame, y: f32, player: &PlayerBar) {
        let &mut Self {
            x,
            width,
            height,
            radius,
            ..
        } = self;
        let scale = frame.scale_factor();
        let icon_name = match self.icon_mode {
            ClassIconMode::None => None,
            ClassIconMode::Class => player.class_icon,
            ClassIconMode::Discipline => player.discipline_icon.or(player.class_icon),
        };

        // Discipline icons are opaque squares that would hide where the fill
        // starts, so they get a column left of the bar. Class icons are
        // silhouettes: they sit on the bar, slightly inset, and push the label
        let has_column = self.icon_mode == ClassIconMode::Discipline;
        let inset = if has_column { 0.0 } else { 2.0 * scale };
        let icon_size = height - inset * 2.0;
        let bar_offset = if has_column { icon_size - scale } else { 0.0 };
        let label_offset = match icon_name {
            Some(_) if !has_column => icon_size + inset,
            _ => 0.0,
        };

        let prefix = player.rank.map(|rank| format!("{rank}. ")).unwrap_or_default();
        let mut bar = ProgressBar::new(format!("{prefix}{}", player.name), player.progress)
            .with_name_alias(self.next_alias(player))
            .with_name_prefix_len(prefix.len())
            .with_label_offset(label_offset)
            .with_fill_color(player.color)
            .with_text_color(frame.text_color())
            .with_gradient(self.gradient)
            .with_gradient_intensity(self.gradient_intensity)
            .with_text_glow();
        bar.center_text = player.center_text.clone();
        bar.right_text = player.right_text.clone();
        bar.bold_text = player.is_local;
        if !self.show_background {
            bar.bg_color = colors::transparent();
        }
        if let Some((fraction, color)) = player.split {
            bar = bar.with_split(fraction);
            bar.split_color = color;
        }
        bar.render(
            frame,
            x + bar_offset,
            y,
            width - bar_offset,
            height,
            self.font_size,
            radius,
        );

        let icon = icon_name.and_then(|name| match player.role {
            _ if has_column => get_discipline_icon(name),
            Some(role) => get_role_colored_class_icon(name, role),
            None => get_white_class_icon(name),
        });
        if let Some(icon) = icon {
            frame.draw_image_with_shadow(icon, x + inset, y + inset, icon_size, icon_size);
        } else if has_column {
            // Keeps the column from reading as a hole
            draw_icon_placeholder(frame, x, y, icon_size, icon_size, radius, player.color);
        }
    }

    fn next_alias(&mut self, player: &PlayerBar) -> NameAlias {
        let count = &mut self.role_counts[player.role.map_or(3, |role| role as usize)];
        *count = count.saturating_add(1);
        NameAlias {
            role: player.role,
            index: *count,
            is_self: player.is_local,
        }
    }
}
