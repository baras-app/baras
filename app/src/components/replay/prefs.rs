use dioxus::prelude::*;

#[derive(Clone)]
pub(super) struct Prefs {
    /// None leaves it to how crowded a column is
    pub compact: Option<bool>,
    pub show_unnamed: bool,
    pub show_rings: (bool, bool),
    pub show_cones: bool,
    pub meters: [bool; 4],
    pub recent: bool,
    pub timers: bool,
    pub speed: f64,
    pub ui_scale: f64,
    /// Ids change from pull to pull, names do not
    pub pick_left: Option<String>,
    pub pick_right: Option<String>,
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
