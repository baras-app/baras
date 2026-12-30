mod data;
mod samples;

use baras_types::{EFFECTS_ICON_SIZE, EffectsConfig, EffectsLayout};

pub use data::{EffectEntry, EffectsData};
use samples::sample_effects;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, visible_time};
use crate::widgets::{
    Align, IconBarRow, IconBorder, IconCorner, IconText, IconTile, ListLayout, ProgressBar, TextLine, TextLook, colors,
    draw_beside_icon, stacked_height, tile_icon,
};

const SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 10.0;
/// Icon-layout fonts track the configured icon size so countdown/stack text
/// stays proportional; at the default 32px icon this equals BASE_FONT_SIZE.
const ICON_FONT_RATIO: f32 = BASE_FONT_SIZE / 32.0;
const BASE_BAR_FONT_SIZE: f32 = 17.0;
/// Name and source/target text under the icons, relative to the font size
const NAME_BELOW_SCALE: f32 = 0.85;
const LABEL_BELOW_SCALE: f32 = 0.75;
const BELOW_GAP: f32 = 2.0;

const INACTIVE_FILL: [u8; 4] = [90, 90, 90, 200];
const INACTIVE_BORDER: [u8; 4] = [160, 160, 160, 160];

pub struct EffectsOverlay {
    frame: OverlayFrame,
    config: EffectsConfig,
    data: EffectsData,
    last_rendered: Vec<(u64, u8, bool, bool, u32, Option<u32>)>,
    title: String,
    european_number_format: bool,
}

impl EffectsOverlay {
    pub fn new(window_config: OverlayConfig, config: EffectsConfig, title: &str) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label(title);

