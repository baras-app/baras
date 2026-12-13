//! Replay of the Compare pop-up: both pulls on their own map, side by side,
//! driven by one play button and one time slider. Maps and dots only.

use std::rc::Rc;

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{CompareSide, CompareSideData, MapDefinition, PhaseSegment, ReplayData, ReplayEntityKind};

use super::{Shared, Shown};
use crate::api;
use crate::components::class_icons::get_class_icon;
use crate::components::replay::{DotMeta, Loaded, Player, Role};

const CANVAS_A: &str = "compare-replay-a";
const CANVAS_B: &str = "compare-replay-b";

/// Where a side's window starts and how long it is
fn window_of(d: &CompareSideData) -> (f32, f32) {
    d.window.map_or((0.0, 0.0), |w| (w.start, w.end - w.start))
}

type Fight = Shared<Loaded>;

/// The last pair's loaded fights, kept by the pop-up so going back to the
/// Replay view does not load them again; another pair replaces them
pub(super) type ReplayCache = Signal<Option<((CompareSide, CompareSide), (Fight, Fight))>>;

#[component]
pub(super) fn ReplayPair(
    sa: CompareSide,
    sb: CompareSide,
    /// Where the opened pull was fought, for its maps
    area_id: i64,
    area: String,
    boss: String,
    a: Shown,
    b: Shown,
    labels: (String, String),
    /// The compared players, tracked on their maps until a dot is clicked
    who: Option<(String, String)>,
    mut cache: ReplayCache,
) -> Element {
    // Props are plain values and the resource keeps its first closure, so it
    // reads them through a memo
    let sides = use_memo(use_reactive!(|(sa, sb)| (sa, sb)));
    let fights = use_resource(move || {
        let key = sides();
        let cached = cache.peek().clone().filter(|(k, _)| *k == key);
        async move {
            if let Some(hit) = cached {
                return Ok::<_, String>(hit);
            }
            let r = api::compare_replay(&key.0, &key.1).await?;
            let loaded = (Shared::new(Loaded::new(r.a)), Shared::new(Loaded::new(r.b)));
            cache.set(Some((key.clone(), loaded.clone())));
            Ok((key, loaded))
        }
    });
    // Both pulls are the same boss: the opened pull's maps serve both. Never downloads.
    let place = use_memo(use_reactive!(|(area_id, area, boss)| (area_id, area, boss)));
    let maps = use_resource(move || {
        let (area_id, area, boss) = place();
        async move { api::get_boss_maps(area_id, &area, &boss).await.maps }
    });
    let maps = maps.read().clone().unwrap_or_default();
    match &*fights.read() {
        None => rsx! { div { class: "empty-state-guidance text-muted", "Loading..." } },
        Some(Err(e)) => rsx! { p { class: "hint hint-warning", "{e}" } },
        // Keyed by the pair the fights are of: another pair mounts fresh players
        Some(Ok(((ka, kb), (fa, fb)))) => rsx! {
            Stage {
                key: "{ka.log}:{ka.start_ms}|{kb.log}:{kb.start_ms}",
                a: fa.clone(),
                b: fb.clone(),
                window_a: window_of(&a.data),
                window_b: window_of(&b.data),
                phases_a: a.data.timeline.phases.clone(),
                phases_b: b.data.timeline.phases.clone(),
                maps,
                labels,
                who: who.clone(),
            }
        },
    }
}

/// Icons, raid numbers and role rings of a fight's dots
fn dots(loaded: &Loaded) -> DotMeta {
    let mut meta = DotMeta::default();
    for e in &loaded.data.entities {
        if let Some(icon) = e.class_icon.as_deref().and_then(get_class_icon) {
            meta.icons.insert(e.id.to_string(), icon.to_string());
        }
        if let Some(n) = loaded.numbers.get(&e.id) {
            meta.numbers.insert(e.id.to_string(), *n);
        }
        if let Some(role) = Role::of(e).key() {
            meta.roles.insert(e.id.to_string(), role);
        }
    }
    meta
}

/// One mounted map and the clock it reports
#[derive(Clone, Copy)]
struct Deck {
    player: Signal<Option<Rc<Player>>>,
    time: Signal<f32>,
    playing: Signal<bool>,
    shown_map: Signal<Option<usize>>,
    scale: Signal<f64>,
    /// The one entity followed on this map
    tracked: Signal<Option<i64>>,
}

fn use_deck() -> Deck {
    Deck {
        player: use_signal(|| None),
        time: use_signal(|| 0.0),
        playing: use_signal(|| false),
        shown_map: use_signal(|| None),
        scale: use_signal(|| 1.0),
        tracked: use_signal(|| None),
    }
}

impl Deck {
    fn mount(mut self, canvas: &str, data: &ReplayData, meta: &DotMeta, start: f32) {
        if self.player.peek().is_some() {
            return;
        }
        let mut tracked = self.tracked;
        // A click tracks that dot; the same dot again, or the empty map, tracks none
        let on_pick = move |id: Option<i64>, _| {
            let id = id.filter(|id| *tracked.peek() != Some(*id));
            tracked.set(id);
        };
        if let Some(mounted) = Player::mount(
            canvas,
            data,
            meta,
            self.time,
            self.playing,
            on_pick,
            self.shown_map,
            self.scale,
        ) {
            mounted.seek(start);
            self.player.set(Some(Rc::new(mounted)));
        }
    }

