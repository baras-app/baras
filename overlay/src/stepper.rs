//! `[−] label [+]` controls drawn by `OverlayFrame` in move mode

use crate::frame::OverlayFrame;
use crate::widgets::colors;
use tiny_skia::Color;

/// Gap between the panel edge and the buttons
const PANEL_PAD: f32 = 4.0;
const PANEL_RADIUS: f32 = 5.0;
const BUTTON: f32 = 18.0;
const GAP: f32 = 4.0;
const ROW_GAP: f32 = 4.0;
const FONT_SIZE: f32 = 12.0;
const BUTTON_RADIUS: f32 = 3.0;
/// Matches the move-mode window border
const PANEL_BORDER: f32 = 2.0;
/// − and + are drawn as bars, so they center exactly whatever the font
const GLYPH_LENGTH: f32 = 8.0;
const GLYPH_THICKNESS: f32 = 2.0;
/// Baseline offset below center for label digits, half the cap height
const CAP_OFFSET: f32 = FONT_SIZE * 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepperId {
    Scale,
    RaidRows,
    RaidColumns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// Horizontal center it was anchored to (`None` = flush left)
    pub center: Option<f32>,
}

impl StepperLayout {
    /// The panel sits on the bottom edge at `bottom`, clear of the headers that fill the top:
    /// flush left, or centered on `center` (keeps the corners free for aligning to game UI).
    /// Rows stack downward inside it; every label gets the widest label's width.
    pub fn new(label_widths: &[f32], bottom: f32, center: Option<f32>) -> Self {
        let label_width = label_widths.iter().copied().fold(0.0, f32::max);
        let width = BUTTON * 2.0 + GAP * 2.0 + label_width;
        let height = label_widths.len() as f32 * (BUTTON + ROW_GAP) - ROW_GAP;
        let panel_y = bottom - height - PANEL_PAD * 2.0;
        let left = center.map_or(0.0, |c| (c - width / 2.0 - PANEL_PAD).round());
        let rows = (0..label_widths.len())
            .map(|i| {
                let y = panel_y + PANEL_PAD + i as f32 * (BUTTON + ROW_GAP);
                StepperRow {
                    minus: Rect {
                        x: left + PANEL_PAD,
                        y,
                        w: BUTTON,
                        h: BUTTON,
                    },
                    plus: Rect {
                        x: left + PANEL_PAD + BUTTON + GAP * 2.0 + label_width,
                        y,
                        w: BUTTON,
                        h: BUTTON,
                    },
                    label_x: left + PANEL_PAD + BUTTON + GAP,
                    label_width,
                }
            })
            .collect();
        // Bounds cover the backing panel, so a click on its padding doesn't start a drag
        Self {
            rows,
            bounds: Rect {
                x: left,
                y: panel_y,
                w: width + PANEL_PAD * 2.0,
                h: height + PANEL_PAD * 2.0,
            },
            label_widths: label_widths.to_vec(),
            bottom,
            center,
        }
    }

    /// Whether the panel clears the top and left edges and the right edge `right`
    pub fn fits(&self, right: f32) -> bool {
        self.bounds.y >= 0.0 && self.bounds.x >= 0.0 && self.bounds.x + self.bounds.w <= right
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
    pub(crate) fn measure_stepper_layout(
        &mut self,
        steppers: &[Stepper],
        bottom: f32,
        center: Option<f32>,
    ) -> StepperLayout {
        let widths: Vec<f32> = steppers
            .iter()
            .map(|s| self.measure_text(&s.label, FONT_SIZE).0)
            .collect();
        StepperLayout::new(&widths, bottom, center)
    }

    /// `held` lights the button being pressed
    pub(crate) fn draw_steppers(&mut self, steppers: &[Stepper], layout: &StepperLayout, held: Option<StepRequest>) {
        // A darker, near-opaque shade of the overlay's own background, so the panel
        // reads as part of the window over the header and rows beneath
        let [r, g, b, _] = self.background_color();
        let shade = |c: u8| (f32::from(c) * 0.5) as u8;
        let panel_bg = Color::from_rgba8(shade(r), shade(g), shade(b), 240);
        let button_bg = Color::from_rgba8(255, 255, 255, 18);
        let button_pressed = Color::from_rgba8(255, 255, 255, 70);
        let text_color = Color::from_rgba8(240, 240, 240, 255);

        // Flush left, the bottom-left corner follows the window's rounding. The fill
        // covers the window border there, so the panel's own left and bottom sides
        // retrace it (same inset, width and radius as the frame's move-mode border),
        // keeping the window outline unbroken with the panel inside it. Centered, only
        // the bottom edge is shared, so both bottom corners stay square
        let p = layout.bounds;
        let radii = if layout.center.is_some() {
            [PANEL_RADIUS, PANEL_RADIUS, 0.0, 0.0]
        } else {
            [0.0, PANEL_RADIUS, 0.0, self.corner_radius()]
        };
        self.fill_corner_rounded_rect(p.x, p.y, p.w, p.h, radii, panel_bg);
        let inset = PANEL_BORDER / 2.0;
        self.stroke_corner_rounded_rect(
            p.x + inset,
            p.y + inset,
            p.w - PANEL_BORDER,
            p.h - PANEL_BORDER,
            radii.map(|r| (r - inset).max(0.0)),
            PANEL_BORDER,
            colors::frame_border(),
        );

        for (row, stepper) in layout.rows.iter().zip(steppers) {
            for (rect, delta) in [(row.minus, -1), (row.plus, 1)] {
                let pressed = held == Some(StepRequest { id: stepper.id, delta });
                let bg = if pressed { button_pressed } else { button_bg };
                self.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, BUTTON_RADIUS, bg);
                // Whole pixels keep the bars crisp
                let cx = (rect.x + rect.w / 2.0).round();
                let cy = (rect.y + rect.h / 2.0).round();
                let (half_len, half_thick) = (GLYPH_LENGTH / 2.0, GLYPH_THICKNESS / 2.0);
                self.fill_rect(
                    cx - half_len,
                    cy - half_thick,
                    GLYPH_LENGTH,
                    GLYPH_THICKNESS,
                    text_color,
                );
                if delta > 0 {
                    self.fill_rect(
                        cx - half_thick,
                        cy - half_len,
                        GLYPH_THICKNESS,
                        GLYPH_LENGTH,
                        text_color,
                    );
                }
            }
            let (tw, _) = self.measure_text(&stepper.label, FONT_SIZE);
            self.draw_text_glowed(
                &stepper.label,
                row.label_x + (row.label_width - tw) / 2.0,
                row.minus.y + BUTTON / 2.0 + CAP_OFFSET,
                FONT_SIZE,
                text_color,
            );
        }
    }
}
