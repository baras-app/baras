//! Bindings to the canvas player in `assets/replay.js`, which owns the
//! playback clock and all drawing.

use dioxus::prelude::*;
use serde::Serialize;
use wasm_bindgen::prelude::*;

use baras_types::{MapDefinition, PhaseSegment, ReplayData};

use super::Picks;

const _: Asset = asset!(
    "/assets/replay.js",
    AssetOptions::js().with_static_head(true).with_minify(false)
);

#[wasm_bindgen]
extern "C" {
    type Handle;

    #[wasm_bindgen(catch, js_namespace = BarasReplay, js_name = create)]
    fn create(canvas: &web_sys::Element, data: &JsValue, meta: &JsValue) -> Result<Handle, JsValue>;
    #[wasm_bindgen(method)]
    fn play(this: &Handle);
    #[wasm_bindgen(method)]
    fn pause(this: &Handle);
    #[wasm_bindgen(method)]
    fn seek(this: &Handle, secs: f64);
    #[wasm_bindgen(method, js_name = setSpeed)]
    fn set_speed(this: &Handle, speed: f64);
    #[wasm_bindgen(method, js_name = setLoop)]
    fn set_loop(this: &Handle, from: JsValue, to: JsValue);
    #[wasm_bindgen(method, js_name = setScale)]
    fn set_scale(this: &Handle, scale: f64);
    #[wasm_bindgen(method, js_name = setShowUnnamed)]
    fn set_show_unnamed(this: &Handle, on: bool);
    #[wasm_bindgen(method, js_name = setUiScale)]
    fn set_ui_scale(this: &Handle, scale: f64);
    #[wasm_bindgen(method, js_name = setRings)]
    fn set_rings(this: &Handle, left: bool, right: bool);
    #[wasm_bindgen(method, js_name = setCones)]
    fn set_cones(this: &Handle, on: bool);
    #[wasm_bindgen(method, js_name = setDimmed)]
    fn set_dimmed(this: &Handle, ids: &JsValue);
    #[wasm_bindgen(method, js_name = resetView)]
    fn reset_view(this: &Handle);
    #[wasm_bindgen(method, js_name = setHighlights)]
    fn set_highlights(this: &Handle, left: JsValue, right: JsValue, more: JsValue);
    #[wasm_bindgen(method, js_name = setMaps)]
    fn set_maps(this: &Handle, entries: &JsValue, phases: &JsValue);
    #[wasm_bindgen(method, js_name = setMapImage)]
    fn set_map_image(this: &Handle, index: usize, url: &str);
    #[wasm_bindgen(method, js_name = setPinnedMap)]
    fn set_pinned_map(this: &Handle, index: JsValue);
    #[wasm_bindgen(method, js_name = onTick)]
    fn on_tick(this: &Handle, cb: &Closure<dyn FnMut(f64, bool)>);
    #[wasm_bindgen(method, js_name = onPick)]
    fn on_pick(this: &Handle, cb: &Closure<dyn FnMut(JsValue, bool)>);
    #[wasm_bindgen(method, js_name = onScale)]
    fn on_scale(this: &Handle, cb: &Closure<dyn FnMut(f64)>);
    #[wasm_bindgen(method, js_name = onMapChange)]
    fn on_map_change(this: &Handle, cb: &Closure<dyn FnMut(f64)>);
    #[wasm_bindgen(method)]
    fn destroy(this: &Handle);
}

#[derive(Serialize)]
struct CanvasData<'a> {
    duration_secs: f32,
    entities: &'a [baras_types::ReplayEntity],
}

/// Icons, numbers and roles the canvas draws player dots with, by entity id
#[derive(Serialize, Default)]
pub struct DotMeta {
    pub icons: std::collections::HashMap<String, String>,
    pub numbers: std::collections::HashMap<String, u8>,
    /// "tank" | "heal" | "dps", for the ring color
    pub roles: std::collections::HashMap<String, &'static str>,
    /// A PvP match: rings show the side instead of the role, and maps are not framed
    pub teams: bool,
}

/// A mounted canvas player. Dropping it does not stop it: call `destroy`.
pub struct Player {
    handle: Handle,
    _tick: Closure<dyn FnMut(f64, bool)>,
    _pick: Closure<dyn FnMut(JsValue, bool)>,
    _map: Closure<dyn FnMut(f64)>,
    _scale: Closure<dyn FnMut(f64)>,
}

/// Maps and flattened structs become plain objects, which is what the script reads
fn to_js<T: Serialize>(value: &T) -> JsValue {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .unwrap_or(JsValue::NULL)
}

