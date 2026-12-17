//! Pieces every summary card shares: canvas, palette, header, footer, badge.
//! Positions and font sizes are in logical units; the canvas multiplies by `SCALE`.

use tiny_skia::Color;

use super::{CardImage, Outcome, SummaryCard};
use crate::class_icons::ClassIcon;
use crate::renderer::Renderer;

/// Rendered at 2x so the card stays sharp when Discord scales it.
const SCALE: f32 = 2.0;
pub(super) const PAD: f32 = 18.0;

const fn rgb(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

const BACKGROUND: [u8; 3] = rgb(0x1b1d22);
pub(super) const KILL: [u8; 3] = rgb(0x5fd98e);
pub(super) const WIPE: [u8; 3] = rgb(0xe87575);
pub(super) const RULE: [u8; 3] = rgb(0x2c2f36);
pub(super) const ROW_RULE: [u8; 3] = rgb(0x24272d);
pub(super) const TEXT: [u8; 3] = rgb(0xe6e7ea);
pub(super) const MUTED: [u8; 3] = rgb(0x9aa0aa);
pub(super) const DIM: [u8; 3] = rgb(0x5d626c);

/// Percentile tier color: the Overview's `pct_tier` thresholds in the dark theme's colors.
fn tier_color(pct: u8) -> [u8; 3] {
    match pct {
        100 => rgb(0xe8c060),
        95.. => rgb(0xff8c42),
        75.. => rgb(0xc0a0dc),
        50.. => rgb(0x4a9eff),
        25.. => rgb(0x69c27e),
        _ => MUTED,
    }
}

fn color(c: [u8; 3], alpha: u8) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], alpha)
}

pub(super) const BADGE_W: f32 = 26.0;

pub(super) struct Canvas {
    renderer: Renderer,
    buf: Vec<u8>,
    w: u32,
    h: u32,
    /// Logical width
    pub(super) width: f32,
}

impl Canvas {
    pub(super) fn new(width: f32, height: f32) -> Self {
        let (w, h) = ((width * SCALE) as u32, (height * SCALE).ceil() as u32);
        let renderer = Renderer::new();
        let mut buf = Renderer::create_buffer(w, h);
        renderer.clear(&mut buf, w, h, color(BACKGROUND, 255));
        Self {
            renderer,
            buf,
            w,
            h,
            width,
        }
    }

    pub(super) fn finish(self) -> CardImage {
        CardImage {
            rgba: self.buf,
            width: self.w,
            height: self.h,
        }
    }

