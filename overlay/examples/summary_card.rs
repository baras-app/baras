//! Renders sample summary cards to PNG files, for working on the layout without the app.
//!
//! Run with: cargo run -p baras-overlay --example summary_card -- <out_dir>

use baras_overlay::Role;
use baras_overlay::summary_card::{
    BossResult, Card, CardPlayer, ChallengeCard, ChallengePlayer, DummyCard, Outcome, RunCard, RunCardBoss,
    RunCardPlayer, SummaryCard,
};
use baras_overlay::utils::encode_png;

#[allow(clippy::too_many_arguments)]
fn player(name: &str, discipline: &str, icon: &str, role: Role, dps: f64, ehps: f64, dtps: f64, pct: u8) -> CardPlayer {
    let healer = role == Role::Healer;
    CardPlayer {
        name: name.to_string(),
        discipline: discipline.to_string(),
        icon: (!icon.is_empty()).then(|| format!("{icon}.png")),
        // One player without a rating, as on a pre-8.0 log
        item_rating: (name != "Jun").then_some(330 + u16::from(pct % 16)),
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
        parsely_link: Some("https://parsely.io/parser/view/1234567/3".to_string()),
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
            item_rating: p.item_rating,
            value: (p.dps * 47.0) as i64,
            per_second: Some(p.dps as f32),
            percent: (p.dps / 1_831.32) as f32,
            pct: p.dps_pct,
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
        parsely_link: Some("https://parsely.io/parser/view/1234567/3".to_string()),
    }
}

fn boss(name: &str, pulls: u32, deaths: u32, result: BossResult) -> RunCardBoss {
    RunCardBoss {
        name: name.to_string(),
        pulls,
        deaths,
        result,
    }
}

fn run() -> RunCard {
    RunCard {
        operation: "The Dread Fortress".to_string(),
        subtitle: "8 Player Master · Dec 11, 2026".to_string(),
        cleared: false,
        kills: 3,
        bosses_total: 5,
        elapsed_secs: 6_312,
        bosses: vec![
            boss("Nefra, Who Bars the Way", 1, 0, BossResult::Kill(Some(402))),
            boss("Gate Commander Draxus", 4, 19, BossResult::Kill(Some(2_655))),
            boss("Grob'thok, Who Feeds the Forge", 2, 7, BossResult::Kill(Some(3_580))),
            boss("Corruptor Zero", 6, 31, BossResult::Wipe(Some(23.4))),
            boss("Dread Master Brontes", 0, 0, BossResult::Skipped),
        ],
        players: raid()
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let role = |r: Role| match r {
                    Role::Tank => "icon_tank.png",
                    Role::Healer => "icon_heal.png",
                    Role::Damage => "icon_dps.png",
                };
                let mut specs = vec![(role(p.role).to_string(), p.icon.clone().unwrap_or_default())];
                // One player swapped to healing, one played three specs
                if i == 3 {
                    specs.push(("icon_heal.png".to_string(), "corruption.png".to_string()));
                }
                if i == 6 {
                    specs.push(("icon_dps.png".to_string(), "hatred.png".to_string()));
                    specs.push(("icon_dps.png".to_string(), "deception.png".to_string()));
                }
                RunCardPlayer {
                    name: if i == 0 {
                        "Veyrathenameless Of The Outer Rim".to_string()
                    } else {
                        p.name
                    },
                    specs,
                    item_rating: p.item_rating,
                }
            })
            .collect(),
        avg_item_rating: Some(338),
        footer: "13 pulls · 57 deaths · Boss Combat 48:12".to_string(),
        european: false,
        parsely_link: Some("https://parsely.io/parser/view/1234567".to_string()),
    }
}

fn dummy() -> DummyCard {
    DummyCard {
        player: "Veyra".to_string(),
        icon: Some("lightning.png".to_string()),
        item_rating: Some(344),
        subtitle: "Lightning · 6.50M Dummy · Dec 11, 2026".to_string(),
        killed: true,
        duration_secs: 208,
        dps: 31_204,
        apm: 45.1,
        crit_pct: 41.2,
        crit_damage_pct: 63.0,
        ttk_pct: 92,
        dps_pct: 96,
        apm_pct: 61,
        crit_pct_rating: 48,
        crit_damage_rating: 100,
        european: false,
        parsely_link: Some("https://parsely.io/parser/view/1234567/3".to_string()),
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
    cards.push(("dummy", Card::Dummy(dummy())));
    cards.push((
        "dummy_unfinished",
        Card::Dummy(DummyCard {
            player: "Bracken Of The Long Name Here".to_string(),
            killed: false,
            duration_secs: 95,
            ttk_pct: 0,
            dps_pct: 0,
            apm_pct: 0,
            crit_pct_rating: 0,
            crit_damage_rating: 0,
            ..dummy()
        }),
    ));
    cards.push(("run", Card::Run(run())));
    cards.push((
        "run_cleared",
        Card::Run(RunCard {
            operation: "Hammer Station".to_string(),
            subtitle: "Master · Dec 11, 2026".to_string(),
            cleared: true,
            kills: 3,
            bosses_total: 3,
            elapsed_secs: 842,
            bosses: vec![
                boss("DN-314 Tunneler", 1, 0, BossResult::Kill(Some(190))),
                boss("Vorgan the Volcano", 1, 1, BossResult::Kill(Some(512))),
                boss("Battlelord Kreshan", 1, 0, BossResult::Kill(Some(842))),
            ],
            players: Vec::new(),
            avg_item_rating: None,
            footer: "3 pulls · 1 death · Boss Combat 4:31".to_string(),
            european: false,
            parsely_link: None,
        }),
    ));
    for (name, card) in cards {
        if matches!(name, "kill" | "personal" | "challenge" | "dummy" | "run") {
            println!("{}\n", card.text());
        }
        let image = card.render();
        let png = encode_png(image.width, image.height, image.rgba).expect("encode PNG");
        let path = format!("{out_dir}/{name}.png");
        std::fs::write(&path, png).expect("write PNG");
        println!("{path}");
    }
}
