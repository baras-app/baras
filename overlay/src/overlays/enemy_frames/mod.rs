//! Enemy HP Frames Overlay (PvP)
//!
//! An enemy-team mirror of the SWTOR operations frames: one compact cell per
//! enemy player showing HP (total + %), name + discipline, an HP bar colored
//! by class, and their current target. Frames keep stable first-seen slots.
//!
//! Extensibility: `EnemyFrame` carries a `guarded` flag (blue accent) and is
//! the intended home for future per-frame highlights (debuff tracking, etc.).

mod data;
mod samples;

use baras_types::{ClassColorConfig, EnemyFramesConfig, formatting};
use tiny_skia::Color;

pub use data::{EnemyFrame, EnemyFramesData};
use samples::placeholder_frames;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::class_icons::get_discipline_icon;
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{ProgressBar, colors};

// ─────────────────────────────────────────────────────────────────────────────
// Layout Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 320.0;
const BASE_HEIGHT: f32 = 240.0;
const BASE_PADDING: f32 = 4.0;
const BASE_GAP: f32 = 3.0;
/// Slots fill down the first column, then the second
const GRID_ROWS: usize = 4;
const GRID_COLUMNS: usize = 2;
const MIN_CELL_SIZE: f32 = 20.0;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

pub struct EnemyFramesOverlay {
    frame: OverlayFrame,
    config: EnemyFramesConfig,
    class_colors: ClassColorConfig,
    data: EnemyFramesData,
    european_number_format: bool,
}

impl EnemyFramesOverlay {
    pub fn new(
        window_config: OverlayConfig,
        config: EnemyFramesConfig,
        class_colors: ClassColorConfig,
    ) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Enemy Frames");

        Ok(Self {
            frame,
            config,
            class_colors,
            data: EnemyFramesData::default(),
            european_number_format: false,
        })
    }

    pub fn render(&mut self) {
        // Move mode with no live data: show placeholder frames so the user can
        // position/size the overlay outside a match
        let sampling = self.data.frames.is_empty() && self.frame.is_in_move_mode();
        let samples = sampling.then(placeholder_frames);
        let enemies = samples.as_ref().unwrap_or(&self.data.frames);
        if enemies.is_empty() {
            self.frame.begin_content(true, 0.0, 0.0);
            self.frame.end_frame();
            return;
        }

        // Ops-frame layout: 4 enemies (arena) fill one column, 8 (warzone)
        // two. Cells are always sized for the full warzone grid, so a
        // partially-seen team leaves empty window space rather than
        // stretching frames to fill it.
        let padding = self.frame.scaled(BASE_PADDING);
        let gap = self.frame.scaled(BASE_GAP);
        let cell_size = |window: u32, cells: usize| {
            let gaps = (cells - 1) as f32 * gap;
            ((window as f32 - padding * 2.0 - gaps) / cells as f32).max(MIN_CELL_SIZE)
        };
        let width = cell_size(self.frame.width(), GRID_COLUMNS);
        let height = cell_size(self.frame.height(), GRID_ROWS);
        let cell = Cell::new(&self.frame, &self.config, width, height);

        self.frame.begin_frame();
        for (i, enemy) in enemies.iter().enumerate() {
            let x = padding + (i / GRID_ROWS) as f32 * (width + gap);
            let y = padding + (i % GRID_ROWS) as f32 * (height + gap);
            let class_name = enemy.class_name.as_deref();
            let bar_color = class_name
                .and_then(|name| self.class_colors.for_class_name(name))
                .map_or_else(colors::enemy_unknown_class, color_from_rgba);
            cell.draw(&mut self.frame, enemy, bar_color, self.european_number_format, x, y);
        }
        self.frame.end_frame();
    }
}

/// Sizes inside every enemy's cell: name line, HP bar, then the target
struct Cell {
    width: f32,
    height: f32,
    radius: f32,
    inset: f32,
    /// The bar is the tallest row: it carries the HP value and percent
    name_height: f32,
    bar_height: f32,
    bar_radius: f32,
    name_font_size: f32,
    bar_font_size: f32,
    show_target: bool,
}

