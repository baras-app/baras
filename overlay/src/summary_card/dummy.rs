//! Dummy parse card: one player's training dummy numbers, as Parsely ranks them.

use baras_types::formatting::{format_decimal, format_duration_u64};

use super::draw::{BADGE_W, Canvas, FOOTER_H, MUTED, PAD, RULE, TEXT};
use super::{CardImage, DummyCard, number};
use crate::class_icons::get_discipline_icon;

const WIDTH: f32 = 520.0;
const HEADER_H: f32 = 67.0;
const STATS_H: f32 = 56.0;
const ICON: f32 = 36.0;

impl DummyCard {
    /// Label, value and percentile of the four ranked numbers beside the time
    pub(super) fn stats(&self) -> [(&'static str, String, u8); 4] {
        let pct = |v: f32| format!("{} %", format_decimal(v, 1, self.european));
        [
            ("DPS", number(self.dps as f64, self.european), self.dps_pct),
            ("CRIT RATE", pct(self.crit_pct), self.crit_pct_rating),
            ("CRIT DMG", pct(self.crit_damage_pct), self.crit_damage_rating),
            ("APM", format_decimal(self.apm, 1, self.european), self.apm_pct),
        ]
    }

    pub(super) fn time(&self) -> String {
        format_duration_u64(self.duration_secs.max(0) as u64)
    }
}

pub(super) fn render_dummy(card: &DummyCard) -> CardImage {
    let mut canvas = Canvas::new(WIDTH, HEADER_H + STATS_H + FOOTER_H);
    let right = WIDTH - PAD;

    // Time on the right, as on the boss cards
    let mut time_right = right;
    if card.ttk_pct > 0 && card.killed {
        canvas.badge(card.ttk_pct, right - BADGE_W, 33.0);
        time_right -= BADGE_W + 8.0;
    }
    let time_left = canvas.text_right(&card.time(), time_right, 36.0, 24.0, TEXT, true);
    let time_label = if card.killed { "KILL TIME" } else { "DURATION" };
    canvas.text_right(time_label, right, 52.0, 11.0, MUTED, false);

    // Who parsed, on what
    let mut name_x = PAD;
    if let Some(icon) = card.icon.as_deref().and_then(get_discipline_icon) {
        canvas.icon(icon, PAD, 16.0, ICON);
        name_x += ICON + 12.0;
    }
    let left_w = time_left - name_x - 16.0;
    let name = canvas.truncate(&card.player, 20.0, true, left_w);
    canvas.text(&name, name_x, 33.0, 20.0, TEXT, true);
    let subtitle = canvas.truncate(&card.subtitle, 12.0, false, left_w);
    canvas.text(&subtitle, name_x, 52.0, 12.0, MUTED, false);
    canvas.rule(HEADER_H - 1.0, RULE);

    let stats = card.stats();
    let cell = (WIDTH - 2.0 * PAD) / stats.len() as f32;
    for (i, (label, value, pct)) in stats.into_iter().enumerate() {
        let x = PAD + cell * i as f32;
        canvas.text(&value, x, HEADER_H + 22.0, 18.0, TEXT, true);
        let value_w = canvas.text_width(&value, 18.0, true);
        if pct > 0 && cell - value_w >= BADGE_W + 12.0 {
            canvas.badge(pct, x + value_w + 6.0, HEADER_H + 20.0);
        }
        canvas.text(label, x, HEADER_H + 40.0, 11.0, MUTED, false);
    }

    canvas.footer(HEADER_H + STATS_H, "", card.parsely_link.as_deref());
    canvas.finish()
}
