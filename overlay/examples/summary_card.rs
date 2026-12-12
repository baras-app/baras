//! Renders sample summary cards to PNG files, for working on the layout without the app.
//!
//! Run with: cargo run -p baras-overlay --example summary_card -- <out_dir>

use baras_overlay::Role;
use baras_overlay::summary_card::{Card, CardPlayer, ChallengeCard, ChallengePlayer, Outcome, SummaryCard};
use baras_overlay::utils::encode_png;

#[allow(clippy::too_many_arguments)]
fn player(name: &str, discipline: &str, icon: &str, role: Role, dps: f64, ehps: f64, dtps: f64, pct: u8) -> CardPlayer {
    let healer = role == Role::Healer;
    CardPlayer {
        name: name.to_string(),
        discipline: discipline.to_string(),
        icon: (!icon.is_empty()).then(|| format!("{icon}.png")),
        role,
        dps,
        boss_dps: dps * 0.82,
        ehps,
        dtps,
        dps_pct: if healer { pct / 2 } else { pct },
        boss_dps_pct: if healer { pct / 3 } else { pct - 4 },
        ehps_pct: if healer { pct } else { 0 },
        dtps_pct: 100 - pct / 2,
    }
}

fn raid() -> Vec<CardPlayer> {
    vec![
        player(
            "Veyra",
            "Lightning",
            "lightning",
            Role::Damage,
            41_820.0,
            1_204.0,
            3_410.0,
            99,
        ),
        player("Korr", "Arsenal", "arsenal", Role::Damage, 39_115.0, 880.0, 3_902.0, 96),
        player(
            "Thessaly",
            "Hatred",
            "hatred",
            Role::Damage,
            37_640.0,
            2_310.0,
            4_120.0,
            88,
        ),
        player(
            "Jun",
            "Marksmanship",
            "marksmanship",
            Role::Damage,
            35_002.0,
            0.0,
            2_988.0,
            79,
        ),
        player(
            "Maro",
            "Corruption",
            "corruption",
            Role::Healer,
            2_140.0,
            19_870.0,
            3_115.0,
            95,
        ),
        player(
            "Ilse",
            "Medicine",
            "medicine",
            Role::Healer,
            3_005.0,
            17_430.0,
            3_640.0,
            64,
        ),
        player(
            "Bracken",
            "Immortal",
            "immortal",
            Role::Tank,
            12_480.0,
            1_950.0,
            14_220.0,
            82,
        ),
        player(
            "Oskar",
            "Darkness",
            "darkness",
            Role::Tank,
            11_930.0,
            2_480.0,
            13_870.0,
            18,
        ),
    ]
}

fn card(players: Vec<CardPlayer>) -> SummaryCard {
    SummaryCard {
        boss: "Dread Master Brontes".to_string(),
        subtitle: "The Dread Fortress · 8 Player Master · Dec 11, 2026".to_string(),
        outcome: Outcome::Kill,
        duration_secs: 342,
        ttk_pct: 97,
        players,
        european: false,
        parsely_link: None,
    }
}

