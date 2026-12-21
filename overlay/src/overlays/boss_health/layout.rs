//! Sizes and positions inside one boss entry
//!
//! Entries render at the overlay's scale and only shrink when more bosses are
//! alive than the window holds. Every part keeps its space whether or not it
//! is shown right now, so neither effects landing mid-fight nor a missing
//! target resize anything.

use baras_types::{
    BOSS_ENTRY_SPACING, BOSS_PADDING, BossHealthConfig, BossRows, ICON_ROW_GAP, IconPosition, is_icon_row,
    lower_bar_scale,
};

use crate::widgets::stacked_height;

/// Icon slots reserved when the effect icons sit beside the bar (left/right):
/// horizontal space is scarce there, so extras are dropped.
const SIDE_ICON_SLOTS: usize = 4;
/// Gap between adjacent effect icons.
const ICON_SPACING: f32 = 2.0;
/// Smallest squeeze, so entries stay readable when many bosses are alive
const MIN_COMPRESSION: f32 = 0.4;

/// One entry from the top: icons when above, the bar, the gutter, icons when below
pub(super) struct EntryLayout {
    /// The overlay's scale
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
    /// The layout for `count` entries at `scale` in a window of this size
    pub fn new(
        config: &BossHealthConfig,
        scale: f32,
        font_scale: f32,
        (width, height): (f32, f32),
        count: usize,
    ) -> Self {
        let padding = BOSS_PADDING * scale;

        // Squeeze only when `count` entries at full size overflow the window
        let full_size = BossRows::new(config, scale, 1.0);
        let usable = (height - padding * 2.0).max(1.0);
        let stack = stacked_height(count.max(1), full_size.height(), BOSS_ENTRY_SPACING * scale);
        let factor = (usable / stack).clamp(MIN_COMPRESSION, 1.0);
        let rows = BossRows::new(config, scale, factor);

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
        let font_size = rows.font_size * font_scale;
        Self {
            scale,
            padding,
            spacing: BOSS_ENTRY_SPACING * scale * factor,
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
    pub(crate) fn unit_height(&self) -> f32 {
        self.bar_height + self.gutter_height
    }

    pub(crate) fn entry_height(&self) -> f32 {
        self.unit_height() + self.icon_row_height
    }

    /// Window height `count` entries take, padding included; 0 for none
    pub(crate) fn content_height(&self, count: usize) -> f32 {
        match stacked_height(count, self.entry_height(), self.spacing) {
            0.0 => 0.0,
            height => height + self.padding * 2.0,
        }
    }

    /// Top of the bar in an entry starting at `y`
    pub(crate) fn bar_y(&self, y: f32) -> f32 {
        match self.icon_position {
            IconPosition::Top => y + self.icon_row_height,
            _ => y,
        }
    }

    /// Icons beside the bar are centered on it, shrink to its height, and hug
    /// it growing outward, so empty slots never open a gap
    pub(crate) fn icon_strip(&self, y: f32) -> IconStrip {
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
