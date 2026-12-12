//! Shareable encounter summary cards, drawn off screen for pasting into Discord.

mod challenge;
mod draw;
mod group;
mod personal;
mod text;

use crate::class_icons::Role;

pub struct SummaryCard {
    pub boss: String,
    /// Operation, group size and difficulty, date: already joined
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
    /// Discipline icon file name, as on `RaidOverviewRow::class_icon`
    pub icon: Option<String>,
    pub role: Role,
    pub dps: f64,
    /// Damage per second dealt to boss NPCs
    pub boss_dps: f64,
    pub ehps: f64,
    pub dtps: f64,
    /// Percentiles; 0 = no badge
    pub dps_pct: u8,
    pub boss_dps_pct: u8,
    pub ehps_pct: u8,
    pub dtps_pct: u8,
}

/// One challenge window: who did how much of it.
pub struct ChallengeCard {
    /// Challenge name, with the window when there are several: "Burn Phase (2 of 3)"
    pub name: String,
    /// Boss and difficulty
    pub context: String,
    /// Date and how the pull ended: "Dec 11, 2026 · Kill 5:42"
    pub footer: String,
    pub total: i64,
    pub per_second: Option<f32>,
    pub duration_secs: f32,
    /// Columns the challenge's definition asks for
    pub show_total: bool,
    pub show_per_second: bool,
    pub show_percent: bool,
    pub color: Option<[u8; 3]>,
    pub players: Vec<ChallengePlayer>,
    pub european: bool,
}

pub struct ChallengePlayer {
    pub name: String,
    /// Discipline icon file name
    pub icon: Option<String>,
    pub value: i64,
    pub per_second: Option<f32>,
    pub percent: f32,
}

pub enum Card {
    Group(SummaryCard),
    /// One player's numbers from the pull, by name
    Personal(SummaryCard, String),
    Challenge(ChallengeCard),
}

impl Card {
    pub fn render(&self) -> CardImage {
        match self {
            Card::Group(card) => group::render_group(card),
            Card::Personal(card, player) => personal::render_personal(card, player),
            Card::Challenge(card) => challenge::render_challenge(card),
        }
    }

    /// Discord text: a header line and a code block.
    pub fn text(&self) -> String {
        match self {
            Card::Group(card) => text::group_text(card),
            Card::Personal(card, player) => text::personal_text(card, player),
            Card::Challenge(card) => text::challenge_text(card),
        }
    }

    /// What the card is about, for a file name.
    pub fn title(&self) -> &str {
        match self {
            Card::Group(card) | Card::Personal(card, _) => &card.boss,
            Card::Challenge(card) => &card.name,
        }
    }
}

/// Opaque RGBA, 4 bytes per pixel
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

    /// Whole number with thousands separators in the user's number format.
    fn number(&self, value: f64) -> String {
        number(value, self.european)
    }

    /// 1-based rank of `player` on their role's main number, among everyone.
    fn rank(&self, player: &CardPlayer) -> usize {
        let main = |p: &CardPlayer| if player.role == Role::Healer { p.ehps } else { p.dps };
        1 + self.players.iter().filter(|p| main(p) > main(player)).count()
    }

    fn time(&self) -> String {
        baras_types::formatting::format_duration_u64(self.duration_secs.max(0) as u64)
    }
}

fn number(value: f64, european: bool) -> String {
    let n = value.round() as i32;
    if n == 0 {
        return "0".to_string();
    }
    baras_types::formatting::format_thousands_eu(&baras_types::formatting::format_thousands(n), european)
}
