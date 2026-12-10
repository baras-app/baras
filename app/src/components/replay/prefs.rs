//! Replay settings kept for the session, so they hold from one pull to the next

use dioxus::prelude::*;

#[derive(Clone)]
pub(super) struct Prefs {
    /// The user's choice for compact cards; None leaves it to how crowded a column is
    pub compact: Option<bool>,
    pub show_unnamed: bool,
    /// Range rings around the highlighted entity of the left column, and of the right
    pub show_rings: (bool, bool),
    pub show_cones: bool,
    /// Which meter boxes are over the map, in the order of `Metric::ALL`
    pub meters: [bool; 4],
    /// Meters show the last seconds instead of the whole fight so far
    pub recent: bool,
    /// The box of encounter timers and alerts is over the map
    pub timers: bool,
    pub speed: f64,
    /// Size of everything on the map (dots, names, boxes), as a multiple of the default
    pub ui_scale: f64,
    /// Name of the entity highlighted in each column of cards: ids change
    /// from pull to pull, names do not
    pub pick_left: Option<String>,
    pub pick_right: Option<String>,
    /// Names of the entities dimmed on the map (a huge static boss that does nothing)
    pub dimmed: Vec<String>,
}

pub(super) static PREFS: GlobalSignal<Prefs> = Signal::global(|| Prefs {
    compact: None,
    show_unnamed: false,
    show_rings: (false, false),
    show_cones: false,
    meters: [false; 4],
    recent: false,
    timers: true,
    speed: 1.0,
    ui_scale: 1.0,
    pick_left: None,
    pick_right: None,
    dimmed: Vec::new(),
});
