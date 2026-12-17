//! Sizes and positions inside one boss entry
//!
//! Window width is "zoom" and height is capacity: entries are sized so exactly
//! the visible-bosses setting fills the window, and only shrink past that
//! count. Every part keeps its space whether or not it is shown right now, so
//! neither effects landing mid-fight nor a missing target resize anything.

use baras_types::{BossHealthConfig, IconPosition};

use crate::utils::clamp_font_scale;
use crate::widgets::stacked_height;

pub(super) const BASE_WIDTH: f32 = 250.0;
pub(super) const BASE_HEIGHT: f32 = 100.0;

/// Base layout values (at BASE_WIDTH x BASE_HEIGHT)
const BASE_READOUT_HEIGHT: f32 = 20.0;
const BASE_ENTRY_SPACING: f32 = 8.0;
const BASE_PADDING: f32 = 8.0;
const BASE_FONT_SIZE: f32 = 13.0 * 0.70;

/// Maximum number of bosses we optimize scaling for
pub(super) const MAX_SUPPORTED_BOSSES: usize = 7;
/// Icon slots reserved when the effect icons sit beside the bar (left/right):
/// horizontal space is scarce there, so extras are dropped.
const SIDE_ICON_SLOTS: usize = 4;
/// Gap between adjacent effect icons.
const ICON_SPACING: f32 = 2.0;
/// Gap above and below a row of effect icons
const ICON_ROW_GAP: f32 = 3.0;
/// Minimum compression factor to keep entries readable
const MIN_COMPRESSION: f32 = 0.4;
/// Upper bound on the height-scale-driven vertical factor
const MAX_HEIGHT_FACTOR: f32 = 2.0;

/// One entry from the top: icons when above, the bar, the gutter, icons when below
pub(super) struct EntryLayout {
    /// Text and line scale, from the window width alone
    pub scale: f32,
    pub padding: f32,
    /// Gap between entries
    pub spacing: f32,
    pub bar_x: f32,
    pub bar_width: f32,
    pub bar_height: f32,
    /// Strip under the bar; 0 with every gutter element turned off
    pub gutter_height: f32,
    /// Multiply the element radius by this
    pub radius_scale: f32,
    pub font_size: f32,
    pub gutter_font_size: f32,
    icon_position: IconPosition,
    icon_size: f32,
    /// Height the icons take above or below the bar; 0 beside it or when off
    icon_row_height: f32,
}

/// Where the effect icons of one entry go
pub(super) struct IconStrip {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// From one icon to the next; negative when growing leftward
    pub advance: f32,
    /// Slots reserved beside the bar; None = a full-width row without a limit
    pub slots: Option<usize>,
}

impl EntryLayout {
    /// The layout for `count` entries in a window of this size
    pub fn new(config: &BossHealthConfig, (width, height): (f32, f32), count: usize) -> Self {
        // Mildly clamped so extreme shapes stay reasonable
        let scale = (width / BASE_WIDTH).clamp(0.5, 2.5);
        let padding = BASE_PADDING * scale;

        // Vertical factor at which exactly `count` entries fill the window
        let full_size = Rows::new(config, scale, 1.0);
        let fit = |count: usize| {
            let usable = (height - padding * 2.0).max(1.0);
            usable / stacked_height(count, full_size.height(), BASE_ENTRY_SPACING * scale)
        };
        let visible = (config.visible_bosses as usize).clamp(1, MAX_SUPPORTED_BOSSES);
        let factor = fit(visible)
            .min(fit(count.max(1)))
            .clamp(MIN_COMPRESSION, MAX_HEIGHT_FACTOR);
        let rows = Rows::new(config, scale, factor);

        // Icons beside the bar take width instead of height
        let beside = config.show_icons && !is_icon_row(config.icon_position);
        let strip_width = if beside {
            SIDE_ICON_SLOTS as f32 * (rows.icon_size + ICON_SPACING) + 2.0 * scale
        } else {
            0.0
        };
        let left_strip = if config.icon_position == IconPosition::Left {
            strip_width
        } else {
            0.0
        };

        // Text scaled up by the user fills the empty space in the rows instead of growing them
        let font_size = rows.font_size * clamp_font_scale(config.font_scale);
        Self {
            scale,
            padding,
            spacing: BASE_ENTRY_SPACING * scale * factor,
            bar_x: padding + left_strip,
            bar_width: width - padding * 2.0 - strip_width,
            bar_height: rows.bar,
            gutter_height: rows.gutter,
            radius_scale: scale * factor,
            font_size: font_size.min(rows.bar * 0.42),
            gutter_font_size: (font_size * 0.60 * lower_bar_scale(config)).min(rows.gutter * 0.9),
            icon_position: config.icon_position,
            icon_size: rows.icon_size,
            icon_row_height: rows.icon_row,
        }
    }

