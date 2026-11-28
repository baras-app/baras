//! `[−] label [+]` controls drawn by `OverlayFrame` in move mode

use crate::frame::OverlayFrame;
use tiny_skia::Color;

const INSET: f32 = 8.0;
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
}

impl StepperLayout {
    /// Rows stack downward from the top-left; every label gets the widest label's width
    pub fn new(label_widths: &[f32]) -> Self {
        let label_width = label_widths.iter().copied().fold(0.0, f32::max);
        let width = BUTTON * 2.0 + GAP * 2.0 + label_width;
        let rows = (0..label_widths.len())
            .map(|i| {
                let y = INSET + i as f32 * (BUTTON + ROW_GAP);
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
        let height = label_widths.len() as f32 * (BUTTON + ROW_GAP) - ROW_GAP;
        Self {
            rows,
            bounds: Rect {
                x: INSET,
                y: INSET,
                w: width,
                h: height,
            },
        }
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
    pub(crate) fn measure_stepper_layout(&mut self, steppers: &[Stepper]) -> StepperLayout {
        let widths: Vec<f32> = steppers
            .iter()
            .map(|s| self.measure_text(&s.label, FONT_SIZE).0)
            .collect();
        StepperLayout::new(&widths)
    }

    pub(crate) fn draw_steppers(&mut self, steppers: &[Stepper], layout: &StepperLayout) {
        let button_bg = Color::from_rgba8(30, 30, 30, 220);
        let text_color = Color::from_rgba8(230, 230, 230, 255);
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
