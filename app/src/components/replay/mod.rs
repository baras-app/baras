//! Replay tab: the fight played back on a canvas, with a card per player and
//! per enemy showing health, effects, target and cast at the playback time.

mod canvas;
mod card_view;
mod controls;
mod entity_card;
mod floating;
mod focus_card;
mod loaded;
mod map_prompt;
mod map_tabs;
mod meter;
mod prefs;
mod timeline;
mod timer_log;
mod timers;

use std::rc::Rc;

use dioxus::prelude::*;

use baras_types::{MapDefinition, PhaseSegment, PvpFaction, ReplayEntityKind, ReplayTimers};

use crate::api;
use crate::components::class_icons::get_class_icon;
use crate::components::enemy_views::{LoadFailed, loading};
pub(crate) use canvas::{DotMeta, Player};
use controls::Controls;
use entity_card::EntityCard;
use floating::WRAP_ID;
use focus_card::FocusCard;
pub(crate) use loaded::{Loaded, Role};
pub use map_prompt::MapPrompt;
use map_tabs::MapTabs;
use meter::{Metric, RaidMeter};
use prefs::PREFS;
use timer_log::TimerLog;
use timers::{TimerBox, use_timer_replay};

const CANVAS_ID: &str = "replay-canvas";
/// Wait before loading a newly selected encounter's fight
const LOAD_DEBOUNCE_MS: u32 = 150;
/// A jump to a death lands this long before it
const DEATH_LEAD_SECS: f32 = 5.0;
/// Heights a column of cards is judged by (they follow `replay.css`): its
/// title, a full card with the gap under it, and what the selected card adds
const CARDS_TITLE_PX: f64 = 22.0;
const FULL_CARD_PX: f64 = 152.0;
const SELECTED_EXTRA_PX: f64 = 62.0;

/// Whether a column this tall shows that many full cards without scrolling
fn fits(cards: usize, column_px: f64) -> bool {
    column_px <= 0.0 || CARDS_TITLE_PX + cards as f64 * FULL_CARD_PX + SELECTED_EXTRA_PX <= column_px
}

/// Shared by the canvas, the controls and the cards of one mounted replay
#[derive(Clone)]
struct ReplayState {
    loaded: Rc<Loaded>,
    time: Signal<f32>,
    playing: Signal<bool>,
    highlight: Signal<Picks>,
    player: Signal<Option<Rc<Player>>>,
    maps: Signal<Vec<MapDefinition>>,
    /// Map entry on the canvas right now
    shown_map: Signal<Option<usize>>,
    /// Map entry the user pinned; None follows the raid
    pinned_map: Signal<Option<usize>>,
    /// Zoom, set by the slider or the mouse wheel
    scale: Signal<f64>,
    /// Playback speed, as a multiple of real time
    speed: Signal<f64>,
    /// Size of everything on the map (dots, names, boxes), as a multiple of the default
    ui_scale: Signal<f64>,
    /// Cards show only health, target and cast, except the highlighted one
    compact: Signal<Option<bool>>,
    /// A column of cards is too short for full cards (what compact follows until the user chooses)
    crowded: Signal<bool>,
    /// Whether NPCs with no name (invisible mechanic helpers) are shown
    show_unnamed: Signal<bool>,
    /// Range rings around the highlighted entity of the left column and of the
    /// right, and a cone in front of bosses
    show_rings: Signal<(bool, bool)>,
    show_cones: Signal<bool>,
    /// Entities dimmed on the map, from their card
    dimmed: Signal<Vec<i64>>,
    /// Which meter boxes are over the map, in the order of `Metric::ALL`
    meters: Signal<[bool; 4]>,
    /// Meters show the last seconds instead of the whole fight so far
    recent: Signal<bool>,
    /// The box of encounter timers and alerts is over the map
    show_timers: Signal<bool>,
    /// The drawer listing every timer run and alert of the fight is open
    show_timer_log: Signal<bool>,
    /// The fight's timers and alerts, replayed once the box or the drawer is first shown
    timers: Signal<Option<ReplayTimers>>,
    /// None while the fight is still being fought
    encounter_idx: Option<u32>,
    /// The explorer's selected time range, played on a loop; None plays the whole fight
    range: Signal<Option<(f32, f32)>>,
    /// Opens the death recap of a player's death at a time
    on_recap: EventHandler<(String, f32)>,
    phases: Rc<Vec<PhaseSegment>>,
    european: bool,
}