    /// Bar and gutter, which read as one shape
    pub fn unit_height(&self) -> f32 {
        self.bar_height + self.gutter_height
    }

    pub fn entry_height(&self) -> f32 {
        self.unit_height() + self.icon_row_height
    }

    /// Top of the bar in an entry starting at `y`
    pub fn bar_y(&self, y: f32) -> f32 {
        match self.icon_position {
            IconPosition::Top => y + self.icon_row_height,
            _ => y,
        }
    }

    /// Icons beside the bar are centered on it, shrink to its height, and hug
    /// it growing outward, so empty slots never open a gap
    pub fn icon_strip(&self, y: f32) -> IconStrip {
        let bar_y = self.bar_y(y);
        if is_icon_row(self.icon_position) {
            let row_y = match self.icon_position {
                IconPosition::Top => y,
                _ => bar_y + self.unit_height(),
            };
            return IconStrip {
                x: self.bar_x,
                y: row_y + ICON_ROW_GAP,
                size: self.icon_size,
                advance: self.icon_size + ICON_SPACING,
                slots: None,
            };
        }
        let size = self.icon_size.min(self.unit_height());
        let gap = 2.0 * self.scale;
        let (x, advance) = if self.icon_position == IconPosition::Left {
            (self.bar_x - gap - size, -(size + ICON_SPACING))
        } else {
            (self.bar_x + self.bar_width + gap, size + ICON_SPACING)
        };
        IconStrip {
            x,
            y: bar_y + (self.unit_height() - size) / 2.0,
            size,
            advance,
            slots: Some(SIDE_ICON_SLOTS),
        }
    }
}

/// Heights of an entry's parts at a vertical factor
struct Rows {
    font_size: f32,
    /// Name line and HP readout line
    bar: f32,
    gutter: f32,
    icon_size: f32,
    icon_row: f32,
}

impl Rows {
    fn new(config: &BossHealthConfig, scale: f32, factor: f32) -> Self {
        let font_size = BASE_FONT_SIZE * scale * font_step(factor);
        let text_padding = 1.5 * scale * factor;
        let readout = BASE_READOUT_HEIGHT * scale * factor;
        let icon_size = readout * 0.72 * config.icon_scale.clamp(0.5, 2.0);

        let gutter = if config.show_target || config.show_hp_markers || config.show_shield {
            // Half rate, so the strip grows gently as its text scales up
            let growth = 1.0 + (lower_bar_scale(config) - 1.0) * 0.5;
            (font_size * 0.60 + text_padding * 2.0) * growth
        } else {
            0.0
        };
        let icon_row = if config.show_icons && is_icon_row(config.icon_position) {
            icon_size + ICON_ROW_GAP * 2.0
        } else {
            0.0
        };
        Self {
            font_size,
            bar: font_size * 0.79 + text_padding * 2.0 + readout,
            gutter,
            icon_size,
            icon_row,
        }
    }

    fn height(&self) -> f32 {
        self.bar + self.gutter + self.icon_row
    }
}

/// Icons in a row above or below the bar, rather than beside it
fn is_icon_row(position: IconPosition) -> bool {
    matches!(position, IconPosition::Top | IconPosition::Bottom)
}

/// The user's gutter text scale
fn lower_bar_scale(config: &BossHealthConfig) -> f32 {
    config.lower_bar_scale.clamp(0.5, 2.0)
}

/// Quantize the vertical factor into discrete font steps so text size stays
/// put while entries are added or removed; bar geometry still scales smoothly.
fn font_step(factor: f32) -> f32 {
    [1.5, 1.25, 1.0, 0.85, 0.70]
        .into_iter()
        .find(|step| factor >= *step)
        .unwrap_or(0.55)
}
