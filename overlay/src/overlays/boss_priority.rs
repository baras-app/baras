//! Boss Priority Overlay
//!
//! The boss's AI as it really runs: when its current cast ends, it takes the highest-priority ability
//! that is ready. Top: a bar filling toward that next major cast, the next ability inside it (a
//! random pick lists every candidate), the countdown on its right. Below: one row per ability in fixed priority order, each filling
//! to the moment its cooldown ends; equal priorities share an outline, the next pick has a gold border.
//! Everything comes from casts already made, so it changes only when the boss casts.

use std::sync::Arc;

use baras_types::BossPriorityOverlayConfig;

use super::samples::{SAMPLE_ICON_ID, sample_icon};
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, shared_scaled_icons};
use crate::widgets::{ProgressBar, colors};

// ─────────────────────────────────────────────────────────────────────────────
// Data
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct BossPriorityAbility {
    pub name: String,
    pub icon_ability_id: u64,
    /// The boss timer's color for it; the default fill without one
    pub color: Option<[u8; 4]>,
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

#[derive(Debug, Clone)]
pub struct BossPriorityRow {
    pub ability: BossPriorityAbility,
    pub prio: i32,
    /// Seconds until off cooldown (0 = ready), fixed at its cast; None = not usable in this phase
    pub ready_in: Option<f32>,
    /// Seconds until the boss could pick it: also after a lockout window
    pub free_in: Option<f32>,
    /// Length of the cooldown in progress, for the fill
    pub cooldown_secs: f32,
}

#[derive(Debug, Clone, Default)]
pub struct BossPriorityData {
    /// Seconds since the boss's last major cast started (or since the pull, before its first)
    pub since_cast: f32,
    /// Seconds until that cast's hold ends (0 = over)
    pub hold_in: f32,
    /// The countdown to the next major cast, its zero fixed when the boss started its cast: a late cast
    /// holds it at "Due", it never jumps. None = nothing coming in this phase
    pub next_in: Option<f32>,
    /// Seconds since the boss's current cast was canceled (the countdown restarted then)
    pub canceled_ago: Option<f32>,
    /// Highest priority first
    pub rows: Vec<BossPriorityRow>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Layout
// ─────────────────────────────────────────────────────────────────────────────

const BASE_WIDTH: f32 = 240.0;
const BASE_HEIGHT: f32 = 210.0;
const BASE_CAST_HEIGHT: f32 = 22.0;
const BASE_CAST_GAP: f32 = 6.0;
const BASE_ROW_HEIGHT: f32 = 18.0;
const BASE_ROW_GAP: f32 = 3.0;
const BASE_FONT_SIZE: f32 = 11.0;
const BASE_GROUP_INSET: f32 = 5.0;
const BASE_GROUP_PAD: f32 = 3.0;
const ROW_FILL: [u8; 4] = [90, 180, 140, 255];
/// A canceled cast is marked on the countdown bar this long
const CANCEL_SHOW_SECS: f32 = 3.0;
const CANCEL_COLOR: [u8; 4] = [235, 80, 80, 255];
/// Rows the cast bar ends within this of count as ready for the pick
const PICK_EPS: f32 = 0.05;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay
// ─────────────────────────────────────────────────────────────────────────────

pub struct BossPriorityOverlay {
    frame: OverlayFrame,
    config: BossPriorityOverlayConfig,
    data: BossPriorityData,
}

impl BossPriorityOverlay {
    pub fn new(window_config: OverlayConfig, config: BossPriorityOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Boss Priority");
        let mut overlay = Self {
            frame,
            config: BossPriorityOverlayConfig::default(),
            data: BossPriorityData::default(),
        };
        overlay.set_config(config);
        Ok(overlay)
    }

    pub fn set_config(&mut self, config: BossPriorityOverlayConfig) {
        self.config = config;
    }

    pub fn set_data(&mut self, data: BossPriorityData) {
        self.data = data;
    }

    /// Draws the ability's icon at (x, y), returning the x after it
    fn icon(&mut self, ability: &BossPriorityAbility, x: f32, y: f32, row_h: f32) -> f32 {
        let inset = 2.0 * self.frame.scale_factor();
        let size = (row_h - inset * 2.0).round().max(1.0) as u32;
        let scaled = ability.icon.as_ref().map(|icon| {
            let (w, h, ref rgba) = **icon;
            shared_scaled_icons().get_or_scale(ability.icon_ability_id, size, rgba, w, h)
        });
        match scaled {
            Some(scaled) => {
                let s = size as f32;
                self.frame.draw_image(&scaled, size, size, x + inset, y + inset, s, s);
                x + s + inset * 2.0
            }
            None => x + inset,
        }
    }

    /// What to draw: live data, the sample in move mode, or nothing (no boss, boss dead, or downtime
    /// while Hide During Downtime is on)
    fn shown(&self) -> Option<BossPriorityData> {
        if self.data.rows.is_empty() {
            return self.frame.is_in_move_mode().then(sample);
        }
        let downtime = self.data.next_in.is_none();
        (!(downtime && self.config.hide_in_downtime)).then(|| self.data.clone())
    }

    /// Height of the drawn content, for the dynamic background
    fn content_height(&self, data: &BossPriorityData, pad: f32) -> f32 {
        let cast_h = self.frame.scaled(BASE_CAST_HEIGHT);
        if !self.config.show_list {
            return pad * 2.0 + cast_h;
        }
        let (row_h, row_gap) = (self.frame.scaled(BASE_ROW_HEIGHT), self.frame.scaled(BASE_ROW_GAP));
        let groups = groups(&data.rows).filter(|&(_, n)| n > 1).count() as f32;
        pad * 2.0 + cast_h + self.frame.scaled(BASE_CAST_GAP) + data.rows.len() as f32 * (row_h + row_gap) - row_gap
            + groups * 2.0 * self.frame.scaled(BASE_GROUP_PAD)
    }

    pub fn render(&mut self) {
        let Some(data) = self.shown() else {
            self.frame.begin_frame();
            self.frame.end_frame();
            return;
        };
        let cfg = self.config.clone();
        let scale = self.frame.scale_factor();
        let pad = self.frame.edge_margin();
        let width = self.frame.width() as f32 - pad * 2.0;
        let cast_h = self.frame.scaled(BASE_CAST_HEIGHT);
        let row_h = self.frame.scaled(BASE_ROW_HEIGHT);
        let row_gap = self.frame.scaled(BASE_ROW_GAP);
        let group_inset = self.frame.scaled(BASE_GROUP_INSET);
        let group_pad = self.frame.scaled(BASE_GROUP_PAD);
        let font = self.frame.scaled(BASE_FONT_SIZE * cfg.font_scale.clamp(0.3, 3.0));
        let radius = self.frame.element_radius() * scale;
        let text = self.frame.text_color();
        let highlight = color_from_rgba(cfg.highlight_color);
        if cfg.dynamic_background {
            let h = self.content_height(&data, pad);
            self.frame.begin_frame_with_content_height(h);
        } else {
            self.frame.begin_frame();
        }
        let text_y = |y: f32, h: f32| y + h / 2.0 + font / 3.0;

        // ─── The next major cast: when the hold ends, or later when every ready ability is behind a
        // lockout window or still cooling down. Its time only changes when the boss casts
        let mut y = pad;
        let soonest = data.rows.iter().filter_map(|r| r.free_in).reduce(f32::min);
        let pick_in = soonest.map(|s| s.max(data.hold_in));
        let pickable = |r: &BossPriorityRow| pick_in.is_some_and(|p| r.free_in.is_some_and(|s| s <= p + PICK_EPS));
        let next_prio = data.rows.iter().filter(|r| pickable(r)).map(|r| r.prio).max();
        let progress = data.next_in.map_or(0.0, |p| {
            let total = data.since_cast + p.max(0.0);
            if total > 0.0 { data.since_cast / total } else { 1.0 }
        });
        let fill = if cfg.drain { 1.0 - progress } else { progress };
        ProgressBar::new("", fill)
            .with_fill_color(color_from_rgba(cfg.countdown_color))
            .with_bg_color(colors::dps_bar_bg())
            .with_gradient(cfg.bar_gradient)
            .render(&mut self.frame, pad, y, width, cast_h, font, radius);
        let canceled = data.canceled_ago.is_some_and(|ago| ago < CANCEL_SHOW_SECS);
        let outline = if canceled {
            color_from_rgba(CANCEL_COLOR)
        } else {
            highlight
        };
        self.frame
            .stroke_rounded_rect(pad, y, width, cast_h, radius, 1.5 * scale, outline);
        // inside the bar: the next ability (a random pick: icon and initials each) on the left, the
        // countdown on the right
        let ty = text_y(y, cast_h);
        let icon_y = y + (cast_h - row_h) / 2.0;
        let next: Vec<&BossPriorityRow> = data
            .rows
            .iter()
            .filter(|r| pickable(r) && Some(r.prio) == next_prio)
            .collect();
        let mut x = pad + 4.0 * scale;
        for (i, row) in next.iter().enumerate() {
            if i > 0 {
                self.frame.draw_text_with_glow("/", x, ty, font, text, true, false);
                x += self.frame.measure_text_styled("/ ", font, true, false).0;
            }
            x = self.icon(&row.ability, x, icon_y, row_h);
            let name = if next.len() > 1 {
                initials(&row.ability.name)
            } else {
                row.ability.name.clone()
            };
            self.frame.draw_text_with_glow(&name, x, ty, font, text, true, false);
            x += self.frame.measure_text_styled(&name, font, true, false).0 + 4.0 * scale;
        }
        let secs = match data.next_in {
            Some(p) if p > PICK_EPS => format!("{p:.1}"),
            Some(_) => "Due".to_string(),
            None => String::new(),
        };
        let (sw, _) = self.frame.measure_text_styled(&secs, font, true, false);
        let secs_x = pad + width - sw - 4.0 * scale;
        self.frame
            .draw_text_with_glow(&secs, secs_x, ty, font, text, true, false);
        // the countdown restarted because the boss's cast was canceled: say so beside it
        if canceled {
            let (cw, _) = self.frame.measure_text_styled("Canceled ", font, true, false);
            self.frame.draw_text_with_glow(
                "Canceled",
                secs_x - cw,
                ty,
                font,
                color_from_rgba(CANCEL_COLOR),
                true,
                false,
            );
        }
        if !cfg.show_list {
            self.frame.end_frame();
            return;
        }
        y += cast_h + self.frame.scaled(BASE_CAST_GAP);

        // ─── One row per ability, fixed by priority; equal priorities share an outline
        for (i, n) in groups(&data.rows) {
            let grouped = n > 1;
            let (x, w) = if grouped {
                (pad + group_inset, width - group_inset * 2.0)
            } else {
                (pad, width)
            };
            let top = y;
            if grouped {
                y += group_pad;
            }
            for row in &data.rows[i..i + n] {
                let ready = row.ready_in.is_some_and(|s| s <= 0.0);
                let fill = match row.ready_in {
                    Some(s) if row.cooldown_secs > 0.0 => 1.0 - (s / row.cooldown_secs).clamp(0.0, 1.0),
                    Some(_) => 1.0,
                    None => 0.0,
                };
                let mut fill_color = row.ability.color.unwrap_or(ROW_FILL);
                if !ready {
                    fill_color[3] = 110;
                }
                ProgressBar::new("", fill)
                    .with_fill_color(color_from_rgba(fill_color))
                    .with_bg_color(colors::dps_bar_bg())
                    .with_gradient(cfg.bar_gradient)
                    .render(&mut self.frame, x, y, w, row_h, font, radius);
                if pickable(row) && Some(row.prio) == next_prio {
                    self.frame
                        .stroke_rounded_rect(x, y, w, row_h, radius, 2.0 * scale, highlight);
                }
                let name_x = self.icon(&row.ability, x, y, row_h);
                let name_color = if row.ready_in.is_none() {
                    colors::label_dim()
                } else {
                    text
                };
                self.frame.draw_text_with_glow(
                    &row.ability.name,
                    name_x + 2.0 * scale,
                    text_y(y, row_h),
                    font,
                    name_color,
                    true,
                    false,
                );
                let right = match row.ready_in {
                    None => String::new(),
                    Some(s) if s <= 0.0 => "Ready".to_string(),
                    Some(s) => format!("{}", s.ceil() as i32),
                };
                let (rw, _) = self.frame.measure_text_styled(&right, font, true, false);
                self.frame.draw_text_with_glow(
                    &right,
                    x + w - rw - 4.0 * scale,
                    text_y(y, row_h),
                    font,
                    name_color,
                    true,
                    false,
                );
                y += row_h + row_gap;
            }
            if grouped {
                let h = y - row_gap + group_pad - top;
                if cfg.show_border {
                    self.frame.stroke_rounded_rect(
                        pad,
                        top,
                        width,
                        h,
                        radius,
                        scale,
                        color_from_rgba(cfg.border_color),
                    );
                }
                y = top + h + row_gap;
            }
        }
        self.frame.end_frame();
    }
}

/// Runs of equal priority: (first row, count)
fn groups(rows: &[BossPriorityRow]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let prio = rows.get(i)?.prio;
        let n = rows[i..].iter().take_while(|r| r.prio == prio).count();
        let at = i;
        i += n;
        Some((at, n))
    })
}

