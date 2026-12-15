//! Group card: the whole raid, one row per player.

use super::draw::{BADGE_W, Canvas, DIM, FOOTER_H, MUTED, PAD, ROW_RULE, TEXT, header_height};
use super::{CardImage, SummaryCard};
use crate::class_icons::{Role, get_discipline_icon};

const WIDTH: f32 = 640.0;
const COLUMNS_H: f32 = 26.0;
const ROW_H: f32 = 26.0;
const ICON: f32 = 20.0;

// Right edges of the three numbers; each keeps a badge slot after it
const DTPS_RIGHT: f32 = WIDTH - PAD - BADGE_W - 6.0;
const EHPS_RIGHT: f32 = DTPS_RIGHT - 74.0 - BADGE_W;
const BOSS_RIGHT: f32 = EHPS_RIGHT - 74.0 - BADGE_W;
const DPS_RIGHT: f32 = BOSS_RIGHT - 70.0 - BADGE_W;
const NAME_X: f32 = PAD + ICON + 8.0;
const NAME_MAX: f32 = DPS_RIGHT - 64.0 - NAME_X;

pub(super) fn render_group(card: &SummaryCard) -> CardImage {
    let players = card.sorted_players();
    let header_h = header_height(card);
    let mut canvas = Canvas::new(WIDTH, header_h + COLUMNS_H + ROW_H * players.len() as f32 + FOOTER_H);

    let mut y = canvas.header(card);
    canvas.text("PLAYER", PAD, y + 17.0, 11.0, MUTED, true);
    for (label, right) in [
        ("DPS", DPS_RIGHT),
        ("BOSS DPS", BOSS_RIGHT),
        ("EHPS", EHPS_RIGHT),
        ("DTPS", DTPS_RIGHT),
    ] {
        canvas.text_right(label, right, y + 17.0, 11.0, MUTED, true);
    }
    y += COLUMNS_H;

    for player in &players {
        canvas.rule(y, ROW_RULE);
        let baseline = y + 18.0;
        if let Some(icon) = player.icon.as_deref().and_then(get_discipline_icon) {
            canvas.icon(icon, PAD, y + (ROW_H - ICON) / 2.0 + 0.5, ICON);
        }
        canvas.name_with_rating(
            &player.name,
            player.item_rating,
            NAME_X,
            baseline,
            13.0,
            TEXT,
            false,
            NAME_MAX,
        );

        let healer = player.role == Role::Healer;
        let shade = |off_role: bool| if off_role { DIM } else { TEXT };
        canvas.text_right(
            &card.number(player.dps),
            DPS_RIGHT,
            baseline,
            13.0,
            shade(healer),
            false,
        );
        canvas.text_right(
            &card.number(player.boss_dps),
            BOSS_RIGHT,
            baseline,
            13.0,
            shade(healer),
            false,
        );
        canvas.text_right(
            &card.number(player.ehps),
            EHPS_RIGHT,
            baseline,
            13.0,
            shade(!healer),
            false,
        );
        canvas.text_right(&card.number(player.dtps), DTPS_RIGHT, baseline, 13.0, TEXT, false);
        if player.dps_pct > 0 {
            canvas.badge(player.dps_pct, DPS_RIGHT + 6.0, baseline);
        }
        if player.boss_dps_pct > 0 {
            canvas.badge(player.boss_dps_pct, BOSS_RIGHT + 6.0, baseline);
        }
        if player.ehps_pct > 0 {
            canvas.badge(player.ehps_pct, EHPS_RIGHT + 6.0, baseline);
        }
        if player.dtps_pct > 0 {
            canvas.badge(player.dtps_pct, DTPS_RIGHT + 6.0, baseline);
        }
        y += ROW_H;
    }

    let total = |f: fn(&super::CardPlayer) -> f64| card.number(card.players.iter().map(f).sum());
    let totals = format!("Raid DPS {} · Raid EHPS {}", total(|p| p.dps), total(|p| p.ehps));
    canvas.footer(y, &totals, card.parsely_link.as_deref());
    canvas.finish()
}
