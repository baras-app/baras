//! DPS/HPS Meter Overlay
//!
//! Displays a ranked list of players with their damage/healing output.

mod data;
mod samples;
mod values;

use baras_core::context::OverlayAppearanceConfig;
use baras_types::metric_template::{self, MetricTemplate, Segment};
use baras_types::{ClassColorConfig, ClassIconMode, MAX_BAR_GAP, MAX_BAR_RADIUS};
use std::borrow::Cow;
use tiny_skia::Color;

pub use data::{MetricData, MetricEntry};
use samples::sample_metrics;
use values::{entry_value, footer_value};

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{
    DIVIDER_THICKNESS, Footer, Header, ListLayout, PlayerBar, PlayerBars, colors, draw_divider, stacked_height,
};

/// Base layout values (at 100% scale)
const BASE_BAR_HEIGHT: f32 = 20.0;
const BASE_BAR_SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 14.0;

/// Heights and font sizes at one scale
struct Sizes {
    title_font_size: f32,
    title_height: f32,
    font_size: f32,
    bar_height: f32,
    /// Around the separators of title, footer and factions, whatever the bar gap
    spacing: f32,
    /// Line between friendly and enemy players
    divider_height: f32,
    footer_height: f32,
}

/// A specialized DPS/HPS metric overlay
pub struct MetricOverlay {
    frame: OverlayFrame,
    entries: Vec<MetricEntry>,
    title: String,
    appearance: OverlayAppearanceConfig,
    /// `appearance.template`, parsed
    template: MetricTemplate,
    show_empty_bars: bool,
    stack_from_bottom: bool,
    icon_mode: ClassIconMode,
    /// Global gradient darkening intensity for metric bars (0.0 - 1.0)
    gradient_intensity: f32,
    /// Global dynamic background setting for metrics
    dynamic_background: bool,
    /// Show gray background bar behind each player's fill bar
    show_background_bar: bool,
    /// Use European number formatting (swap `.` and `,`)
    european_number_format: bool,
    /// Color bars by class archetype color when true
    use_class_color: bool,
    /// Per-archetype color palette
    class_colors: ClassColorConfig,
    /// Suppress totals column (data-driven: set during warzones)
    hide_totals: bool,
    /// Compact signature of last rendered entries (detects no-op updates).
    /// (value, total_value) per entry is enough — names/order only change on
    /// join/leave/sort which also shifts the numeric signature.
    last_sig: Vec<(i64, i64)>,
}

impl MetricOverlay {
    /// Create a new metric overlay
    pub fn new(
        config: OverlayConfig,
        title: &str,
        appearance: OverlayAppearanceConfig,
        show_empty_bars: bool,
        stack_from_bottom: bool,
        icon_mode: ClassIconMode,
        dynamic_background: bool,
        show_background_bar: bool,
        gradient_intensity: f32,
    ) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(config)?;
        frame.set_label(title);