impl Cell {
    fn new(frame: &OverlayFrame, config: &EnemyFramesConfig, width: f32, height: f32) -> Self {
        let font_scale = config.scale.clamp(0.5, 2.0);
        // Without the target its row goes to the other two
        let (name_height, bar_height) = if config.show_target {
            (height * 0.30, height * 0.40)
        } else {
            (height * 0.45, height * 0.50)
        };
        Self {
            width,
            height,
            radius: frame.scaled(3.0),
            inset: frame.scaled(3.0),
            name_height,
            bar_height,
            bar_radius: frame.scaled(2.0),
            name_font_size: (name_height * 0.78).min(frame.scaled(14.0 * font_scale)),
            bar_font_size: (bar_height * 0.62).min(frame.scaled(13.0 * font_scale)),
            show_target: config.show_target,
        }
    }

    fn draw(&self, frame: &mut OverlayFrame, enemy: &EnemyFrame, bar_color: Color, eu: bool, x: f32, y: f32) {
        let &Self {
            width,
            height,
            radius,
            inset,
            ..
        } = self;
        frame.fill_rounded_rect(x, y, width, height, radius, colors::enemy_cell_bg());
        // Guard highlight (data wiring lands later)
        if enemy.guarded {
            frame.stroke_rounded_rect(x, y, width, height, radius, 1.5, colors::guard_blue());
        }

        self.draw_name(frame, enemy, x + inset, y);

        // Value left, percent right
        let hp = enemy.hp_fraction();
        let mut bar = ProgressBar::new("", hp)
            .with_fill_color(bar_color)
            .with_text_color(frame.text_color())
            .with_text_glow();
        if enemy.is_dead {
            bar.label = "DEAD".to_string();
        } else if enemy.max_hp > 0 {
            bar.label = formatting::format_compact(enemy.current_hp, eu);
            bar = bar.with_right_text(formatting::format_pct(hp as f64 * 100.0, eu));
        }
        let bar_y = y + self.name_height;
        bar.render(
            frame,
            x + inset,
            bar_y,
            width - inset * 2.0,
            self.bar_height,
            self.bar_font_size,
            self.bar_radius,
        );

        if self.show_target {
            let target_height = height - self.name_height - self.bar_height;
            let baseline = bar_y + self.bar_height + target_height * 0.78;
            self.draw_target(frame, enemy, x + inset, baseline);
        }

        // Gone from the log: dim the whole cell so the live enemies stand out
        if enemy.stale_secs.is_some() {
            frame.fill_rounded_rect(x, y, width, height, radius, colors::enemy_stale_dim());
        }
    }

    /// Discipline icon and name, with the seconds since last seen on the right
    fn draw_name(&self, frame: &mut OverlayFrame, enemy: &EnemyFrame, x: f32, y: f32) {
        let font_size = self.name_font_size;
        let baseline = y + self.name_height * 0.82;
        let mut right = x + self.width - self.inset * 2.0;
        if let Some(secs) = enemy.stale_secs {
            let text = format!("{secs}s");
            let text_x = right - frame.measure_text(&text, font_size).0;
            frame.draw_text_styled(&text, text_x, baseline, font_size, colors::label_dim(), false, false);
            right = text_x - self.inset;
        }

        let mut x_cursor = x;
        if let Some(icon) = enemy.discipline_icon.as_deref().and_then(get_discipline_icon) {
            let size = self.name_height - 2.0;
            frame.draw_image(&icon.rgba, icon.width, icon.height, x_cursor, y + 1.0, size, size);
            x_cursor += size + self.inset * 0.7;
        }
        let color = if enemy.is_dead {
            colors::label_dim()
        } else {
            frame.text_color()
        };
        let name = frame.truncate_to_width(&enemy.name, (right - x_cursor).max(0.0), font_size, false);
        frame.draw_text_styled(&name, x_cursor, baseline, font_size, color, false, false);
    }

    fn draw_target(&self, frame: &mut OverlayFrame, enemy: &EnemyFrame, x: f32, baseline: f32) {
        let (target, color) = match enemy.target_name.as_deref() {
            _ if enemy.is_dead => return,
            _ if enemy.targeting_you => ("YOU", colors::targeting_you_red()),
            Some(name) => (name, colors::label_dim()),
            None => return,
        };
        let font_size = self.name_font_size * 0.85;
        let bold = enemy.targeting_you;
        let max_width = self.width - self.inset * 2.0;
        let text = frame.truncate_to_width(&format!("→ {target}"), max_width, font_size, bold);
        frame.draw_text_styled(&text, x, baseline, font_size, color, bold, false);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for EnemyFramesOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::EnemyFrames(new_data) = data {
            let changed = new_data != self.data;
            self.data = new_data;
            changed
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::EnemyFrames(cfg, class_colors, european) = config {
            self.config = cfg;
            self.class_colors = class_colors;
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        EnemyFramesOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
