use dioxus::prelude::*;

use baras_types::{OverlayPositionConfig, OverlayProfile, OverlayType, Screen};

/// Stands in until the monitors are known, or when they can't be read
const FALLBACK_SCREEN: (i32, i32, i32, i32) = (0, 0, 1920, 1080);

#[derive(Clone, PartialEq)]
struct OverlayBox {
    label: &'static str,
    /// Left, top, width, height in percent of the map
    at: [f64; 4],
}

/// Where each profile's overlays sit, all drawn to the same scale
#[derive(Clone, PartialEq)]
pub struct ProfileMaps {
    ratio: f64,
    boxes: Vec<(String, Vec<OverlayBox>)>,
}

/// The same fallback as the backend: a monitor that is gone counts as the primary one
fn screen_for<'a>(pos: &OverlayPositionConfig, screens: &'a [Screen]) -> Option<&'a Screen> {
    let saved = |s: &&Screen| Some(s.id.as_str()) == pos.monitor_id.as_deref();
    (screens.iter().find(saved))
        .or_else(|| screens.iter().find(|s| s.is_primary))
        .or(screens.first())
}

impl ProfileMaps {
    pub fn new(profiles: &[OverlayProfile], screens: &[Screen]) -> Self {
        // Only monitors with an overlay in some profile, so an unused one doesn't shrink the maps
        let mut used: Vec<(i32, i32, i32, i32)> = Vec::new();
        let placed: Vec<(String, Vec<(&'static str, [i32; 4])>)> = profiles
            .iter()
            .map(|profile| {
                let settings = &profile.settings;
                let is_on = |kind: &OverlayType| settings.enabled.get(kind.config_key()).copied().unwrap_or(false);
                let overlays = OverlayType::all().filter(is_on).map(|kind| {
                    let pos = settings.get_position(kind.config_key());
                    let screen = screen_for(&pos, screens)
                        .map_or(FALLBACK_SCREEN, |s| (s.x, s.y, s.width as i32, s.height as i32));
                    if !used.contains(&screen) {
                        used.push(screen);
                    }
                    let at = [screen.0 + pos.x, screen.1 + pos.y, pos.width as i32, pos.height as i32];
                    (kind.label(), at)
                });
                (profile.name.clone(), overlays.collect())
            })
            .collect();
        if used.is_empty() {
            used.push(FALLBACK_SCREEN);
        }
        let left = used.iter().map(|s| s.0).min().unwrap_or(0);
        let top = used.iter().map(|s| s.1).min().unwrap_or(0);
        let width = f64::from(used.iter().map(|s| s.0 + s.2).max().unwrap_or(0) - left).max(1.0);
        let height = f64::from(used.iter().map(|s| s.1 + s.3).max().unwrap_or(0) - top).max(1.0);
        let percent = |[x, y, w, h]: [i32; 4]| {
            [
                f64::from(x - left) / width * 100.0,
                f64::from(y - top) / height * 100.0,
                f64::from(w) / width * 100.0,
                f64::from(h) / height * 100.0,
            ]
        };
        let boxes = placed
            .into_iter()
            .map(|(name, overlays)| {
                let boxes = overlays
                    .into_iter()
                    .map(|(label, at)| OverlayBox { label, at: percent(at) });
                (name, boxes.collect())
            })
            .collect();
        Self {
            ratio: width / height,
            boxes,
        }
    }
}

#[component]
pub fn ProfileMap(maps: ReadSignal<ProfileMaps>, name: String, children: Element) -> Element {
    let maps = maps.read();
    let boxes = maps.boxes.iter().find(|(n, _)| *n == name).map(|(_, b)| b.as_slice());
    rsx! {
        span { class: "profile-map", style: "aspect-ratio: {maps.ratio};",
            for OverlayBox { label, at: [x, y, w, h] } in boxes.unwrap_or_default() {
                span {
                    key: "{label}",
                    class: "profile-map-box",
                    title: "{label}",
                    style: "left: {x}%; top: {y}%; width: {w}%; height: {h}%;",
                }
            }
            {children}
        }
    }
}