        Ok(Self {
            frame,
            entries: Vec::new(),
            title: title.to_string(),
            template: MetricTemplate::parse(&appearance.template),
            appearance,
            show_empty_bars,
            stack_from_bottom,
            icon_mode,
            gradient_intensity: gradient_intensity.clamp(0.0, 1.0),
            dynamic_background,
            show_background_bar,
            european_number_format: false,
            use_class_color: false,
            class_colors: ClassColorConfig::default(),
            hide_totals: false,
            last_sig: Vec::new(),
        })
    }

    /// Update appearance config
    pub fn set_appearance(&mut self, appearance: OverlayAppearanceConfig) {
        self.template = MetricTemplate::parse(&appearance.template);
        self.appearance = appearance;
    }

    /// Update show empty bars setting
    pub fn set_show_empty_bars(&mut self, show: bool) {
        self.show_empty_bars = show;
    }

    /// Update stack from bottom setting
    pub fn set_stack_from_bottom(&mut self, stack: bool) {
        self.stack_from_bottom = stack;
    }

    /// Update icon display mode
    pub fn set_icon_mode(&mut self, mode: ClassIconMode) {
        self.icon_mode = mode;
    }

    /// Update gradient darkening intensity (clamped to 0.0-1.0)
    pub fn set_gradient_intensity(&mut self, intensity: f32) {
        self.gradient_intensity = intensity.clamp(0.0, 1.0);
    }

    /// Update dynamic background setting
    pub fn set_dynamic_background(&mut self, dynamic: bool) {
        self.dynamic_background = dynamic;
    }

    /// Update show background bar setting
    pub fn set_show_background_bar(&mut self, show: bool) {
        self.show_background_bar = show;
    }

    /// Update the metric entries
    pub fn set_entries(&mut self, entries: Vec<MetricEntry>) {
        self.entries = entries;
    }

    /// Set the title
    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_string();
    }

    /// The title ignores the font scale
    fn sizes(&self, scale: f32) -> Sizes {
        let spacing = BASE_BAR_SPACING * scale;
        let title_font_size = BASE_FONT_SIZE * scale;
        let font_size = BASE_FONT_SIZE * self.frame.font_scale() * scale;
        let footer_height = if self.appearance.show_footer {
            2.0 + spacing + font_size + 6.0 * scale
        } else {
            0.0
        };
        Sizes {
            title_font_size,
            title_height: Header::space(self.appearance.show_header, title_font_size, spacing, scale),
            font_size,
            bar_height: BASE_BAR_HEIGHT * scale,
            spacing,
            divider_height: spacing * 2.0 + DIVIDER_THICKNESS,
            footer_height,
        }
    }

    /// Gap between bars in flat pixels: never scaled, so growing the overlay
    /// spends the window on bars rather than whitespace. 0 = connected
    fn bar_gap(&self) -> f32 {
        self.appearance.bar_gap.unwrap_or(4.0).clamp(0.0, MAX_BAR_GAP)
    }

    /// Height the window leaves for bars; the footer's place is always kept, so
    /// bars don't shift when it appears
    fn available_height(&self, sizes: &Sizes) -> f32 {
        self.frame.height() as f32 - self.frame.edge_margin() * 2.0 - sizes.title_height - sizes.footer_height
    }

    /// Rows that fit the window, capped by `max_entries`; `divided` leaves
    /// room for the line between factions
    fn capacity(&self, sizes: &Sizes, divided: bool) -> usize {
        let divider = if divided { sizes.divider_height } else { 0.0 };
        rows_that_fit(
            self.available_height(sizes) - divider,
            sizes.bar_height,
            self.bar_gap(),
            self.appearance.max_entries as usize,
        )
    }

    fn is_shown(&self, entry: &MetricEntry) -> bool {
        self.show_empty_bars || entry.value != 0
    }

    /// The rows the window has room for; see `select_rows`
    fn visible<'a>(&self, entries: &'a [MetricEntry], sizes: &Sizes) -> Vec<&'a MetricEntry> {
        let select = |divided| {
            select_rows(
                entries,
                self.capacity(sizes, divided),
                self.appearance.always_show_self,
                |e| self.is_shown(e),
            )
        };
        let mut rows = select(false);
        // Both factions shown: the divider takes room too
        if rows.iter().any(|&i| entries[i].is_enemy) && rows.iter().any(|&i| !entries[i].is_enemy) {
            rows = select(true);
        }
        rows.into_iter().map(|i| &entries[i]).collect()
    }

    /// Render the metric; in move mode with nothing live to show, samples stand in
    pub fn render(&mut self) {
        let live = std::mem::take(&mut self.entries);
        if self.frame.is_in_move_mode() && !live.iter().any(|e| self.is_shown(e)) {
            let sizes = self.sizes(self.frame.scale_factor());
            self.render_layout(&sample_metrics(self.capacity(&sizes, false)));
        } else {
            self.render_layout(&live);
        }
        self.entries = live;
    }

    fn render_layout(&mut self, entries: &[MetricEntry]) {
        let scale = self.frame.scale_factor();
        let sizes = self.sizes(scale);
        let visible = self.visible(entries, &sizes);
        let count = visible.len();
        // Friendly players come first, so one line separates the factions
        let divider_before = visible.iter().position(|e| e.is_enemy).filter(|&i| i > 0);
        let divider_height = divider_before.map_or(0.0, |_| sizes.divider_height);

        let (bar_height, bar_gap) = (sizes.bar_height, self.bar_gap());
        let font_size = sizes.font_size - 2.0 * scale;
        let bars_height = stacked_height(count, bar_height, bar_gap) + divider_height;

        // A total of nothing is noise: the footer waits for data
        let has_data = visible.iter().any(|e| e.value != 0 || e.total_value != 0);
        let show_footer = self.appearance.show_footer && has_data;
        let layout = ListLayout {
            title: self.appearance.show_header.then_some(self.title.as_str()),
            title_font_size: sizes.title_font_size,
            title_spacing: sizes.spacing,
            stack_from_bottom: self.stack_from_bottom,
            keep_last_row: false,
            dynamic_background: self.dynamic_background,
        };
        // From the bottom the footer's place is kept, so bars don't shift when it appears
        let below_bars = if show_footer || (self.stack_from_bottom && count > 0) {
            sizes.footer_height
        } else {
            0.0
        };
        let mut y_cursor = layout.begin(&mut self.frame, bars_height + below_bars);

        let padding = self.frame.edge_margin();
        let width = self.frame.content_width();
        let text_color = self.frame.text_color();

        // Columns showing totals are suppressed during warzones
        let template = if self.hide_totals {
            Cow::Owned(self.template.clone().without_totals())
        } else {
            Cow::Borrowed(&self.template)
        };
        let eu = self.european_number_format;
        // Group sums cover every friendly player, shown or cut by `max_entries`
        // (enemy rows would inflate the group total in PvP)
        let friendly = || entries.iter().filter(|e| !e.is_enemy);
        let rate_sum: i64 = friendly().map(|e| e.value).sum();
        let max_value = visible.iter().map(|e| e.value).fold(1, i64::max);
        // The local player's real place, when rows above them are cut
        let pinned_rank = visible.iter().find(|e| e.is_local).and_then(|own| {
            let rank = 1 + entries
                .iter()
                .filter(|e| self.is_shown(e) && e.value > own.value)
                .count();
            (rank > count).then_some(rank)
        });

        let mut bars = PlayerBars {
            x: padding,
            width,
            height: bar_height,
            radius: self.appearance.bar_radius.unwrap_or(4.0).clamp(0.0, MAX_BAR_RADIUS) * scale,
            font_size,
            icon_mode: self.icon_mode,
            show_background: self.show_background_bar,
            gradient: self.appearance.bar_gradient,
            gradient_intensity: self.gradient_intensity,
            role_counts: [0; 4],
        };
        for (i, entry) in visible.iter().enumerate() {
            if divider_before == Some(i) {
                draw_divider(&mut self.frame, padding, y_cursor + sizes.spacing, width);
                y_cursor += divider_height;
            }

            let value = |var| entry_value(var, entry, rate_sum, eu);
            let column =
                |segments: &[Segment]| (!segments.is_empty()).then(|| metric_template::render(segments, value));
            let player = PlayerBar {
                name: &entry.name,
                rank: pinned_rank.filter(|_| entry.is_local),
                role: entry.role,
                class_icon: entry.class_icon.as_deref(),
                discipline_icon: entry.discipline_icon.as_deref(),
                is_local: entry.is_local,
                progress: (entry.value as f64 / max_value as f64) as f32,
                color: self.bar_color(entry),
                split: entry
                    .split_value
                    .filter(|_| entry.value > 0)
                    .map(|split| (split as f32 / entry.value as f32, entry.split_color)),
                center_text: column(&template.center),
                right_text: column(&template.right),
            };
            bars.draw(&mut self.frame, y_cursor, &player);
            y_cursor += bar_height + bar_gap;
        }

        if show_footer {
            let value = |var| footer_value(var, friendly(), eu);
            let mut footer = Footer::new(metric_template::render(&template.right, value)).with_color(text_color);
            if !template.center.is_empty() {
                footer = footer.with_secondary(metric_template::render(&template.center, value));
            }
            footer.render(&mut self.frame, padding, y_cursor, width, font_size);
        }
        self.frame.end_frame();
    }

    /// Class color, then the entry's own color, then the configured one
    fn bar_color(&self, entry: &MetricEntry) -> Color {
        let configured = color_from_rgba(self.appearance.bar_color);
        if self.use_class_color {
            let class_name = entry.class_name.as_deref();
            class_name
                .and_then(|name| self.class_colors.for_class_name(name))
                .map_or(configured, color_from_rgba)
        } else if entry.color != colors::dps_bar_fill() {
            entry.color
        } else {
            configured
        }
    }
}

