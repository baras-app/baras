//! Run card: one operation or flashpoint run, one row per boss.

use baras_types::formatting::{format_duration, format_pct_f32};

use super::draw::{Canvas, DIM, FOOTER_H, KILL, MUTED, PAD, ROW_RULE, RULE, TEXT, WIPE};
use super::{BossResult, CardImage, RunCard, RunCardPlayer};
use crate::class_icons::{get_discipline_icon, get_role_icon};

const WIDTH: f32 = 560.0;
const HEADER_H: f32 = 67.0;
const COLUMNS_H: f32 = 26.0;
const ROW_H: f32 = 26.0;

// Right edges of the number columns; the result starts at its own left edge
const DEATHS_RIGHT: f32 = WIDTH - PAD;
const RESULT_X: f32 = DEATHS_RIGHT - 190.0;
const PULLS_RIGHT: f32 = RESULT_X - 28.0;
const NAME_MAX: f32 = PULLS_RIGHT - 56.0 - PAD;

// The roster: players two to a line, each with every spec played
const ROSTER_ROW_H: f32 = 24.0;
const ROSTER_COLS: usize = 2;
const ROSTER_COL_W: f32 = (WIDTH - 2.0 * PAD) / ROSTER_COLS as f32;
const ROLE_ICON: f32 = 14.0;
const ICON: f32 = 18.0;

impl RunCard {
    /// "Cleared", or the bosses killed out of the total
    pub(super) fn progress(&self) -> String {
        match (self.cleared, self.bosses_total) {
            (true, _) => "CLEARED".to_string(),
            (false, 0) => format!("{} KILLED", self.kills),
            (false, total) => format!("{}/{total}", self.kills),
        }
    }

    pub(super) fn result(&self, boss: &BossResult) -> String {
        match boss {
            BossResult::Kill(Some(secs)) => format!("Kill at {}", format_duration(*secs)),
            BossResult::Kill(None) => "Kill".to_string(),
            BossResult::Wipe(Some(pct)) => format!("Best {}", format_pct_f32(*pct, self.european)),
            BossResult::Wipe(None) => "No kill".to_string(),
            BossResult::Skipped => "Not pulled".to_string(),
        }
    }

    /// Tanks, healers, then damage by the first spec played; by name within a role.
    pub(super) fn roster(&self) -> Vec<&RunCardPlayer> {
        let rank = |p: &RunCardPlayer| match p.specs.first().map(|(role, _)| role.as_str()) {
            Some("icon_tank.png") => 0,
            Some("icon_heal.png") => 1,
            _ => 2,
        };
        let mut players: Vec<_> = self.players.iter().collect();
        players.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
        players
    }

    pub(super) fn time_label(&self) -> &'static str {
        if self.cleared { "CLEAR TIME" } else { "RUN TIME" }
    }
}

pub(super) fn render_run(card: &RunCard) -> CardImage {
    let rows = card.bosses.len() as f32;
    let roster = card.roster();
    let roster_h = if roster.is_empty() {
        0.0
    } else {
        COLUMNS_H + ROSTER_ROW_H * roster.len().div_ceil(ROSTER_COLS) as f32 + 4.0
    };
    let mut canvas = Canvas::new(WIDTH, HEADER_H + COLUMNS_H + ROW_H * rows + roster_h + FOOTER_H);
    let right = WIDTH - PAD;

    let time_left = canvas.text_right(&format_duration(card.elapsed_secs), right, 36.0, 24.0, TEXT, true);
    canvas.text_right(card.time_label(), right, 52.0, 11.0, MUTED, false);

    // The progress reads as part of the title: "Dxun CLEARED"
    let tag = card.progress();
    let tag_w = canvas.text_width(&tag, 11.0, true) + 14.0;
    let left_w = time_left - PAD - 16.0;
    let name = canvas.truncate(&card.operation, 20.0, true, left_w - tag_w - 10.0);
    canvas.text(&name, PAD, 33.0, 20.0, TEXT, true);
    let tag_x = PAD + canvas.text_width(&name, 20.0, true) + 10.0;
    canvas.pill(&tag, tag_x, 31.0, tag_w, if card.cleared { KILL } else { WIPE });
    let subtitle = match card.avg_item_rating {
        Some(r) => format!("{} · Avg Item Rating {r}", card.subtitle),
        None => card.subtitle.clone(),
    };
    let subtitle = canvas.truncate(&subtitle, 12.0, false, left_w);
    canvas.text(&subtitle, PAD, 52.0, 12.0, MUTED, false);
    canvas.rule(HEADER_H - 1.0, RULE);

    let mut y = HEADER_H;
    canvas.text("BOSS", PAD, y + 17.0, 11.0, MUTED, true);
    canvas.text_right("PULLS", PULLS_RIGHT, y + 17.0, 11.0, MUTED, true);
    canvas.text("RESULT", RESULT_X, y + 17.0, 11.0, MUTED, true);
    canvas.text_right("DEATHS", DEATHS_RIGHT, y + 17.0, 11.0, MUTED, true);
    y += COLUMNS_H;

    for boss in &card.bosses {
        canvas.rule(y, ROW_RULE);
        let baseline = y + 18.0;
        let skipped = matches!(boss.result, BossResult::Skipped);
        let shade = if skipped { DIM } else { TEXT };
        let name = canvas.truncate(&boss.name, 13.0, false, NAME_MAX);
        canvas.text(&name, PAD, baseline, 13.0, shade, false);
        let count = |n: u32| if skipped { "-".to_string() } else { n.to_string() };
        canvas.text_right(&count(boss.pulls), PULLS_RIGHT, baseline, 13.0, shade, false);
        let result_color = match boss.result {
            BossResult::Kill(_) => KILL,
            BossResult::Wipe(_) => WIPE,
            BossResult::Skipped => DIM,
        };
        canvas.text(
            &card.result(&boss.result),
            RESULT_X,
            baseline,
            13.0,
            result_color,
            false,
        );
        canvas.text_right(&count(boss.deaths), DEATHS_RIGHT, baseline, 13.0, shade, false);
        y += ROW_H;
    }

    if !roster.is_empty() {
        canvas.rule(y, RULE);
        canvas.text("PLAYERS", PAD, y + 17.0, 11.0, MUTED, true);
        y += COLUMNS_H;
        for line in roster.chunks(ROSTER_COLS) {
            for (i, player) in line.iter().enumerate() {
                let left = PAD + ROSTER_COL_W * i as f32;
                let mut x = left;
                for (role, discipline) in &player.specs {
                    if let Some(icon) = get_role_icon(role) {
                        canvas.icon(icon, x, y + (ROSTER_ROW_H - ROLE_ICON) / 2.0, ROLE_ICON);
                    }
                    x += ROLE_ICON + 3.0;
                    if let Some(icon) = get_discipline_icon(discipline) {
                        canvas.icon(icon, x, y + (ROSTER_ROW_H - ICON) / 2.0, ICON);
                    }
                    x += ICON + 6.0;
                }
                let max_w = left + ROSTER_COL_W - x - 12.0;
                canvas.name_with_rating(
                    &player.name,
                    player.item_rating,
                    x + 2.0,
                    y + 17.0,
                    13.0,
                    TEXT,
                    false,
                    max_w,
                );
            }
            y += ROSTER_ROW_H;
        }
        y += 4.0;
    }

    canvas.footer(y, &card.footer, card.parsely_link.as_deref());
    canvas.finish()
}