/// "Acidic Rocketry" → "AR"
fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).collect()
}

/// The move-mode preview: a coin flip coming up between two ready abilities
fn sample() -> BossPriorityData {
    let row = |name: &str, prio: i32, ready_in: f32, cooldown_secs: f32| BossPriorityRow {
        ability: BossPriorityAbility {
            name: name.to_string(),
            icon_ability_id: SAMPLE_ICON_ID,
            color: None,
            icon: Some(sample_icon()),
        },
        prio,
        ready_in: Some(ready_in),
        free_in: Some(ready_in),
        cooldown_secs,
    };
    BossPriorityData {
        since_cast: 1.5,
        hold_in: 2.0,
        next_in: Some(2.0),
        canceled_ago: None,
        rows: vec![
            row("Lethal Strike", 50, 14.0, 30.0),
            row("Prepare for Harvest", 30, 6.0, 17.5),
            row("Acidic Rocketry", 20, 0.0, 20.0),
            row("Extraneous Expulsion", 20, 9.0, 25.0),
            row("Hungering Bite", 20, 0.0, 22.5),
            row("Prey Seeker", 20, 31.0, 45.0),
        ],
    }
}

impl Overlay for BossPriorityOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        // its countdowns run, so every update redraws
        let OverlayData::BossPriority(data) = data else {
            return false;
        };
        self.data = data;
        true
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::BossPriority(config) = config {
            self.set_config(config);
        }
    }

    fn render(&mut self) {
        BossPriorityOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
