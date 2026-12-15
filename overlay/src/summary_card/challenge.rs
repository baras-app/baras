//! Challenge card: one challenge window, one row per player.

use super::draw::{BADGE_W, Canvas, FOOTER_H, MUTED, PAD, ROW_RULE, RULE, TEXT};
use super::{CardImage, ChallengeCard};
use crate::class_icons::get_discipline_icon;
use baras_types::formatting::{format_compact, format_duration, format_pct_f32};

const WIDTH: f32 = 520.0;
const HEADER_H: f32 = 67.0;
const COLUMNS_H: f32 = 26.0;
const ROW_H: f32 = 26.0;
const ICON: f32 = 20.0;
const COLUMN_W: f32 = 78.0;
/// Share bars when the challenge has no color of its own
const BAR: [u8; 3] = [0x4a, 0x9e, 0xff];

pub(super) fn render_challenge(card: &ChallengeCard) -> CardImage {
    let eu = card.european;
    let mut canvas = Canvas::new(
        WIDTH,
        HEADER_H + COLUMNS_H + ROW_H * card.players.len() as f32 + FOOTER_H,
    );
    let right = WIDTH - PAD;

    // The headline number is the rate when the challenge has one
    let (headline, label) = match card.per_second {
        Some(ps) => (format!("{}/s", format_compact(ps as i64, eu)), "PER SECOND"),
        None => (format_compact(card.total, eu), "TOTAL"),
    };
    let headline_left = canvas.text_right(&headline, right, 36.0, 24.0, TEXT, true);
    canvas.text_right(label, right, 52.0, 11.0, MUTED, false);
    let left_w = headline_left - PAD - 16.0;
    let name = canvas.truncate(&card.name, 20.0, true, left_w);
    canvas.text(&name, PAD, 33.0, 20.0, TEXT, true);
    let context = format!("{} · {}", card.context, format_duration(card.duration_secs as i64));
    let context = canvas.truncate(&context, 12.0, false, left_w);
    canvas.text(&context, PAD, 52.0, 12.0, MUTED, false);
    canvas.rule(HEADER_H - 1.0, RULE);

    // Columns, rightmost first
    let columns: Vec<&str> = [
        (card.show_percent, "%"),
        (card.show_total, "TOTAL"),
        (card.show_per_second, "/S"),
    ]
    .into_iter()
    .filter_map(|(shown, label)| shown.then_some(label))
    .collect();
    // Percentile badges take the right edge when anyone is rated
    let rated = card.players.iter().any(|p| p.pct > 0);
    let values_right = if rated { right - BADGE_W - 8.0 } else { right };
    let column_right = |i: usize| values_right - COLUMN_W * i as f32;
    let mut y = HEADER_H;
    canvas.text("PLAYER", PAD, y + 17.0, 11.0, MUTED, true);
    for (i, label) in columns.iter().enumerate() {
        canvas.text_right(label, column_right(i), y + 17.0, 11.0, MUTED, true);
    }
    y += COLUMNS_H;

    let name_x = PAD + ICON + 8.0;
    let name_max = column_right(columns.len()) - name_x;
    let top_share = card.players.iter().map(|p| p.percent).fold(0.0, f32::max);
    for player in &card.players {
        canvas.rule(y, ROW_RULE);
        // The leader's bar spans the row; the rest scale to it
        if top_share > 0.0 {
            let w = WIDTH * player.percent / top_share;
            canvas.tint(0.0, y + 1.0, w, ROW_H - 1.0, card.color.unwrap_or(BAR), 34);
        }
        let baseline = y + 18.0;
        if let Some(icon) = player.icon.as_deref().and_then(get_discipline_icon) {
            canvas.icon(icon, PAD, y + (ROW_H - ICON) / 2.0 + 0.5, ICON);
        }
        canvas.name_with_rating(
            &player.name,
            player.item_rating,
            name_x,
            baseline,
            13.0,
            TEXT,
            false,
            name_max,
        );
        for (i, label) in columns.iter().enumerate() {
            let value = match *label {
                "%" => format_pct_f32(player.percent, eu),
                "TOTAL" => format_compact(player.value, eu),
                _ => player
                    .per_second
                    .map(|ps| format_compact(ps as i64, eu))
                    .unwrap_or_default(),
            };
            canvas.text_right(&value, column_right(i), baseline, 13.0, TEXT, false);
        }
        if player.pct > 0 {
            canvas.badge(player.pct, right - BADGE_W, baseline);
        }
        y += ROW_H;
    }

    canvas.footer(y, &card.footer, card.parsely_link.as_deref());
    canvas.finish()
}