/// The highlighted entity of each column of cards
#[derive(Clone, PartialEq, Default)]
struct Picks {
    /// The last one clicked in the left column: the focus box and rings follow it
    left: Option<i64>,
    right: Option<i64>,
    /// More of the left column highlighted with Ctrl-click
    more: Vec<i64>,
}

impl Picks {
    fn contains(&self, id: i64) -> bool {
        self.left == Some(id) || self.right == Some(id) || self.more.contains(&id)
    }
}

/// Ctrl-click (Cmd on macOS) adds to the highlight instead of replacing it
fn adds(e: &MouseEvent) -> bool {
    e.modifiers().intersects(Modifiers::CONTROL | Modifiers::META)
}

impl ReplayState {
    /// The pick of the column an entity's card is in
    fn pick_of<'a>(&self, picks: &'a mut Picks, id: i64) -> &'a mut Option<i64> {
        if self.is_on_left(id) {
            &mut picks.left
        } else {
            &mut picks.right
        }
    }

    fn is_on_left(&self, id: i64) -> bool {
        self.loaded
            .data
            .entities
            .iter()
            .any(|e| e.id == id && Loaded::is_on_left(e))
    }

    /// Sets the highlights, and remembers them by name for the next pull
    fn set_picks(&self, picks: Picks) {
        let name = |pick: Option<i64>| {
            let entity = self.loaded.data.entities.iter().find(|e| Some(e.id) == pick)?;
            (!entity.name.is_empty()).then(|| entity.name.clone())
        };
        let names = (name(picks.left), name(picks.right));
        let mut highlight = self.highlight;
        highlight.set(picks);
        let mut prefs = PREFS.write();
        (prefs.pick_left, prefs.pick_right) = names;
    }

    /// Highlights an entity in place of those highlighted in its column
    fn select(&self, id: i64) {
        let mut picks = self.highlight.peek().clone();
        if self.is_on_left(id) {
            picks.more.clear();
        }
        *self.pick_of(&mut picks, id) = Some(id);
        self.set_picks(picks);
    }

    /// Dims an entity on the map, or undims it, and remembers it by name for the next pull
    fn toggle_dimmed(&self, id: i64) {
        let mut dimmed = self.dimmed;
        let on = !dimmed.peek().contains(&id);
        match on {
            true => dimmed.write().push(id),
            false => dimmed.write().retain(|d| *d != id),
        }
        let Some(name) = self.loaded.data.entities.iter().find(|e| e.id == id).map(|e| &e.name) else {
            return;
        };
        let mut prefs = PREFS.write();
        prefs.dimmed.retain(|n| n != name);
        if on {
            prefs.dimmed.push(name.clone());
        }
    }

    /// The same, or clears it when it already is the only one highlighted. No entity
    /// clears both columns. `add` (Ctrl-click) adds one of the left column to its
    /// highlights, or takes it out of them.
    fn toggle_highlight(&self, id: Option<i64>, add: bool) {
        let mut picks = self.highlight.peek().clone();
        match id {
            Some(id) if add && self.is_on_left(id) => {
                if picks.left == Some(id) {
                    picks.left = picks.more.pop();
                } else if picks.more.contains(&id) {
                    picks.more.retain(|m| *m != id);
                } else {
                    picks.more.extend(picks.left.replace(id));
                }
            }
            Some(id) if self.is_on_left(id) && !picks.more.is_empty() => {
                picks.more.clear();
                picks.left = Some(id);
            }
            Some(id) => {
                let pick = self.pick_of(&mut picks, id);
                *pick = Some(id).filter(|id| *pick != Some(*id));
            }
            None => picks = Picks::default(),
        }
        self.set_picks(picks);
    }
}

/// The loaded data as a prop: equal only to itself, so it is never compared deeply
#[derive(Clone)]
struct LoadedProp(Rc<Loaded>);

