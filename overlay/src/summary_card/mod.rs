//! Shareable encounter summary cards, drawn off screen for pasting into Discord.

mod draw;
mod group;
mod text;

pub use group::render_group;
pub use text::group_text;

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
        let n = value.round() as i32;
        if n == 0 {
            return "0".to_string();
        }
        baras_types::formatting::format_thousands_eu(&baras_types::formatting::format_thousands(n), self.european)
    }
}
