//! Rearrange mode: names, clear buttons and click-to-swap on top of the frames

use tiny_skia::Color;

use super::layout::slot_radius;
use super::{RaidFrame, RaidOverlay, RaidRegistryAction};
use crate::widgets::{Align, TextLine, TextLook, colors};

/// One breath of an ambiguous frame's border.
const AMBIGUOUS_PULSE_SECS: f32 = 1.2;

/// State for the click-to-swap interaction
#[derive(Debug, Clone, Copy, Default)]
pub struct SwapState {
    /// Currently selected slot for swapping (first click)
    pub selected_slot: Option<u8>,
}

impl SwapState {
    /// Handle a click on a slot
    /// Returns Some((a, b)) if a swap should occur between slots a and b
    pub(crate) fn on_click(&mut self, slot: u8) -> Option<(u8, u8)> {
        match self.selected_slot {
            None => {
                // First click: select this slot
                self.selected_slot = Some(slot);
                None
            }
            Some(first) if first == slot => {
                // Clicked same slot: deselect
                self.selected_slot = None;
                None
            }
            Some(first) => {
                // Second click on different slot: perform swap
                self.selected_slot = None;
                Some((first, slot))
            }
        }
    }

    /// Cancel selection (e.g., on Escape or background click)
    pub(crate) fn cancel(&mut self) {
        self.selected_slot = None;
    }
}

impl RaidOverlay {
    pub(super) fn draw_clear_all_button(&mut self) {
        let (x, y, w, h) = self.clear_all_button_bounds();
        // Too short to hold the lettering (tiny window): hide it
        if h < w * 2.0 {
            return;
        }
        self.frame
            .fill_rounded_rect(x, y, w, h, w / 2.0, colors::raid_button_bg());
        self.frame.stroke_rounded_rect(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            w / 2.0 - 0.5,
            1.0,
            colors::raid_clear_button(),
        );

        // One letter per row, centered in the pill.
        let letters = ["C", "L", "E", "A", "R"];
        let row = (h - w * 0.8) / letters.len() as f32;
        let mut font_size = (row * 0.9).min(w * 0.7);
        while font_size > 6.0 && !self.fits("R", font_size, w - 3.0) {
            font_size -= 0.5;
        }
        let color = colors::raid_button_ink();
        let mut y_cursor = y + w * 0.4;
        for letter in letters {
            y_cursor += row;
            TextLine::new(letter, font_size, color, TextLook::Glow)
                .with_align(Align::Center)
                .draw(&mut self.frame, x + w / 2.0, y_cursor - row * 0.2);
        }
    }

    /// Provisional orange, breathing between dim and full.
    ///
    /// Slow on purpose: this is a "sort these out" hint, not an alarm.
    fn ambiguous_pulse(&self) -> Color {
        let phase = (self.pulse_since.elapsed().as_secs_f32() / AMBIGUOUS_PULSE_SECS) * std::f32::consts::TAU;
        // 0.35..1.0, so the border never disappears entirely.
        let level = 0.675 + 0.325 * phase.sin();
        let mut color = colors::raid_name_provisional();
        color.set_alpha(level);
        color
    }

    /// Draw the clickable slot with its player's name and clear button
    pub(super) fn draw_rearrange_slot(&mut self, raid_frame: &RaidFrame) {
        let (x, y, w, h) = self.slot_bounds(raid_frame.slot);
        let radius = slot_radius(h);
        let is_selected = self.swap_state.selected_slot == Some(raid_frame.slot);

        // An ambiguous frame breathes so the two or three that could not be
        // told apart stand out as a set to sort by hand.
        let (fill, border, border_width) = if is_selected {
            (colors::raid_selected_slot(), colors::raid_slot_text(), 2.0)
        } else if raid_frame.ambiguous {
            (colors::raid_empty_slot(), self.ambiguous_pulse(), 3.0)
        } else {
            (colors::raid_empty_slot(), colors::text_muted(), 2.0)
        };
        self.frame.fill_rounded_rect(x, y, w, h, radius, fill);
        self.frame
            .stroke_rounded_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, radius - 1.0, border_width, border);

        // Scaled with the frame height for readability
        let font_size = (h * 0.28).clamp(8.0, 16.0) * 1.1;
        let right = x + w - 4.0;
        let baseline = y + h - 4.0;
        if raid_frame.is_empty() {
            self.draw_right_aligned("Empty", right, baseline, font_size, colors::raid_slot_number());
            return;
        }

        // Orange until a name is tied to a log player, white once it is. A
        // channel besides color: "…" above a name still waiting for its player
        // to appear in the log. Ellipsis, not "?": pending is waiting, a
        // question mark reads as broken.
        let max_width = (w - 8.0 - self.icons_width(raid_frame)).max(0.0);
        let name = self
            .frame
            .truncate_to_width(&raid_frame.name, max_width, font_size, false);
        if raid_frame.player_id.is_some() {
            self.draw_right_aligned(&name, right, baseline, font_size, colors::white());
        } else {
            let color = colors::raid_name_provisional();
            self.draw_right_aligned(&name, right, baseline, font_size, color);
            self.draw_right_aligned("…", right, baseline - font_size, font_size * 0.8, color);
        }

        let (x, y, size) = self.clear_button_rect(raid_frame.slot);
        self.frame
            .fill_rounded_rect(x, y, size, size, 2.0, colors::raid_clear_button());
        TextLine::new("x", size * 0.7, colors::white(), TextLook::Glow)
            .with_align(Align::Center)
            .draw(&mut self.frame, x + size / 2.0, y + size * 0.75);
    }

    fn draw_right_aligned(&mut self, text: &str, right: f32, baseline: f32, font_size: f32, color: Color) {
        TextLine::new(text, font_size, color, TextLook::Glow)
            .with_align(Align::Right)
            .draw(&mut self.frame, right, baseline);
    }

    /// Handle a click in rearrange mode
    /// Instead of modifying local state, we queue actions for the registry.
    pub(super) fn handle_rearrange_click(&mut self, px: f32, py: f32) {
        // Per-frame clear buttons win over everything else, including the
        // Clear All pill on the same edge: a near-miss must clear one slot,
        // never the whole roster.
        if let Some(slot) = self.clear_button_slot_at(px, py) {
            self.pending_registry_actions.push(RaidRegistryAction::ClearSlot(slot));
            self.needs_render = true;
            return;
        }

        if self.hit_test_clear_all_button(px, py) {
            self.clear_all_frames();
            self.swap_state.cancel();
            self.pending_registry_actions.push(RaidRegistryAction::ClearAll);
            return;
        }

        // Then check slot selection for swapping
        if let Some(slot) = self.hit_test(px, py) {
            if let Some((a, b)) = self.swap_state.on_click(slot) {
                // Apply swap locally for immediate visual feedback
                self.swap_frames(a, b);
                // Queue swap action so the registry stays in sync
                self.pending_registry_actions.push(RaidRegistryAction::SwapSlots(a, b));
            } else {
                // Selection changed (first click or deselect same slot)
                self.needs_render = true;
            }
        } else {
            // Clicked outside any slot - deselect
            self.swap_state.cancel();
            self.needs_render = true;
        }
    }
}
