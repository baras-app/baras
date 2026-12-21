//! Shareable encounter summary cards, drawn off screen for pasting into Discord.

mod challenge;
mod draw;
mod dummy;
mod group;
mod personal;
mod run;
mod text;

use crate::class_icons::Role;

pub struct SummaryCard {
    pub boss: String,
    pub subtitle: String,
    pub outcome: Outcome,
    pub duration_secs: i64,
    /// Kill time percentile; 0 = unrated
    pub ttk_pct: u8,
    pub players: Vec<CardPlayer>,
    pub european: bool,
    pub parsely_link: Option<String>,
}

pub enum Outcome {
    Kill,
    /// Bosses still alive: (name, lowest health %)
    Wipe(Vec<(String, f32)>),
}

pub struct CardPlayer {
    pub name: String,
    pub discipline: String,
    pub icon: Option<String>,
    /// Logged at the pull's start (8.0+); None when hidden by the setting
    pub item_rating: Option<u16>,
    pub role: Role,
    pub dps: f64,
    pub boss_dps: f64,
    pub ehps: f64,
    pub dtps: f64,
    /// Percentiles; 0 = no badge
    pub dps_pct: u8,
    pub boss_dps_pct: u8,
    pub ehps_pct: u8,
    pub dtps_pct: u8,
}

pub struct ChallengeCard {
    /// Challenge name, with the window when there are several: "Burn Phase (2 of 3)"
    pub name: String,
    pub context: String,
    /// Date and how the pull ended: "Dec 11, 2026 · Kill 5:42"
    pub footer: String,
    pub total: i64,
    pub per_second: Option<f32>,
    pub duration_secs: f32,
    pub show_total: bool,
    pub show_per_second: bool,
    pub show_percent: bool,
    pub color: Option<[u8; 3]>,
    pub players: Vec<ChallengePlayer>,
    pub european: bool,
    pub parsely_link: Option<String>,
}

pub struct ChallengePlayer {
    pub name: String,
    pub icon: Option<String>,
    pub item_rating: Option<u16>,
    pub value: i64,
    pub per_second: Option<f32>,
    pub percent: f32,
    /// Parsely percentile; 0 = no badge
    pub pct: u8,
}

pub struct DummyCard {
    pub player: String,
    pub icon: Option<String>,
    pub item_rating: Option<u16>,
    pub subtitle: String,
    /// The dummy died; only kills are rated
    pub killed: bool,
    pub duration_secs: i64,
    pub dps: i64,
    pub apm: f32,
    pub crit_pct: f32,
    pub crit_damage_pct: f32,
    /// Percentiles; 0 = no badge
    pub ttk_pct: u8,
    pub dps_pct: u8,
    pub apm_pct: u8,
    pub crit_pct_rating: u8,
    pub crit_damage_rating: u8,
    pub european: bool,
    pub parsely_link: Option<String>,
}

pub struct RunCard {
    pub operation: String,
    pub subtitle: String,
    pub cleared: bool,
    pub kills: u32,
    /// 0 when the area's boss list is unknown
    pub bosses_total: u32,
    /// The run's clock at the final kill, or at the last pull's end
    pub elapsed_secs: i64,
    pub bosses: Vec<RunCardBoss>,
    pub players: Vec<RunCardPlayer>,
    /// Mean over the members, each at their last pull of the run with a rating
    pub avg_item_rating: Option<u16>,
    pub footer: String,
    pub european: bool,
    pub parsely_link: Option<String>,
}

pub struct RunCardPlayer {
    pub name: String,
    /// Every discipline played in the run, first played first:
    /// (role icon, discipline icon) file names
    pub specs: Vec<(String, String)>,
    /// Rating in their last pull of the run that logged one
    pub item_rating: Option<u16>,
}

pub struct RunCardBoss {
    pub name: String,
    pub pulls: u32,
    pub deaths: u32,
    pub result: BossResult,
}

pub enum BossResult {
    Kill(Option<i64>),
    Wipe(Option<f32>),
    Skipped,
}

pub enum Card {
    Group(SummaryCard),
    Run(RunCard),
    Dummy(DummyCard),
    Personal(SummaryCard, String),
    Challenge(ChallengeCard),
}

impl Card {
    pub fn render(&self) -> CardImage {
        match self {
            Card::Group(card) => group::render_group(card),
            Card::Personal(card, player) => personal::render_personal(card, player),
            Card::Challenge(card) => challenge::render_challenge(card),
            Card::Dummy(card) => dummy::render_dummy(card),
            Card::Run(card) => run::render_run(card),
        }
    }

    pub fn text(&self) -> String {
        match self {
            Card::Group(card) => text::group_text(card),
            Card::Personal(card, player) => text::personal_text(card, player),
            Card::Challenge(card) => text::challenge_text(card),
            Card::Dummy(card) => text::dummy_text(card),
            Card::Run(card) => text::run_text(card),
        }
    }

    pub fn link(&self) -> Option<&str> {
        match self {
            Card::Group(card) | Card::Personal(card, _) => card.parsely_link.as_deref(),
            Card::Challenge(card) => card.parsely_link.as_deref(),
            Card::Dummy(card) => card.parsely_link.as_deref(),
            Card::Run(card) => card.parsely_link.as_deref(),
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Card::Group(card) | Card::Personal(card, _) => &card.boss,
            Card::Challenge(card) => &card.name,
            Card::Dummy(card) => &card.player,
            Card::Run(card) => &card.operation,
        }
    }
}

pub struct CardImage {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl SummaryCard {
    /// DPS first, then healers, then tanks; each by its own main number.
    fn sorted_players(&self) -> Vec<&CardPlayer> {
        let rank = |p: &CardPlayer| match p.role {
            Role::Damage => 0,
            Role::Healer => 1,
            Role::Tank => 2,
        };
        let main = |p: &CardPlayer| if p.role == Role::Healer { p.ehps } else { p.dps };
        let mut players: Vec<&CardPlayer> = self.players.iter().collect();
        players.sort_by(|a, b| rank(a).cmp(&rank(b)).then(main(b).total_cmp(&main(a))));
        players
    }

    fn number(&self, value: f64) -> String {
        number(value, self.european)
    }

    fn rank(&self, player: &CardPlayer) -> usize {
        let main = |p: &CardPlayer| if player.role == Role::Healer { p.ehps } else { p.dps };
        1 + self.players.iter().filter(|p| main(p) > main(player)).count()
    }

    fn time(&self) -> String {
        baras_types::formatting::format_duration(self.duration_secs.max(0))
    }
}

fn number(value: f64, european: bool) -> String {
    let n = value.round() as i32;
    if n == 0 {
        return "0".to_string();
    }
    baras_types::formatting::format_thousands_eu(&baras_types::formatting::format_thousands(n), european)
}