fn samples() -> Vec<(&'static str, SummaryCard)> {
    let mut long_names = raid();
    long_names[0].name = "Veyrathenameless Of The Outer Rim Territories".to_string();
    long_names[1].discipline = "Innovative Ordnance Specialist Extraordinaire".to_string();
    long_names[2].name = "Thessalythesecondofhername".to_string();
    long_names[2].discipline = "Advanced Prototype".to_string();

    let mut unknown_class = raid();
    unknown_class[1].icon = None;
    unknown_class[1].discipline = String::new();
    unknown_class[4].icon = Some("nonsense.png".to_string());

    let mut sixteen = raid();
    sixteen.extend(raid().into_iter().map(|mut p| {
        p.name.push_str("ia");
        p.dps *= 0.93;
        p.ehps *= 0.9;
        p
    }));

    let mut unrated = raid();
    for p in &mut unrated {
        p.dps_pct = 0;
        p.ehps_pct = 0;
        p.boss_dps_pct = 0;
        p.dtps_pct = 0;
    }

    let wipe = |bosses: &[(&str, f32)]| Outcome::Wipe(bosses.iter().map(|(n, p)| (n.to_string(), *p)).collect());

    vec![
        ("kill", card(raid())),
        (
            "long_names",
            SummaryCard {
                boss: "The Extremely Long Named Boss Of The Dread Masters' Fortress".to_string(),
                ..card(long_names)
            },
        ),
        ("unknown_class", card(unknown_class)),
        (
            "sixteen",
            SummaryCard {
                subtitle: "The Dread Fortress · 16 Player Master · Dec 11, 2026".to_string(),
                european: true,
                ..card(sixteen)
            },
        ),
        (
            "unrated",
            SummaryCard {
                ttk_pct: 0,
                ..card(unrated)
            },
        ),
        (
            "wipe",
            SummaryCard {
                outcome: wipe(&[("Dread Master Brontes", 12.4)]),
                duration_secs: 190,
                ..card(raid())
            },
        ),
        (
            "multi_boss_wipe",
            SummaryCard {
                boss: "Dread Council".to_string(),
                subtitle: "The Dread Palace · 8 Player Master · Dec 11, 2026".to_string(),
                outcome: wipe(&[
                    ("Dread Master Bestia", 31.2),
                    ("Dread Master Tyrans", 44.0),
                    ("Dread Master Calphayus", 58.9),
                    ("Dread Master Raptus", 71.5),
                    ("Dread Master Brontes", 100.0),
                ]),
                duration_secs: 407,
                ..card(raid())
            },
        ),
    ]
}

fn challenge() -> ChallengeCard {
    let players: Vec<ChallengePlayer> = raid()
        .into_iter()
        .map(|p| ChallengePlayer {
            name: p.name,
            icon: p.icon,
            value: (p.dps * 47.0) as i64,
            per_second: Some(p.dps as f32),
            percent: (p.dps / 1_831.32) as f32,
        })
        .collect();
    ChallengeCard {
        name: "Burn Phase (2 of 3)".to_string(),
        context: "Dread Master Brontes · 8 Player Master".to_string(),
        footer: "Dec 11, 2026 · Kill 5:42".to_string(),
        total: players.iter().map(|p| p.value).sum(),
        per_second: Some(183_132.0),
        duration_secs: 47.0,
        show_total: true,
        show_per_second: true,
        show_percent: true,
        color: None,
        players,
        european: false,
    }
}

fn main() {
    let out_dir = std::env::args().nth(1).expect("usage: summary_card <out_dir>");
    std::fs::create_dir_all(&out_dir).expect("create output directory");
    let mut cards: Vec<(&str, Card)> = samples()
        .into_iter()
        .map(|(name, card)| (name, Card::Group(card)))
        .collect();
    cards.push(("personal", Card::Personal(card(raid()), "Veyra".to_string())));
    cards.push(("personal_healer", Card::Personal(card(raid()), "Maro".to_string())));
    cards.push((
        "personal_wipe",
        Card::Personal(
            SummaryCard {
                outcome: Outcome::Wipe(vec![("Dread Master Brontes".to_string(), 12.4)]),
                ..card(raid())
            },
            "Bracken".to_string(),
        ),
    ));
    cards.push(("challenge", Card::Challenge(challenge())));
    cards.push((
        "challenge_total_only",
        Card::Challenge(ChallengeCard {
            name: "Orb Damage".to_string(),
            per_second: None,
            show_per_second: false,
            show_percent: false,
            color: Some([0xc0, 0xa0, 0xdc]),
            ..challenge()
        }),
    ));
    for (name, card) in cards {
        if matches!(name, "kill" | "personal" | "challenge") {
            println!("{}\n", card.text());
        }
        let image = card.render();
        let png = encode_png(image.width, image.height, image.rgba).expect("encode PNG");
        let path = format!("{out_dir}/{name}.png");
        std::fs::write(&path, png).expect("write PNG");
        println!("{path}");
    }
}
