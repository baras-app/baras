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
use crate::utils::{clamp_font_scale, color_from_rgba};
use crate::widgets::{Footer, Header, PlayerBar, PlayerBars, colors, stacked_height};

/// Base layout values (at 100% scale)
const BASE_BAR_HEIGHT: f32 = 20.0;
const BASE_BAR_SPACING: f32 = 4.0;
const MIN_BAR_HEIGHT_ABSOLUTE: f32 = 16.0; // Absolute minimum bar height (not scaled)
const DIVIDER_THICKNESS: f32 = 2.0;
const MIN_BAR_SPACING_ABSOLUTE: f32 = 2.0; // Absolute minimum spacing (not scaled)
const BASE_FONT_SIZE: f32 = 14.0;

/// Heights and font sizes at one scale, before bars are compressed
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
    scaling_factor: f32,
    icon_mode: ClassIconMode,
    /// Global font scale for metric bar text (0.3 - 3.0)
    font_scale: f32,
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
        scaling_factor: f32,
        icon_mode: ClassIconMode,
        font_scale: f32,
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
            scaling_factor: scaling_factor.clamp(0.3, 2.0),
            icon_mode,
            font_scale: clamp_font_scale(font_scale),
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

    /// Update scaling factor (clamped to 0.3-2.0)
    pub fn set_scaling_factor(&mut self, factor: f32) {
        self.scaling_factor = factor.clamp(0.3, 2.0);
    }

    /// Update icon display mode
    pub fn set_icon_mode(&mut self, mode: ClassIconMode) {
        self.icon_mode = mode;
    }

    /// Update font scale (clamped to 0.3-3.0, same as construction)
    pub fn set_font_scale(&mut self, scale: f32) {
        self.font_scale = clamp_font_scale(scale);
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

    /// The title ignores the font scale and the bar size setting
    fn sizes(&self, scale: f32) -> Sizes {
        let spacing = BASE_BAR_SPACING * scale;
        let title_font_size = BASE_FONT_SIZE * scale;
        let font_size = BASE_FONT_SIZE * self.font_scale * scale;
        let footer_height = if self.appearance.show_footer {
            2.0 + spacing + font_size + 6.0 * scale
        } else {
            0.0
        };
        Sizes {
            title_font_size,
            title_height: Header::space(self.appearance.show_header, title_font_size, spacing, scale),
            font_size,
            bar_height: BASE_BAR_HEIGHT * self.scaling_factor * scale,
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

    /// How far the whole layout (title, bars, footer) must shrink to fit the
    /// window at the user's scale; 1.0 when it already fits. Stops where bars
    /// would drop under their minimum height, leaving the rest to bar compression.
    fn fit_to_window(&self, count: usize, divided: bool) -> f32 {
        let scale = self.frame.scale_factor();
        if count == 0 || scale <= 0.0 {
            return 1.0;
        }
        // Every term is linear in the scale
        let total = |scale: f32| {
            let sizes = self.sizes(scale);
            let divider = if divided { sizes.divider_height } else { 0.0 };
            let bars = stacked_height(count, sizes.bar_height, self.bar_gap()) + divider;
            self.frame.edge_margin() * 2.0 + sizes.title_height + bars + sizes.footer_height
        };
        let height = self.frame.height() as f32;
        if total(scale) <= height {
            return 1.0;
        }
        let flat = total(0.0);
        let per_scale = total(1.0) - flat;
        let min_scale = MIN_BAR_HEIGHT_ABSOLUTE / self.sizes(1.0).bar_height;
        let fitted = ((height - flat) / per_scale).max(min_scale);
        (fitted / scale).min(1.0)
    }

    /// Height the window leaves for bars; the footer's place is always kept, so
    /// bars don't shift when it appears
    fn available_height(&self, sizes: &Sizes) -> f32 {
        self.frame.height() as f32 - self.frame.edge_margin() * 2.0 - sizes.title_height - sizes.footer_height
    }

    /// Rows that fit the window at the un-shrunk row size, capped by `max_entries`
    fn sample_count(&self) -> usize {
        let sizes = self.sizes(self.frame.scale_factor());
        let max_entries = self.appearance.max_entries as usize;
        rows_that_fit(
            self.available_height(&sizes),
            sizes.bar_height,
            self.bar_gap(),
            max_entries,
        )
    }

    fn is_shown(&self, entry: &MetricEntry) -> bool {
        self.show_empty_bars || entry.value != 0
    }

    /// The `max_entries` highest values in their original order: entries are
    /// sorted friendly then enemy, so just taking the first ones would let
    /// friendlies fill the list before any enemy appears
    fn visible<'a>(&self, entries: &'a [MetricEntry]) -> Vec<&'a MetricEntry> {
        let max_entries = self.appearance.max_entries as usize;
        let mut visible: Vec<usize> = (0..entries.len()).filter(|&i| self.is_shown(&entries[i])).collect();
        if visible.len() > max_entries {
            visible.select_nth_unstable_by_key(max_entries - 1, |&i| std::cmp::Reverse(entries[i].value));
            if self.appearance.always_show_self
                && let Some(&own) = visible[max_entries..].iter().find(|&&i| entries[i].is_local)
            {
                visible[max_entries - 1] = own;
            }
            visible.truncate(max_entries);
            visible.sort_unstable();
        }
        visible.into_iter().map(|i| &entries[i]).collect()
    }

    /// Render the metric; in move mode with nothing live to show, samples stand in
    pub fn render(&mut self) {
        self.frame.set_fit(1.0);
        let live = std::mem::take(&mut self.entries);
        if self.frame.is_in_move_mode() && !live.iter().any(|e| self.is_shown(e)) {
            self.render_layout(&sample_metrics(self.sample_count()));
        } else {
            self.render_layout(&live);
        }
        self.entries = live;
    }

    fn render_layout(&mut self, entries: &[MetricEntry]) {
        let visible = self.visible(entries);
        let count = visible.len();
        // Friendly players come first, so one line separates the factions
        let divider_before = visible.iter().position(|e| e.is_enemy).filter(|&i| i > 0);
        self.frame.set_fit(self.fit_to_window(count, divider_before.is_some()));

        let scale = self.frame.scale_factor();
        let sizes = self.sizes(scale);
        let available = self.available_height(&sizes);
        let divider_height = divider_before.map_or(0.0, |_| sizes.divider_height);

        // Bars and gaps compress together when they still don't fit
        let (mut bar_height, mut bar_gap) = (sizes.bar_height, self.bar_gap());
        let mut font_size = sizes.font_size - 2.0 * scale;
        let ideal = stacked_height(count, bar_height, bar_gap);
        if count > 0 && ideal + divider_height > available {
            let compression = (available - divider_height).max(0.0) / ideal;
            // An absolute minimum, to handle extreme aspect ratios
            bar_height = (bar_height * compression).max(MIN_BAR_HEIGHT_ABSOLUTE);
            // Never widen a gap under compression (0 stays connected)
            bar_gap = (bar_gap * compression).max(bar_gap.min(MIN_BAR_SPACING_ABSOLUTE));
            if bar_height < sizes.bar_height {
                font_size = (font_size * bar_height / sizes.bar_height).max(10.0);
            }
        }
        let bars_height = stacked_height(count, bar_height, bar_gap) + divider_height;

        // A total of nothing is noise: the footer waits for data
        let has_data = visible.iter().any(|e| e.value != 0 || e.total_value != 0);
        let show_footer = self.appearance.show_footer && has_data;
        let footer_height = if show_footer { sizes.footer_height } else { 0.0 };

        let padding = self.frame.edge_margin();
        let width = self.frame.content_width();
        let content_height = match sizes.title_height + bars_height + footer_height {
            0.0 => 0.0,
            height => height + padding * 2.0,
        };
        let content_y = if self.stack_from_bottom {
            available - bars_height
        } else {
            0.0
        };
        self.frame
            .begin_content(self.dynamic_background, content_y, content_height);

        let text_color = self.frame.text_color();
        let mut y_cursor = content_y + padding;
        if self.appearance.show_header {
            Header::new(&self.title).with_color(text_color).render(
                &mut self.frame,
                padding,
                y_cursor,
                width,
                sizes.title_font_size,
                sizes.spacing,
            );
        }
        y_cursor += sizes.title_height;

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
                let line_y = y_cursor + sizes.spacing;
                let color = colors::separator_line();
                self.frame.fill_rect(padding, line_y, width, DIVIDER_THICKNESS, color);
                y_cursor += divider_height;
            }

            let value = |var| entry_value(var, entry, rate_sum, eu);
            let column =
                |segments: &[Segment]| (!segments.is_empty()).then(|| metric_template::render(segments, value));
            let player = PlayerBar {
                name: &entry.name,
                rank: None,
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
            scale,
            show_icons,
            font_scale,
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
            self.set_scaling_factor(scale);
            self.set_icon_mode(show_icons);
            self.set_font_scale(font_scale);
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