    pub(super) fn text_width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.renderer.measure_text_styled(text, size * SCALE, bold, false).0 / SCALE
    }

    /// `y` is the text baseline.
    pub(super) fn text(&mut self, text: &str, x: f32, y: f32, size: f32, c: [u8; 3], bold: bool) {
        self.renderer.draw_text_styled(
            &mut self.buf,
            self.w,
            self.h,
            text,
            x * SCALE,
            y * SCALE,
            size * SCALE,
            color(c, 255),
            bold,
            false,
        );
    }

    /// Draws text ending at `right`; returns its left edge.
    pub(super) fn text_right(&mut self, text: &str, right: f32, y: f32, size: f32, c: [u8; 3], bold: bool) -> f32 {
        let x = right - self.text_width(text, size, bold);
        self.text(text, x, y, size, c, bold);
        x
    }

    /// The text, or its longest prefix plus an ellipsis that fits `max_w`.
    pub(super) fn truncate(&mut self, text: &str, size: f32, bold: bool, max_w: f32) -> String {
        if self.text_width(text, size, bold) <= max_w {
            return text.to_string();
        }
        let mut cut: String = text.to_string();
        while cut.pop().is_some() {
            let candidate = format!("{}…", cut.trim_end());
            if self.text_width(&candidate, size, bold) <= max_w {
                return candidate;
            }
        }
        String::new()
    }

    /// The name, truncated to leave room for ` (343)` after it in `MUTED`;
    /// returns the right edge of what was drawn.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn name_with_rating(
        &mut self,
        name: &str,
        rating: Option<u16>,
        x: f32,
        baseline: f32,
        size: f32,
        c: [u8; 3],
        bold: bool,
        max_w: f32,
    ) -> f32 {
        let rating = rating.map(|r| format!(" ({r})"));
        let rating_w = rating.as_deref().map_or(0.0, |r| self.text_width(r, size, false));
        let name = self.truncate(name, size, bold, (max_w - rating_w).max(0.0));
        self.text(&name, x, baseline, size, c, bold);
        let mut right = x + self.text_width(&name, size, bold);
        if let Some(rating) = rating {
            self.text(&rating, right, baseline, size, MUTED, false);
            right += rating_w;
        }
        right
    }

    pub(super) fn rule(&mut self, y: f32, c: [u8; 3]) {
        self.renderer.fill_rect(
            &mut self.buf,
            self.w,
            self.h,
            0.0,
            y * SCALE,
            self.w as f32,
            SCALE,
            color(c, 255),
        );
    }

    /// Translucent block, for the share bars behind challenge rows.
    pub(super) fn tint(&mut self, x: f32, y: f32, w: f32, h: f32, c: [u8; 3], alpha: u8) {
        self.renderer.fill_rect(
            &mut self.buf,
            self.w,
            self.h,
            x * SCALE,
            y * SCALE,
            w * SCALE,
            h * SCALE,
            color(c, alpha),
        );
    }

    /// Percentile in its tier color on a faint pill, in the `BADGE_W` slot starting at `x`.
    pub(super) fn badge(&mut self, pct: u8, x: f32, baseline: f32) {
        self.pill(&pct.to_string(), x, baseline, BADGE_W, tier_color(pct));
    }

    /// Bold 11px text centered on a faint pill of its own color.
    pub(super) fn pill(&mut self, text: &str, x: f32, baseline: f32, width: f32, c: [u8; 3]) {
        self.renderer.fill_rounded_rect(
            &mut self.buf,
            self.w,
            self.h,
            x * SCALE,
            (baseline - 12.0) * SCALE,
            width * SCALE,
            16.0 * SCALE,
            3.0 * SCALE,
            color(c, 40),
        );
        let tw = self.text_width(text, 11.0, true);
        self.text(text, x + (width - tw) / 2.0, baseline, 11.0, c, true);
    }

    /// Area-averaged downscale (`Renderer::draw_image` is nearest-neighbor and
    /// aliases at this ratio), blended over the opaque card.
    pub(super) fn icon(&mut self, icon: ClassIcon, x: f32, y: f32, size: f32) {
        let Some(icon) = icon.decode() else {
            return;
        };
        let (dest_x, dest_y, dest) = ((x * SCALE) as u32, (y * SCALE) as u32, (size * SCALE) as u32);
        if dest == 0 || icon.rgba.len() != (icon.width * icon.height * 4) as usize {
            return;
        }
        for dy in 0..dest {
            for dx in 0..dest {
                let (x0, x1) = (
                    dx * icon.width / dest,
                    ((dx + 1) * icon.width / dest).max(dx * icon.width / dest + 1),
                );
                let (y0, y1) = (
                    dy * icon.height / dest,
                    ((dy + 1) * icon.height / dest).max(dy * icon.height / dest + 1),
                );
                let mut sum = [0u32; 4];
                for sy in y0..y1.min(icon.height) {
                    for sx in x0..x1.min(icon.width) {
                        let px = &icon.rgba[((sy * icon.width + sx) * 4) as usize..][..4];
                        let a = px[3] as u32;
                        sum[0] += px[0] as u32 * a;
                        sum[1] += px[1] as u32 * a;
                        sum[2] += px[2] as u32 * a;
                        sum[3] += a;
                    }
                }
                let count = (x1.min(icon.width) - x0) * (y1.min(icon.height) - y0);
                let (px, py) = (dest_x + dx, dest_y + dy);
                if sum[3] == 0 || count == 0 || px >= self.w || py >= self.h {
                    continue;
                }
                let alpha = sum[3] / count;
                let out = &mut self.buf[((py * self.w + px) * 4) as usize..][..3];
                for (channel, total) in out.iter_mut().zip(sum) {
                    let src = total / sum[3];
                    *channel = ((src * alpha + *channel as u32 * (255 - alpha)) / 255) as u8;
                }
            }
        }
    }

    /// Boss with its outcome, subtitle and time; returns the y below the header rule.
    pub(super) fn header(&mut self, card: &SummaryCard) -> f32 {
        let right = self.width - PAD;
        let kill = matches!(card.outcome, Outcome::Kill);
        let time = baras_types::formatting::format_duration(card.duration_secs.max(0));
        let mut time_right = right;
        if card.ttk_pct > 0 && kill {
            self.badge(card.ttk_pct, right - BADGE_W, 33.0);
            time_right -= BADGE_W + 8.0;
        }
        let time_left = self.text_right(&time, time_right, 36.0, 24.0, TEXT, true);
        self.text_right(
            if kill { "KILL TIME" } else { "DURATION" },
            right,
            52.0,
            11.0,
            MUTED,
            false,
        );

        // The outcome reads as part of the title: "Lady Dominique KILL"
        const TAG_W: f32 = 40.0;
        let left_w = time_left - PAD - 16.0;
        let boss = self.truncate(&card.boss, 20.0, true, left_w - TAG_W - 10.0);
        self.text(&boss, PAD, 33.0, 20.0, TEXT, true);
        let tag_x = PAD + self.text_width(&boss, 20.0, true) + 10.0;
        let (tag, tag_color) = if kill { ("KILL", KILL) } else { ("WIPE", WIPE) };
        self.pill(tag, tag_x, 31.0, TAG_W, tag_color);
        let subtitle = self.truncate(&card.subtitle, 12.0, false, left_w);
        self.text(&subtitle, PAD, 52.0, 12.0, MUTED, false);

        let mut bottom = 66.0;
        if let Outcome::Wipe(bosses) = &card.outcome
            && !bosses.is_empty()
        {
            let line = self.health_line(bosses, card.european, self.width - 2.0 * PAD);
            self.text(&line, PAD, 71.0, 12.0, MUTED, false);
            bottom = 84.0;
        }
        self.rule(bottom, RULE);
        bottom + 1.0
    }

    /// `Name 12.4%` per boss; bosses that don't fit become a trailing `+N`.
    fn health_line(&mut self, bosses: &[(String, f32)], european: bool, max_w: f32) -> String {
        let parts: Vec<String> = bosses
            .iter()
            .map(|(name, pct)| format!("{name} {}", baras_types::formatting::format_pct_f32(*pct, european)))
            .collect();
        for shown in (1..=parts.len()).rev() {
            let mut line = parts[..shown].join(" · ");
            if shown < parts.len() {
                line.push_str(&format!(" · +{}", parts.len() - shown));
            }
            if shown == 1 || self.text_width(&line, 12.0, false) <= max_w {
                return self.truncate(&line, 12.0, false, max_w);
            }
        }
        String::new()
    }

    /// Rule, left text, the Parsely link when it leaves the left text room, and
    /// the app name; `top` is where the rule goes.
    pub(super) fn footer(&mut self, top: f32, left: &str, link: Option<&str>) {
        self.rule(top, RULE);
        let mut name_left = self.text_right("BARAS", self.width - PAD, top + 20.0, 11.0, DIM, true);
        if let Some(link) = link {
            let link = link.trim_start_matches("https://").trim_start_matches("http://");
            let free = name_left - PAD - 12.0 - self.text_width(left, 11.0, false);
            if self.text_width(link, 11.0, false) + 24.0 <= free {
                name_left = self.text_right(link, name_left - 12.0, top + 20.0, 11.0, MUTED, false);
            }
        }
        let left = self.truncate(left, 11.0, false, name_left - PAD - 12.0);
        self.text(&left, PAD, top + 20.0, 11.0, MUTED, false);
    }
}

pub(super) const FOOTER_H: f32 = 32.0;

/// Height of `header` for this card, rule included.
pub(super) fn header_height(card: &SummaryCard) -> f32 {
    match &card.outcome {
        Outcome::Wipe(bosses) if !bosses.is_empty() => 85.0,
        _ => 67.0,
    }
}