impl PartialEq for LoadedProp {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[component]
pub fn ReplayView(
    encounter_idx: Option<u32>,
    is_pvp: bool,
    phases: Vec<PhaseSegment>,
    maps: Vec<MapDefinition>,
    european: bool,
    /// A player and a moment to open on (from a death recap)
    jump: Option<(String, f32)>,
    /// The explorer's selected time range, when it is not the whole fight
    range: Option<(f32, f32)>,
    on_recap: EventHandler<(String, f32)>,
) -> Element {
    let mut fight = use_resource(use_reactive!(|encounter_idx| async move {
        // Stepping through encounters remounts this view each time: only the
        // one that is stayed on asks for its fight
        gloo_timers::future::TimeoutFuture::new(LOAD_DEBOUNCE_MS).await;
        api::query_replay(encounter_idx)
            .await
            .map(|data| LoadedProp(Rc::new(Loaded::new(data))))
    }));
    let loaded = fight.read();
    match loaded.as_ref() {
        Some(Some(loaded)) => rsx! {
            ReplayStage { loaded: loaded.clone(), encounter_idx, is_pvp, phases, maps, european, jump, range, on_recap }
        },
        Some(None) => rsx! { LoadFailed { on_retry: move |_| fight.restart() } },
        None => loading(),
    }
}

#[component]
fn ReplayStage(
    loaded: LoadedProp,
    encounter_idx: Option<u32>,
    is_pvp: bool,
    phases: Vec<PhaseSegment>,
    maps: Vec<MapDefinition>,
    european: bool,
    jump: Option<(String, f32)>,
    range: Option<(f32, f32)>,
    on_recap: EventHandler<(String, f32)>,
) -> Element {
    let state = use_hook(|| {
        // Settings and highlights carry over from the last pull watched
        let prefs = PREFS.peek().clone();
        let pick = |name: &Option<String>, on_left: bool| {
            let name = name.as_deref()?;
            let entities = &loaded.0.data.entities;
            entities
                .iter()
                .find(|e| e.name == name && Loaded::is_on_left(e) == on_left)
                .map(|e| e.id)
        };
        ReplayState {
            loaded: loaded.0.clone(),
            time: Signal::new(0.0),
            playing: Signal::new(false),
            highlight: Signal::new(Picks {
                left: pick(&prefs.pick_left, true),
                right: pick(&prefs.pick_right, false),
                more: Vec::new(),
            }),
            player: Signal::new(None),
            maps: Signal::new(Vec::new()),
            shown_map: Signal::new(None),
            pinned_map: Signal::new(None),
            scale: Signal::new(1.0),
            speed: Signal::new(prefs.speed),
            ui_scale: Signal::new(prefs.ui_scale),
            compact: Signal::new(prefs.compact),
            crowded: Signal::new(false),
            show_unnamed: Signal::new(prefs.show_unnamed),
            show_rings: Signal::new(prefs.show_rings),
            show_cones: Signal::new(prefs.show_cones),
            dimmed: Signal::new(
                loaded
                    .0
                    .data
                    .entities
                    .iter()
                    .filter(|e| prefs.dimmed.contains(&e.name))
                    .map(|e| e.id)
                    .collect(),
            ),
            meters: Signal::new(prefs.meters),
            recent: Signal::new(prefs.recent),
            show_timers: Signal::new(prefs.timers),
            show_timer_log: Signal::new(false),
            timers: Signal::new(None),
            encounter_idx,
            range: Signal::new(None),
            on_recap,
            phases: Rc::new(phases),
            european,
        }
    });
    use_context_provider(|| state.clone());
    use_timer_replay(&state);
    let ReplayState {
        time,
        playing,
        highlight,
        mut player,
        shown_map,
        ..
    } = state.clone();

    // The canvas exists once this has rendered
    let mount_state = state.clone();
    use_effect(move || {
        if player.peek().is_some() {
            return;
        }
        let data = &mount_state.loaded.data;
        let mut meta = DotMeta {
            teams: is_pvp,
            ..Default::default()
        };
        for e in &data.entities {
            if let Some(icon) = e.class_icon.as_deref().and_then(get_class_icon) {
                meta.icons.insert(e.id.to_string(), icon.to_string());
            }
            if let Some(n) = mount_state.loaded.numbers.get(&e.id) {
                meta.numbers.insert(e.id.to_string(), *n);
            }
            if let Some(role) = Role::of(e).key() {
                meta.roles.insert(e.id.to_string(), role);
            }
        }
        let pick_state = mount_state.clone();
        let on_pick = move |id: Option<i64>, add: bool| {
            pick_state.toggle_highlight(id, add);
            if let Some(id) = id {
                scroll_to_card(id);
            }
        };
        if let Some(mounted) = Player::mount(
            CANVAS_ID,
            data,
            &meta,
            time,
            playing,
            on_pick,
            shown_map,
            mount_state.scale,
        ) {
            player.set(Some(Rc::new(mounted)));
        }
    });
    use_effect(move || {
        let picks = highlight();
        if let Some(player) = player.read().as_ref() {
            player.set_highlights(&picks);
        }
    });
    // Maps arrive after the fight (and change with the boss definition): hand
    // them to the canvas, then each image as it loads
    let mut state_maps = state.maps;
    let map_phases = state.phases.clone();
    let map_loaded = state.loaded.clone();
    // Counts map sets, so images still loading for an earlier set are dropped
    let mut map_set = use_signal(|| 0u32);
    use_effect(use_reactive!(|maps| {
        let Some(player) = player.read().clone() else { return };
        // An area lists every room of the instance: keep the ones this fight used.
        // A PvP match is shown on the one page that holds the whole zone.
        let maps = match is_pvp {
            true => map_loaded.zone_page(&maps),
            false => map_loaded.maps_in_use(&maps),
        };
        state_maps.set(maps.clone());
        player.set_maps(&maps, &map_phases);
        let set = *map_set.peek() + 1;
        map_set.set(set);
        spawn(async move {
            for (i, map) in maps.iter().enumerate() {
                let url = api::get_replay_map_image(&map.image).await;
                if *map_set.peek() != set {
                    return;
                }
                if let Some(url) = url {
                    player.set_map_image(i, &url);
                }
            }
        });
    }));
    let show_unnamed = state.show_unnamed;
    use_effect(move || {
        let on = show_unnamed();
        if let Some(player) = player.read().as_ref() {
            player.set_show_unnamed(on);
        }
    });
    let (show_rings, show_cones) = (state.show_rings, state.show_cones);
    use_effect(move || {
        let (rings, cones) = (show_rings(), show_cones());
        if let Some(player) = player.read().as_ref() {
            player.set_rings(rings);
            player.set_cones(cones);
        }
        let mut prefs = PREFS.write();
        (prefs.show_rings, prefs.show_cones) = (rings, cones);
    });
    let dimmed = state.dimmed;
    use_effect(move || {
        let dimmed = dimmed.read();
        if let Some(player) = player.read().as_ref() {
            player.set_dimmed(&dimmed);
        }
    });
    let ui_scale = state.ui_scale;
    use_effect(move || {
        let scale = ui_scale();
        if let Some(player) = player.read().as_ref() {
            player.set_ui_scale(scale);
        }
        PREFS.write().ui_scale = scale;
    });
    let speed = state.speed;
    use_effect(move || {
        let speed = speed();
        if let Some(player) = player.read().as_ref() {
            player.set_speed(speed);
        }
    });
    // Remembered for the next pull
    let (compact, meters, recent, show_timers) = (state.compact, state.meters, state.recent, state.show_timers);
    let show_timer_log = state.show_timer_log;
    use_effect(move || {
        let (compact, unnamed, speed) = (compact(), show_unnamed(), speed());
        let (meters, recent) = (meters(), recent());
        let mut prefs = PREFS.write();
        (prefs.compact, prefs.show_unnamed, prefs.speed) = (compact, unnamed, speed);
        (prefs.meters, prefs.recent, prefs.timers) = (meters, recent, show_timers());
    });
    let mut state_range = state.range;
    use_effect(use_reactive!(|range| {
        state_range.set(range);
        if let Some(player) = player.read().as_ref() {
            player.set_loop(range);
        }
    }));
    // Opened from a death recap: land shortly before the death with the player selected
    let jump_loaded = state.loaded.clone();
    let jump_state = state.clone();
    use_effect(use_reactive!(|jump| {
        let Some(player) = player.read().clone() else { return };
        if let Some((name, at)) = jump {
            player.pause();
            player.seek((at - DEATH_LEAD_SECS).max(0.0));
            if let Some(e) = jump_loaded.data.entities.iter().find(|e| e.name == name) {
                jump_state.select(e.id);
                scroll_to_card(e.id);
            }
        }
    }));
    use_drop(move || {
        if let Some(player) = player.peek().as_ref() {
            player.destroy();
        }
    });

    let data = &state.loaded.data;
    // NPCs come and go; players are always listed
    let present = use_memo({
        let loaded = state.loaded.clone();
        move || {
            let t = time();
            let unnamed = show_unnamed();
            loaded
                .data
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == ReplayEntityKind::Npc && loaded.is_present(e, t))
                .filter(|(_, e)| unnamed || !e.name.is_empty())
                .map(|(i, _)| i)
                .collect::<Vec<usize>>()
        }
    });
    // Tanks, healers, damage, then companions; by name within each (the data's order)
    let mut players: Vec<_> = data
        .entities
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind != ReplayEntityKind::Npc)
        .collect();
    players.sort_by_key(|(_, e)| (e.kind != ReplayEntityKind::Player, Role::of(e)));
    // A PvP match puts the enemy team in the enemies column, above its NPCs;
    // players whose side is not known yet stay on the left, after the friends
    let (enemy_players, mut players): (Vec<_>, Vec<_>) = players
        .into_iter()
        .partition(|(_, e)| e.faction == Some(PvpFaction::Enemy));
    players.sort_by_key(|(_, e)| is_pvp && e.faction.is_none());
    let players_title = if is_pvp { "Friends" } else { "Players" };
    // Height of each column of cards: one too short for its cards shows them compact
    let mut column_px = use_signal(|| (0.0f64, 0.0f64));
    let (left_px, right_px) = column_px();
    let present = present();
    let crowded_left = !fits(players.len(), left_px);
    let crowded_right = !fits(enemy_players.len() + present.len(), right_px);
    // For the toolbar's checkbox
    let mut any_crowded = state.crowded;
    use_effect(use_reactive!(|crowded_left, crowded_right| {
        any_crowded.set(crowded_left || crowded_right)
    }));

    rsx! {
        // Shown instead of the stage when the tab is too narrow for it (CSS)
        div { class: "replay-too-narrow uptime-empty", "Widen the window to watch the replay" }
        div { class: if show_timer_log() { "replay-layout with-log fade-in" } else { "replay-layout fade-in" },
            div {
                class: "replay-cards",
                onresize: move |e| {
                    if let Ok(size) = e.get_border_box_size()
                        && size.height != column_px.peek().0
                    {
                        column_px.write().0 = size.height;
                    }
                },
                div { class: "replay-cards-title", title: "Ctrl-click to highlight more than one", "{players_title}" }
                for (index, entity) in players {
                    EntityCard { key: "{entity.id}", index, crowded: crowded_left }
                }
            }
            div { class: "replay-stage",
                MapTabs {}
                div {
                    id: WRAP_ID,
                    class: "replay-canvas-wrap",
                    // The boxes over the map follow the size chosen for it
                    style: "--replay-ui: {ui_scale}",
                    // A box over the map being dragged follows the pointer
                    onmousemove: move |e| {
                        let at = e.client_coordinates();
                        floating::drag_to(at.x, at.y);
                    },
                    onmouseup: move |_| floating::end_drag(),
                    onmouseleave: move |_| floating::end_drag(),
                    canvas { id: CANVAS_ID, class: "replay-canvas" }
                    for (metric, shown) in Metric::ALL.into_iter().zip(meters()) {
                        if shown {
                            RaidMeter { key: "{metric.label()}", metric }
                        }
                    }
                    if show_timers() {
                        TimerBox {}
                    }
                    FocusCard { on_left: true }
                    FocusCard { on_left: false }
                }
                Controls {}
            }
            if show_timer_log() {
                TimerLog {}
            }
            div {
                class: "replay-cards",
                onresize: move |e| {
                    if let Ok(size) = e.get_border_box_size()
                        && size.height != column_px.peek().1
                    {
                        column_px.write().1 = size.height;
                    }
                },
                div { class: "replay-cards-title", "Enemies" }
                for (index, entity) in enemy_players {
                    EntityCard { key: "{entity.id}", index, crowded: crowded_right }
                }
                for index in present {
                    EntityCard { key: "{data.entities[index].id}", index, crowded: crowded_right }
                }
            }
        }
    }
}

fn card_id(entity_id: i64) -> String {
    format!("replay-card-{entity_id}")
}

fn scroll_to_card(entity_id: i64) {
    if let Some(card) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(&card_id(entity_id)))
    {
        card.scroll_into_view_with_bool(false);
    }
}