        Ok(Self {
            frame,
            config,
            data: EffectsData::default(),
            last_rendered: Vec::new(),
            title: title.to_string(),
            european_number_format: false,
        })
    }

    pub(crate) fn set_config(&mut self, config: EffectsConfig) {
        self.config = config;
        // Force re-render — a layout/config change invalidates the dirty-check state
        self.last_rendered.clear();
    }

    pub fn set_data(&mut self, data: EffectsData) {
        self.data = data;
    }

    pub fn render(&mut self) {
        let in_move_mode = self.frame.is_in_move_mode();
        if in_move_mode {
            self.last_rendered.clear();
        }
        let live = std::mem::take(&mut self.data.effects);
        if in_move_mode {
            self.render_layout(&sample_effects(self.capacity()));
        } else {
            self.render_layout(&live);
        }
        self.data.effects = live;
        if in_move_mode {
            // So the first locked render repaints too
            self.last_rendered.clear();
        }
    }

    fn font_size(&self) -> f32 {
        let base = match self.config.layout {
            EffectsLayout::Bar => BASE_BAR_FONT_SIZE,
            EffectsLayout::Horizontal | EffectsLayout::Vertical => EFFECTS_ICON_SIZE * ICON_FONT_RATIO,
        };
        self.frame.font_size(base)
    }

    fn icon_size(&self) -> f32 {
        self.frame.scaled(EFFECTS_ICON_SIZE)
    }

    /// Height of one entry; every entry of the horizontal layout shares one row
    fn row_height(&self, effects: &[EffectEntry]) -> f32 {
        match self.config.layout {
            EffectsLayout::Horizontal => self.icon_size() + self.below_icon_height(effects),
            EffectsLayout::Vertical => self.icon_size(),
            EffectsLayout::Bar => IconBarRow::height_around(self.icon_size(), self.frame.scale_factor()),
        }
    }

    fn below_icon_height(&self, effects: &[EffectEntry]) -> f32 {
        let font_size = self.font_size();
        let visible = effects.iter().take(self.capacity());
        let mut height = 0.0;
        if self.config.show_effect_names {
            height += font_size * NAME_BELOW_SCALE + BELOW_GAP;
        }
        let entity_lines = visible.map(|e| e.entity_lines().count()).max().unwrap_or(0);
        height + entity_lines as f32 * (font_size * LABEL_BELOW_SCALE + BELOW_GAP)
    }

    /// How far the text under an icon may reach past it on each side, into the gap to the next one
    fn text_overhang(&self) -> f32 {
        (self.config.icon_spacing - SPACING).max(SPACING) / 2.0
    }

    /// Kept free left and right of the icons, so the outer texts are not cut
    fn side_room(&self) -> f32 {
        self.text_overhang() - SPACING / 2.0
    }

    fn layout<'a>(&self, title: &'a str) -> ListLayout<'a> {
        ListLayout {
            title: self.config.show_header.then_some(title),
            title_font_size: self.font_size() * 1.4,
            title_spacing: SPACING,
            title_row: None,
            stack_from_bottom: self.config.stack_from_bottom,
            keep_last_row: false,
        }
    }

    /// Between two entries
    fn spacing(&self) -> f32 {
        match self.config.layout {
            EffectsLayout::Horizontal | EffectsLayout::Vertical => self.config.icon_spacing,
            EffectsLayout::Bar => self.frame.bar_gap(),
        }
    }

    fn capacity(&self) -> usize {
        let (available, size) = match self.config.layout {
            EffectsLayout::Horizontal => {
                let width = self.frame.content_width() - self.side_room() * 2.0;
                (width, self.icon_size())
            }
            EffectsLayout::Vertical | EffectsLayout::Bar => {
                let height = self.layout(&self.title).available_height(&self.frame);
                (height, self.row_height(&[]))
            }
        };
        rows_that_fit(available, size, self.spacing(), usize::MAX)
    }

    fn render_layout(&mut self, effects: &[EffectEntry]) {
        let capacity = self.capacity();
        let visible = effects.iter().take(capacity);
        let moving_pixels = match self.config.layout {
            EffectsLayout::Bar => self.frame.content_width(),
            _ => self.icon_size(),
        };
        let state: Vec<_> = visible
            .map(|e| {
                let remaining = visible_time(e.remaining_secs, e.total_secs, moving_pixels);
                let max = e.max_remaining_secs.map(|secs| secs.ceil() as u32);
                (e.effect_id, e.stacks, e.inactive, e.stack_priority, remaining, max)
            })
            .collect();
        if state == self.last_rendered && !state.is_empty() {
            return;
        }

        let layout = self.config.layout;
        let row_height = self.row_height(effects);
        let rows = match layout {
            EffectsLayout::Horizontal => state.len().min(1),
            EffectsLayout::Vertical | EffectsLayout::Bar => state.len(),
        };
        self.last_rendered = state;

        let spacing = self.spacing();
        let rows_height = stacked_height(rows, row_height, spacing);
        let mut y_cursor = self.layout(&self.title).begin(&mut self.frame, rows_height);
        let mut x_cursor = self.frame.edge_margin();
        if layout == EffectsLayout::Horizontal {
            x_cursor += self.side_room();
        }
        let icon_size = self.icon_size();
        for effect in effects.iter().take(capacity) {
            match layout {
                EffectsLayout::Horizontal => {
                    self.draw_icon(effect, x_cursor, y_cursor, icon_size);
                    self.draw_text_below(effect, x_cursor, y_cursor + icon_size, icon_size);
                    x_cursor += icon_size + spacing;
                }
                EffectsLayout::Vertical => {
                    self.draw_icon(effect, x_cursor, y_cursor, icon_size);
                    self.draw_text_beside(effect, x_cursor + icon_size, y_cursor + icon_size / 2.0);
                    y_cursor += row_height + spacing;
                }
                EffectsLayout::Bar => {
                    self.draw_bar(effect, y_cursor, row_height);
                    y_cursor += row_height + spacing;
                }
            }
        }
        self.frame.end_frame();
    }

    fn time_text(&self, effect: &EffectEntry) -> Option<String> {
        (self.config.show_countdown && effect.show_countdown && effect.total_secs > 0.0)
            .then(|| effect.format_time(self.european_number_format))
    }

    fn draw_icon(&mut self, effect: &EffectEntry, x: f32, y: f32, icon_size: f32) {
        let font_size = self.font_size();
        let stacks_first = (self.config.stack_priority || effect.stack_priority) && effect.stacks >= 1;

        let time = self.time_text(effect);
        let stacks_scale = match (stacks_first, &time) {
            (true, None) => 1.9,
            (true, Some(_)) => 1.6,
            (false, _) => 0.9,
        };
        let time = time.as_deref().map(|text| IconText {
            text,
            font_size: if stacks_first { font_size * 0.9 } else { font_size },
            color: colors::countdown(effect.remaining_secs),
        });
        let stacks = effect.stacks.to_string();
        let stacks = (effect.stacks >= 1).then_some(IconText {
            text: &stacks,
            font_size: font_size * stacks_scale,
            color: colors::white(),
        });
        let max = effect.max_text();
        let max = max.as_ref().map(|(text, color)| IconText {
            text,
            font_size: font_size * 0.75,
            color: *color,
        });

        let (center, second) = if stacks_first { (stacks, time) } else { (time, stacks) };
        let badges: Vec<_> = [(IconCorner::TopLeft, max), (IconCorner::BottomRight, second)]
            .into_iter()
            .filter_map(|(corner, text)| Some((corner, text?)))
            .collect();

        let tile = IconTile {
            icon: tile_icon(effect.icon_ability_id, &effect.icon, effect.show_icon),
            gray: effect.inactive,
            color: color_from_rgba(if effect.inactive { INACTIVE_FILL } else { effect.color }),
            dimmed: 1.0 - effect.progress(),
            border: if effect.inactive {
                IconBorder::Color(color_from_rgba(INACTIVE_BORDER))
            } else {
                IconBorder::Auto
            },
            center,
            badges: &badges,
        };
        tile.render(&mut self.frame, x, y, icon_size);
    }

    fn draw_text_below(&mut self, effect: &EffectEntry, x: f32, y: f32, icon_size: f32) {
        let font_size = self.font_size();
        let text_color = self.frame.text_color();
        let name = self.config.show_effect_names.then(|| effect.name.clone());
        let name = name.map(|name| (name, font_size * NAME_BELOW_SCALE));
        let entities = effect.entity_lines().map(|line| (line, font_size * LABEL_BELOW_SCALE));

        let mut y_cursor = y;
        for (text, font_size) in name.into_iter().chain(entities) {
            y_cursor += font_size + BELOW_GAP;
            TextLine::new(&text, font_size, text_color, TextLook::Heavy)
                .with_align(Align::Center)
                .with_max_width(icon_size + self.text_overhang() * 2.0)
                .draw(&mut self.frame, x + icon_size / 2.0, y_cursor);
        }
    }

    fn draw_text_beside(&mut self, effect: &EffectEntry, icon_right: f32, middle: f32) {
        let font_size = self.font_size();
        let line = |text, font_size| TextLine::new(text, font_size, self.frame.text_color(), TextLook::Heavy);
        let label = effect
            .entity_lines()
            .reduce(|source, target| format!("{source}  {target}"));
        let name = self
            .config
            .show_effect_names
            .then(|| line(effect.name.as_str(), font_size));
        let label = label.as_deref().map(|label| line(label, font_size * 0.8));
        let lines: Vec<_> = name.into_iter().chain(label).collect();
        let x = icon_right + self.frame.edge_margin();
        let row_height = self.icon_size();
        draw_beside_icon(&mut self.frame, x, middle, row_height, &lines);
    }

    fn draw_bar(&mut self, effect: &EffectEntry, y: f32, bar_height: f32) {
        let row = IconBarRow::new(&self.frame, bar_height, self.font_size());
        let icon = tile_icon(effect.icon_ability_id, &effect.icon, effect.show_icon);
        let has_icon = icon.is_some();

        // With an icon the stack count is drawn inside it, else prefixed to the label.
        // The name always shows when there's no icon to identify the effect.
        let mut label = String::new();
        if effect.stacks > 0 && !has_icon && !effect.stack_in_text {
            label.push_str(&format!("{}x ", effect.stacks));
        }
        if self.config.show_effect_names || !has_icon {
            label.push_str(if effect.display_text.is_empty() {
                &effect.name
            } else {
                &effect.display_text
            });
        }

        let (bar_color, progress) = if effect.inactive {
            (color_from_rgba(INACTIVE_FILL), 0.0)
        } else {
            (color_from_rgba(effect.color), effect.progress())
        };
        let mut bar =
            ProgressBar::for_list(&self.frame, label, progress, bar_color).with_sub_label(effect.entity_label());
        if let Some(time) = self.time_text(effect) {
            bar = bar.with_right_text(time);
            if let Some((max, color)) = effect.max_text() {
                bar = bar.with_right_note(format!("max {max}"), color);
            }
        }

        row.render(&mut self.frame, y, icon, effect.inactive, &bar);
        if has_icon && effect.stacks >= 1 {
            row.draw_icon_badge(&mut self.frame, y, &effect.stacks.to_string());
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for EffectsOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        match data {
            OverlayData::EffectsA(effects_data)
            | OverlayData::EffectsB(effects_data)
            | OverlayData::EffectsC(effects_data) => {
                let was_empty = self.data.effects.is_empty();
                let is_empty = effects_data.effects.is_empty();
                self.set_data(effects_data);
                !(was_empty && is_empty)
            }
            _ => false,
        }
    }

    fn invalidate(&mut self) {
        self.last_rendered.clear();
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        match config {
            OverlayConfigUpdate::EffectsA(cfg, european)
            | OverlayConfigUpdate::EffectsB(cfg, european)
            | OverlayConfigUpdate::EffectsC(cfg, european) => {
                self.set_config(cfg);
                self.european_number_format = european;
            }
            _ => {}
        }
    }

    fn render(&mut self) {
        EffectsOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