impl Player {
    /// Starts a player on the canvas `element_id`. None when the element or
    /// the script is missing.
    pub fn mount(
        element_id: &str,
        data: &ReplayData,
        meta: &DotMeta,
        mut time: Signal<f32>,
        mut playing: Signal<bool>,
        on_pick: impl FnMut(Option<i64>, bool) + 'static,
        mut shown_map: Signal<Option<usize>>,
        mut scale: Signal<f64>,
    ) -> Option<Self> {
        let canvas = web_sys::window()?.document()?.get_element_by_id(element_id)?;
        // The script draws tracks only: casts, effects and ability uses stay in Rust
        let tracks = CanvasData {
            duration_secs: data.duration_secs,
            entities: &data.entities,
        };
        let handle = create(&canvas, &to_js(&tracks), &to_js(meta)).ok()?;
        let tick = Closure::<dyn FnMut(f64, bool)>::new(move |secs: f64, is_playing: bool| {
            time.set(secs as f32);
            if *playing.peek() != is_playing {
                playing.set(is_playing);
            }
        });
        let mut on_pick = on_pick;
        let pick = Closure::<dyn FnMut(JsValue, bool)>::new(move |id: JsValue, add: bool| {
            on_pick(id.as_f64().map(|id| id as i64), add)
        });
        let map = Closure::<dyn FnMut(f64)>::new(move |index: f64| shown_map.set(Some(index as usize)));
        handle.on_tick(&tick);
        handle.on_pick(&pick);
        let zoom = Closure::<dyn FnMut(f64)>::new(move |value: f64| scale.set(value));
        handle.on_map_change(&map);
        handle.on_scale(&zoom);
        Some(Self {
            handle,
            _tick: tick,
            _pick: pick,
            _map: map,
            _scale: zoom,
        })
    }

    pub fn play(&self) {
        self.handle.play();
    }

    pub fn pause(&self) {
        self.handle.pause();
    }

    pub fn seek(&self, secs: f32) {
        self.handle.seek(secs as f64);
    }

    /// Play only this span, over and over; `None` for the whole fight
    pub fn set_loop(&self, range: Option<(f32, f32)>) {
        let (from, to) = range.map_or((JsValue::NULL, JsValue::NULL), |(from, to)| {
            (JsValue::from_f64(from as f64), JsValue::from_f64(to as f64))
        });
        self.handle.set_loop(from, to);
    }

    pub fn set_speed(&self, speed: f64) {
        self.handle.set_speed(speed);
    }

    pub fn set_scale(&self, scale: f64) {
        self.handle.set_scale(scale);
    }

    /// Whether NPCs with no name are drawn
    pub fn set_show_unnamed(&self, on: bool) {
        self.handle.set_show_unnamed(on);
    }

    /// Size of everything drawn on the map, as a multiple of the default
    pub fn set_ui_scale(&self, scale: f64) {
        self.handle.set_ui_scale(scale);
    }

    /// Range rings around the highlighted entity of the left column, and of the right
    pub fn set_rings(&self, (left, right): (bool, bool)) {
        self.handle.set_rings(left, right);
    }

    /// A cone in front of each boss
    pub fn set_cones(&self, on: bool) {
        self.handle.set_cones(on);
    }

    /// Entities drawn faintly, without a cone or target line
    pub fn set_dimmed(&self, ids: &[i64]) {
        self.handle.set_dimmed(&to_js(&ids));
    }

    /// Default zoom, recentered
    pub fn reset_view(&self) {
        self.handle.reset_view();
    }

    pub(super) fn set_highlights(&self, picks: &Picks) {
        let id = |pick: Option<i64>| pick.map_or(JsValue::NULL, |id| JsValue::from_f64(id as f64));
        self.handle
            .set_highlights(id(picks.left), id(picks.right), to_js(&picks.more));
    }

    /// Highlights one entity alone (its path and target line), or none
    pub fn track(&self, id: Option<i64>) {
        let id = id.map_or(JsValue::NULL, |id| JsValue::from_f64(id as f64));
        self.handle.set_highlights(id, JsValue::NULL, to_js(&[0i64; 0]));
    }

    /// Map entries, one image URL per entry (None until it is loaded) and the
    /// fight's phases
    pub fn set_maps(&self, maps: &[MapDefinition], phases: &[PhaseSegment]) {
        self.handle.set_maps(&to_js(&maps), &to_js(&phases));
    }

    pub fn set_map_image(&self, index: usize, url: &str) {
        self.handle.set_map_image(index, url);
    }

    /// Pin a map entry; None follows the raid
    pub fn set_pinned_map(&self, index: Option<usize>) {
        self.handle
            .set_pinned_map(index.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)));
    }

    pub fn destroy(&self) {
        self.handle.destroy();
    }
}
