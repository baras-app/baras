//! Text version of the group card: a Discord code block with padded columns.

use super::{BossResult, ChallengeCard, DummyCard, Outcome, RunCard, SummaryCard};
use baras_types::formatting::{format_compact, format_duration, format_pct_f32};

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

/// `subtitle · Kill Time 5:42 (97)`, or the wipe with each boss's health.
fn outcome_line(card: &SummaryCard) -> String {
    let time = card.time();
    let mut out = card.subtitle.clone();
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

    out
}

pub(super) fn group_text(card: &SummaryCard) -> String {
    let mut out = format!("**{}** · {}", card.boss, outcome_line(card));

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

pub(super) fn personal_text(card: &SummaryCard, player: &str) -> String {
    let Some(p) = card.players.iter().find(|p| p.name == player) else {
        return String::new();
    };
    let rated = |label: &str, value: f64, pct: u8| {
        let badge = if pct > 0 { format!(" ({pct})") } else { String::new() };
        format!("{label} {}{badge}", card.number(value))
    };
    let mut out = format!(
        "**{}** ({}) · {} · {}\n```\n",
        p.name,
        p.discipline,
        card.boss,
        outcome_line(card)
    );
    out.push_str(&rated("DPS", p.dps, p.dps_pct));
    out.push_str(&format!(" · {}\n", rated("Boss DPS", p.boss_dps, p.boss_dps_pct)));
    out.push_str(&rated("EHPS", p.ehps, p.ehps_pct));
    out.push_str(&format!(" · {}\n", rated("DTPS", p.dtps, p.dtps_pct)));
    let metric = if p.role == crate::class_icons::Role::Healer {
        "EHPS"
    } else {
        "DPS"
    };
    out.push_str(&format!(
        "{metric} Rank {} of {}\n```",
        card.rank(p),
        card.players.len()
    ));
    if let Some(link) = &card.parsely_link {
        out.push('\n');
        out.push_str(link);
    }
    out
}

pub(super) fn challenge_text(card: &ChallengeCard) -> String {
    let eu = card.european;
    let headline = match card.per_second {
        Some(ps) => format!("{}/s", format_compact(ps as i64, eu)),
        None => format_compact(card.total, eu),
    };
    let mut out = format!(
        "**{}** · {headline} · {} · {} · {}\n```\n{:<NAME_W$}",
        card.name,
        format_duration(card.duration_secs as i64),
        card.context,
        card.footer,
        "Player"
    );
    let columns = [
        (card.show_per_second, "/s"),
        (card.show_total, "Total"),
        (card.show_percent, "%"),
    ];
    for (_, label) in columns.iter().filter(|(shown, _)| *shown) {
        out.push_str(&format!(" {label:>8}"));
    }
    for p in &card.players {
        out.push_str(&format!("\n{:<NAME_W$}", clip(&p.name, NAME_W)));
        if card.show_per_second {
            let ps = p.per_second.map(|ps| format_compact(ps as i64, eu)).unwrap_or_default();
            out.push_str(&format!(" {ps:>8}"));
        }
        if card.show_total {
            out.push_str(&format!(" {:>8}", format_compact(p.value, eu)));
        }
        if card.show_percent {
            out.push_str(&format!(" {:>8}", format_pct_f32(p.percent, eu)));
        }
    }
    out.push_str("\n```");
    out
}

pub(super) fn dummy_text(card: &DummyCard) -> String {
    let rated = |(label, value, pct): &(&str, String, u8)| {
        let badge = if *pct > 0 { format!(" ({pct})") } else { String::new() };
        format!("{label} {value}{badge}")
    };
    let time_label = if card.killed { "Kill Time" } else { "Duration" };
    let time = rated(&(time_label, card.time(), card.ttk_pct));
    let stats = card.stats();
    let out = format!(
        "**{}** · {} · {time}\n```\n{} · {}\n{} · {}\n```",
        card.player,
        card.subtitle,
        rated(&stats[0]),
        rated(&stats[3]),
        rated(&("Crit Rate", stats[1].1.clone(), stats[1].2)),
        rated(&("Crit Dmg", stats[2].1.clone(), stats[2].2)),
    );
    with_link(out, card.parsely_link.as_deref())
}

fn with_link(mut out: String, link: Option<&str>) -> String {
    if let Some(link) = link {
        out.push('\n');
        out.push_str(link);
    }
    out
}

pub(super) fn run_text(card: &RunCard) -> String {
    let mut out = format!(
        "**{}** · {} · {} · {} {}\n```\n",
        card.operation,
        card.subtitle,
        if card.cleared {
            "Cleared".to_string()
        } else {
            card.progress()
        },
        if card.cleared { "Clear Time" } else { "Run Time" },
        format_duration(card.elapsed_secs),
    );
    for boss in &card.bosses {
        let pulls = match boss.result {
            BossResult::Skipped => String::new(),
            _ if boss.pulls == 1 => "1 pull".to_string(),
            _ => format!("{} pulls", boss.pulls),
        };
        out.push_str(&format!(
            "{:<22} {:<16} {pulls}\n",
            clip(&boss.name, 22),
            card.result(&boss.result)
        ));
    }
    let names: Vec<&str> = card.roster().iter().map(|p| p.name.as_str()).collect();
    if !names.is_empty() {
        out.push_str(&format!("Players: {}\n", names.join(", ")));
    }
    out.push_str(&format!("```\n{}", card.footer));
    with_link(out, card.parsely_link.as_deref())
}
