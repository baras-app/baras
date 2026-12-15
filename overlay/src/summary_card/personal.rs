//! Personal card: one player's numbers from a pull.

use super::draw::{BADGE_W, Canvas, DIM, FOOTER_H, MUTED, PAD, TEXT, header_height};
use super::{CardImage, SummaryCard};
use crate::class_icons::{Role, get_discipline_icon};

const WIDTH: f32 = 520.0;
const PLAYER_H: f32 = 64.0;
const STATS_H: f32 = 56.0;
const ICON: f32 = 36.0;

pub(super) fn render_personal(card: &SummaryCard, player: &str) -> CardImage {
    let header_h = header_height(card);
    let mut canvas = Canvas::new(WIDTH, header_h + PLAYER_H + STATS_H + FOOTER_H);
    let y = canvas.header(card);
    let Some(player) = card.players.iter().find(|p| p.name == player) else {
        canvas.footer(y + PLAYER_H + STATS_H, "", None);
        return canvas.finish();
    };

    // Who, and where they placed
    let mut name_x = PAD;
    if let Some(icon) = player.icon.as_deref().and_then(get_discipline_icon) {
        canvas.icon(icon, PAD, y + 16.0, ICON);
        name_x += ICON + 12.0;
    }
    let rank = format!("{} of {}", card.rank(player), card.players.len());
    let rank_left = canvas.text_right(&rank, WIDTH - PAD, y + 32.0, 18.0, TEXT, true);
    let rank_label = if player.role == Role::Healer {
        "EHPS RANK"
    } else {
        "DPS RANK"
    };
    canvas.text_right(rank_label, WIDTH - PAD, y + 48.0, 11.0, MUTED, false);
    let max_w = rank_left - name_x - 16.0;
    canvas.name_with_rating(
        &player.name,
        player.item_rating,
        name_x,
        y + 32.0,
        18.0,
        TEXT,
        true,
        max_w,
    );
    canvas.text(&player.discipline, name_x, y + 48.0, 12.0, MUTED, false);

    // Four numbers in equal cells; the off-role ones dimmed as on the group card
    let healer = player.role == Role::Healer;
    let stats = [
        ("DPS", player.dps, player.dps_pct, healer),
        ("BOSS DPS", player.boss_dps, player.boss_dps_pct, healer),
        ("EHPS", player.ehps, player.ehps_pct, !healer),
        ("DTPS", player.dtps, player.dtps_pct, false),
    ];
    let top = y + PLAYER_H;
    let cell = (WIDTH - 2.0 * PAD) / stats.len() as f32;
    for (i, (label, value, pct, off_role)) in stats.into_iter().enumerate() {
        let x = PAD + cell * i as f32;
        let value = card.number(value);
        canvas.text(&value, x, top + 22.0, 18.0, if off_role { DIM } else { TEXT }, true);
        if pct > 0 && cell - canvas.text_width(&value, 18.0, true) >= BADGE_W + 12.0 {
            let badge_x = x + canvas.text_width(&value, 18.0, true) + 6.0;
            canvas.badge(pct, badge_x, top + 20.0);
        }
        canvas.text(label, x, top + 40.0, 11.0, MUTED, false);
    }

    canvas.footer(top + STATS_H, "", card.parsely_link.as_deref());
    canvas.finish()
}