    fn with(self, f: impl FnOnce(&Player)) {
        if let Some(player) = self.player.peek().as_ref() {
            f(player);
        }
    }
}

#[component]
fn Stage(
    a: Fight,
    b: Fight,
    window_a: (f32, f32),
    window_b: (f32, f32),
    phases_a: Vec<PhaseSegment>,
    phases_b: Vec<PhaseSegment>,
    maps: Vec<MapDefinition>,
    labels: (String, String),
    who: Option<(String, String)>,
) -> Element {
    let (deck_a, deck_b) = (use_deck(), use_deck());
    // The compared players are tracked whenever they are picked above
    let (who_a, who_b) = (a.clone(), b.clone());
    use_effect(use_reactive!(|who| {
        let id_of = |fight: &Fight, name: &str| {
            let mut players = fight
                .0
                .data
                .entities
                .iter()
                .filter(|e| e.kind == ReplayEntityKind::Player);
            players.find(|e| e.name == name).map(|e| e.id)
        };
        let (mut track_a, mut track_b) = (deck_a.tracked, deck_b.tracked);
        track_a.set(who.as_ref().and_then(|w| id_of(&who_a, &w.0)));
        track_b.set(who.as_ref().and_then(|w| id_of(&who_b, &w.1)));
    }));
    use_effect(move || {
        for deck in [deck_a, deck_b] {
            let id = (deck.tracked)();
            if let Some(player) = deck.player.read().as_ref() {
                player.track(id);
            }
        }
    });
    let ((start_a, len_a), (start_b, len_b)) = (window_a, window_b);
    let span = len_a.max(len_b).max(1.0);
    // The canvases exist once this has rendered
    let (mount_a, mount_b) = (a.clone(), b.clone());
    use_effect(move || {
        deck_a.mount(CANVAS_A, &mount_a.0.data, &dots(&mount_a.0), start_a);
        deck_b.mount(CANVAS_B, &mount_b.0.data, &dots(&mount_b.0), start_b);
    });
    // Maps arrive after the fights: each map keeps the rooms its own pull used
    let (map_a, map_b) = (a.clone(), b.clone());
    use_effect(use_reactive!(|(maps, phases_a, phases_b)| {
        for (deck, fight, phases) in [(deck_a, &map_a, &phases_a), (deck_b, &map_b, &phases_b)] {
            let Some(player) = deck.player.read().clone() else {
                continue;
            };
            let used = fight.0.maps_in_use(&maps);
            player.set_maps(&used, phases);
            spawn(async move {
                for (i, map) in used.iter().enumerate() {
                    if let Some(url) = api::get_replay_map_image(&map.image).await {
                        player.set_map_image(i, &url);
                    }
                }
            });
        }
    }));
    // A new cut moves both back to the start of their windows
    use_effect(use_reactive!(|(window_a, window_b)| {
        deck_a.with(|p| {
            p.pause();
            p.seek(window_a.0);
        });
        deck_b.with(|p| {
            p.pause();
            p.seek(window_b.0);
        });
    }));
    // Seconds into the window on each side; the shorter pull waits at its end
    let (at_a, at_b) = ((deck_a.time)() - start_a, (deck_b.time)() - start_b);
    use_effect(use_reactive!(|(at_a, at_b, len_a, len_b)| {
        if at_a >= len_a && *deck_a.playing.peek() {
            deck_a.with(Player::pause);
        }
        if at_b >= len_b && *deck_b.playing.peek() {
            deck_b.with(Player::pause);
        }
    }));
    let at = if len_a >= len_b { at_a } else { at_b }.clamp(0.0, span);
    let playing = (deck_a.playing)() || (deck_b.playing)();
    let seek = move |to: f32| {
        deck_a.with(|p| p.seek(start_a + to.min(len_a)));
        deck_b.with(|p| p.seek(start_b + to.min(len_b)));
    };
    use_drop(move || {
        deck_a.with(Player::destroy);
        deck_b.with(Player::destroy);
    });
    rsx! {
        div { class: "compare-replay-bar",
            button {
                class: "btn btn-sm",
                title: if playing { "Pause" } else { "Play" },
                onclick: move |_| {
                    if playing {
                        deck_a.with(Player::pause);
                        deck_b.with(Player::pause);
                        return;
                    }
                    // From the end, start over
                    let from = if at >= span - 0.1 { 0.0 } else { at };
                    seek(from);
                    if from < len_a {
                        deck_a.with(Player::play);
                    }
                    if from < len_b {
                        deck_b.with(Player::play);
                    }
                },
                i { class: if playing { "fa-solid fa-pause" } else { "fa-solid fa-play" } }
            }
            input {
                r#type: "range",
                min: "0",
                max: "{span}",
                step: "0.1",
                value: "{at}",
                oninput: move |e| {
                    if let Ok(to) = e.value().parse::<f32>() {
                        seek(to);
                    }
                },
            }
            span { class: "compare-upto-time", "{format_duration_f32(at)} / {format_duration_f32(span)}" }
        }
        div { class: "compare-replay",
            div { class: "compare-replay-map compare-A",
                div { class: "compare-replay-name",
                    span { class: "compare-swatch" }
                    "{labels.0}"
                }
                canvas { id: CANVAS_A, class: "replay-canvas" }
            }
            div { class: "compare-replay-map compare-B",
                div { class: "compare-replay-name",
                    span { class: "compare-swatch" }
                    "{labels.1}"
                }
                canvas { id: CANVAS_B, class: "replay-canvas" }
            }
        }
    }
}