/// The `capacity` highest shown values, in their original order: entries are
/// sorted friendly then enemy, so just taking the first ones would let
/// friendlies fill the list before any enemy appears. With `always_show_self`
/// the local player takes the lowest row when outside
fn select_rows(
    entries: &[MetricEntry],
    capacity: usize,
    always_show_self: bool,
    is_shown: impl Fn(&MetricEntry) -> bool,
) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..entries.len()).filter(|&i| is_shown(&entries[i])).collect();
    if capacity > 0 && rows.len() > capacity {
        rows.select_nth_unstable_by_key(capacity - 1, |&i| std::cmp::Reverse(entries[i].value));
        if always_show_self && let Some(&own) = rows[capacity..].iter().find(|&&i| entries[i].is_local) {
            rows[capacity - 1] = own;
        }
        rows.truncate(capacity);
        rows.sort_unstable();
    }
    rows
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for MetricOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Metrics(data) = data {
            // Skip render when numeric state is unchanged (service may emit
            // DataUpdated more often than values actually tick).
            let changed = data.hide_totals != self.hide_totals
                || data.entries.len() != self.last_sig.len()
                || data
                    .entries
                    .iter()
                    .zip(self.last_sig.iter())
                    .any(|(e, sig)| e.value != sig.0 || e.total_value != sig.1);
            if changed {
                self.last_sig.clear();
                self.last_sig
                    .extend(data.entries.iter().map(|e| (e.value, e.total_value)));
            }
            self.hide_totals = data.hide_totals;
            self.set_entries(data.entries);
            changed
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Metric(
            appearance,
            show_empty,
            stack_bottom,
            show_icons,
            dynamic_bg,
            european,
            show_bg_bar,
            class_colors,
            gradient_intensity,
        ) = config
        {
            self.use_class_color = appearance.use_class_color;
            self.set_appearance(appearance);
            self.set_show_empty_bars(show_empty);
            self.set_stack_from_bottom(stack_bottom);
            self.set_icon_mode(show_icons);
            self.set_dynamic_background(dynamic_bg);
            self.european_number_format = european;
            self.set_show_background_bar(show_bg_bar);
            self.class_colors = class_colors;
            self.set_gradient_intensity(gradient_intensity);
        }
    }

    fn render(&mut self) {
        MetricOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `count` players with values `count..=1`, one of them the local player
    fn sample_entries(count: usize, local_index: usize) -> Vec<MetricEntry> {
        (0..count)
            .map(|i| {
                let mut entry = MetricEntry::new(format!("P{i}"), (count - i) as i64, count as i64);
                entry.is_local = i == local_index;
                entry
            })
            .collect()
    }

    #[test]
    fn rows_past_the_window_drop_lowest_but_keep_self() {
        let entries = sample_entries(16, 11);
        assert_eq!(select_rows(&entries, 8, true, |_| true), vec![0, 1, 2, 3, 4, 5, 6, 11]);
        assert_eq!(select_rows(&entries, 8, false, |_| true), (0..8).collect::<Vec<_>>());
        assert_eq!(select_rows(&entries, 20, true, |_| true).len(), 16);
    }
}
