//! Text version of the group card: a Discord code block with padded columns.

use super::{Outcome, SummaryCard};

const NAME_W: usize = 12;
const DISCIPLINE_W: usize = 12;

fn clip(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(width - 1).collect();
    cut.push('…');
    cut
}

pub fn group_text(card: &SummaryCard) -> String {
    let time = baras_types::formatting::format_duration_u64(card.duration_secs.max(0) as u64);
    let mut out = format!("**{}** · {}", card.boss, card.subtitle);
    match &card.outcome {
        Outcome::Kill if card.ttk_pct > 0 => out.push_str(&format!(" · Kill Time {time} ({})", card.ttk_pct)),
        Outcome::Kill => out.push_str(&format!(" · Kill Time {time}")),
        Outcome::Wipe(bosses) => {
            out.push_str(&format!(" · Wipe {time}"));
            for (name, pct) in bosses {
                let pct = baras_types::formatting::format_pct_f32(*pct, card.european);
                out.push_str(&format!(" · {name} {pct}"));
            }
        }
    }

    // Value, then ` (NN)` or the same width in spaces so columns stay aligned
    let rated = |value: f64, pct: u8| {
        let badge = if pct > 0 { format!(" ({pct})") } else { String::new() };
        format!("{:>7}{badge:<6}", card.number(value))
    };
    out.push_str(&format!(
        "\n```\n{:<NAME_W$} {:<DISCIPLINE_W$} {:>7}{:6}{:>8}{:6}{:>7}{:6}{:>7}\n",
        "Player", "Discipline", "DPS", "", "Boss DPS", "", "EHPS", "", "DTPS"
    ));
    for player in card.sorted_players() {
        out.push_str(&format!(
            "{:<NAME_W$} {:<DISCIPLINE_W$} {} {}{}{}\n",
            clip(&player.name, NAME_W),
            clip(&player.discipline, DISCIPLINE_W),
            rated(player.dps, player.dps_pct),
            rated(player.boss_dps, player.boss_dps_pct),
            rated(player.ehps, player.ehps_pct),
            rated(player.dtps, player.dtps_pct).trim_end(),
        ));
    }
    let total = |f: fn(&super::CardPlayer) -> f64| card.number(card.players.iter().map(f).sum());
    out.push_str(&format!(
        "Raid DPS {} · Raid EHPS {}\n```",
        total(|p| p.dps),
        total(|p| p.ehps)
    ));
    if let Some(link) = &card.parsely_link {
        out.push('\n');
        out.push_str(link);
    }
    out
}
