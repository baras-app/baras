//! `[−] label [+]` controls drawn by `OverlayFrame` in move mode

use crate::frame::OverlayFrame;
use tiny_skia::Color;

/// Gap between the window edge and the panel
const PANEL_INSET: f32 = 4.0;
/// Gap between the panel edge and the buttons
const PANEL_PAD: f32 = 4.0;
const PANEL_RADIUS: f32 = 5.0;
const INSET: f32 = PANEL_INSET + PANEL_PAD;
const BUTTON: f32 = 18.0;
const GAP: f32 = 4.0;
const ROW_GAP: f32 = 4.0;
const FONT_SIZE: f32 = 12.0;
const BUTTON_RADIUS: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepperId {
    Scale,
    RaidRows,
    RaidColumns,
}

#[derive(Debug, Clone, Copy)]
pub struct StepRequest {
    pub id: StepperId,
    /// -1 or +1
    pub delta: i8,
}

pub struct Stepper {
    pub id: StepperId,
    pub label: String,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StepperRow {
    pub minus: Rect,
    pub plus: Rect,
    pub label_x: f32,
    pub label_width: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct StepperLayout {
    pub rows: Vec<StepperRow>,
    pub bounds: Rect,
    /// Measured label widths, kept so a window resize re-anchors without re-measuring text
    pub label_widths: Vec<f32>,
    /// The panel's bottom edge this layout was anchored to
    pub bottom: f32,
}

impl StepperLayout {
    /// The panel sits in the bottom-left, its bottom edge at `bottom`, clear of the
    /// headers that fill the top. Rows stack downward inside it; every label gets
    /// the widest label's width.
    pub fn new(label_widths: &[f32], bottom: f32) -> Self {
        let label_width = label_widths.iter().copied().fold(0.0, f32::max);
        let width = BUTTON * 2.0 + GAP * 2.0 + label_width;
        let height = label_widths.len() as f32 * (BUTTON + ROW_GAP) - ROW_GAP;
        let panel_y = bottom - height - PANEL_PAD * 2.0;
        let rows = (0..label_widths.len())
            .map(|i| {
                let y = panel_y + PANEL_PAD + i as f32 * (BUTTON + ROW_GAP);
                StepperRow {
                    minus: Rect {
                        x: INSET,
                        y,
                        w: BUTTON,
                        h: BUTTON,
                    },
                    plus: Rect {
                        x: INSET + BUTTON + GAP * 2.0 + label_width,
                        y,
                        w: BUTTON,
                        h: BUTTON,
                    },
                    label_x: INSET + BUTTON + GAP,
                    label_width,
                }
            })
            .collect();
        // Bounds cover the backing panel, so a click on its padding doesn't start a drag
        Self {
            rows,
            bounds: Rect {
                x: PANEL_INSET,
                y: panel_y,
                w: width + PANEL_PAD * 2.0,
                h: height + PANEL_PAD * 2.0,
            },
            label_widths: label_widths.to_vec(),
            bottom,
        }
    }

    /// Whether the panel clears the top inset and the right edge `right`
    pub fn fits(&self, right: f32) -> bool {
        self.bounds.y >= PANEL_INSET && self.bounds.x + self.bounds.w <= right
    }

    /// The request for a click at (x, y), if it lands on a − or + button
    pub fn hit(&self, steppers: &[Stepper], x: f32, y: f32) -> Option<StepRequest> {
        self.rows.iter().zip(steppers).find_map(|(row, stepper)| {
            let delta = if row.minus.contains(x, y) {
                -1
            } else if row.plus.contains(x, y) {
                1
            } else {
                return None;
            };
            Some(StepRequest { id: stepper.id, delta })
        })
    }
}

impl OverlayFrame {
    pub(crate) fn measure_stepper_layout(&mut self, steppers: &[Stepper], bottom: f32) -> StepperLayout {
        let widths: Vec<f32> = steppers
            .iter()
            .map(|s| self.measure_text(&s.label, FONT_SIZE).0)
            .collect();
        StepperLayout::new(&widths, bottom)
    }

    pub(crate) fn draw_steppers(&mut self, steppers: &[Stepper], layout: &StepperLayout) {
        // A near-opaque panel, so the controls read over the header and rows beneath
        let panel_bg = Color::from_rgba8(12, 12, 14, 245);
        let panel_border = Color::from_rgba8(255, 255, 255, 70);
        let button_bg = Color::from_rgba8(58, 58, 64, 255);
        let text_color = Color::from_rgba8(240, 240, 240, 255);
        let b = layout.bounds;
        self.fill_rounded_rect(b.x, b.y, b.w, b.h, PANEL_RADIUS, panel_bg);
        self.stroke_rounded_rect(
            b.x + 0.5,
            b.y + 0.5,
            b.w - 1.0,
            b.h - 1.0,
            PANEL_RADIUS,
            1.0,
            panel_border,
        );
        for (row, stepper) in layout.rows.iter().zip(steppers) {
            for (rect, glyph) in [(row.minus, "−"), (row.plus, "+")] {
                self.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, BUTTON_RADIUS, button_bg);
                let (tw, th) = self.measure_text(glyph, FONT_SIZE);
                self.draw_text_glowed(
                    glyph,
                    rect.x + (rect.w - tw) / 2.0,
                    rect.y + (rect.h + th) / 2.0,
                    FONT_SIZE,
                    text_color,
                );
            }
            let (tw, th) = self.measure_text(&stepper.label, FONT_SIZE);
            self.draw_text_glowed(
                &stepper.label,
                row.label_x + (row.label_width - tw) / 2.0,
                row.minus.y + (BUTTON + th) / 2.0,
                FONT_SIZE,
                text_color,
            );
        }
    }
}
