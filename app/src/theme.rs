//! `dark.css` defines every token and the others override it under `<html data-theme>`; a palette theme is a palette in `tools/gen_themes.py` plus a line here.

use dioxus::prelude::*;
use wasm_bindgen::{JsCast, prelude::*};

use crate::components::{ToastManager, ToastSeverity, use_toast};
use crate::shortcuts::key_text;
use crate::types::AppConfig;

pub struct Theme {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    /// Light surfaces: also sets `data-scheme="light"` for light.css's component fixes
    pub light: bool,
}

const fn theme(id: &'static str, label: &'static str, group: &'static str, light: bool) -> Theme {
    Theme {
        id,
        label,
        group,
        light,
    }
}

const BARAS: &str = "BARAS";
const FACTION: &str = "Faction";
const SOFT: &str = "Soft";
const CLASSICS: &str = "Editor Classics";

pub const GROUPS: &[&str] = &[BARAS, FACTION, SOFT, CLASSICS];
/// Picker sections, each listing `GROUPS` again: `(label, Theme::light)`
pub const SCHEMES: &[(&str, bool)] = &[("Dark", false), ("Light", true)];

/// The base theme: its tokens apply with no `data-theme` set
pub const DEFAULT: &str = "dark";
/// Follows the system light/dark preference; not a stylesheet of its own
pub const AUTO: &str = "auto";
pub const AUTO_LABEL: &str = "Auto (System)";

/// Picker and cycle order within each scheme (Auto is picker-only, listed first)
pub const THEMES: &[Theme] = &[
    theme(DEFAULT, "Dark", BARAS, false),
    theme("light", "Light", BARAS, true),
    theme("high-contrast", "High Contrast Dark", BARAS, false),
    theme("high-contrast-light", "High Contrast Light", BARAS, true),
    theme("republic", "Republic", FACTION, true),
    theme("empire", "Empire", FACTION, false),
    theme("mandalorian", "Mandalorian", FACTION, false),
    theme("chiss", "Chiss", FACTION, false),
    theme("ice", "Ice", SOFT, true),
    theme("lavender", "Lavender", SOFT, true),
    theme("amethyst", "Amethyst", SOFT, false),
    theme("kyber-rose", "Kyber Rose", SOFT, false),
    theme("kyber-blush", "Kyber Blush", SOFT, true),
    theme("kyber-green", "Kyber Green", SOFT, false),
    theme("kyber-blue", "Kyber Blue", SOFT, false),
    theme("rose-pine-dawn", "Rosé Pine Dawn", SOFT, true),
    theme("gruvbox", "Gruvbox", CLASSICS, false),
    theme("tokyo-night", "Tokyo Night", CLASSICS, false),
    theme("nord", "Nord", CLASSICS, false),
    theme("dracula", "Dracula", CLASSICS, false),
    theme("catppuccin-mocha", "Catppuccin Mocha", CLASSICS, false),
    theme("catppuccin-latte", "Catppuccin Latte", CLASSICS, true),
    theme("rose-pine", "Rosé Pine", CLASSICS, false),
    theme("one-dark", "One Dark", CLASSICS, false),
    theme("solarized-dark", "Solarized Dark", CLASSICS, false),
    theme("solarized-light", "Solarized Light", CLASSICS, true),
    theme("everforest", "Everforest", CLASSICS, false),
    theme("kanagawa", "Kanagawa", CLASSICS, false),
];

/// `data-vision` value and label ("" leaves the theme's colors)
pub const VISIONS: &[(&str, &str)] = &[
    ("", "Standard"),
    ("protanopia", "Protanopia (Red-Weak)"),
    ("deuteranopia", "Deuteranopia (Green-Weak)"),
    ("tritanopia", "Tritanopia (Blue-Yellow)"),
];

fn find(id: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|t| t.id == id)
}

/// Empty or unknown falls back to dark
pub fn resolve(id: &str) -> &'static str {
    if id == AUTO {
        AUTO
    } else {
        find(id).map_or(DEFAULT, |t| t.id)
    }
}

pub fn resolve_vision(id: &str) -> &'static str {
    VISIONS.iter().find(|(v, _)| *v == id).map_or("", |(v, _)| v)
}

static EMBLEM_REPUBLIC: Asset = asset!("/assets/icons/faction/republic.png");
static EMBLEM_EMPIRE: Asset = asset!("/assets/icons/faction/empire.png");
static EMBLEM_MANDALORIAN: Asset = asset!("/assets/icons/faction/mandalorian.png");
static EMBLEM_CHISS: Asset = asset!("/assets/icons/faction/chiss.png");

pub fn emblem(id: &str) -> Option<Asset> {
    match id {
        "republic" => Some(EMBLEM_REPUBLIC),
        "empire" => Some(EMBLEM_EMPIRE),
        "mandalorian" => Some(EMBLEM_MANDALORIAN),
        "chiss" => Some(EMBLEM_CHISS),
        _ => None,
    }
}

pub fn label(id: &str) -> &'static str {
    if id == AUTO {
        AUTO_LABEL
    } else {
        find(id).map_or("Dark", |t| t.label)
    }
}

/// Provided as context so ECharts views (which resolve CSS vars when building options) redraw
#[derive(Clone, Copy)]
pub struct ActiveTheme(pub Signal<u32>);

#[derive(Clone, Copy)]
pub struct ThemeCtl {
    pub choice: Signal<&'static str>,
    pub vision: Signal<&'static str>,
    rev: Signal<u32>,
    /// From outside the component runtime (the keyboard listener), carried out by an effect that can spawn the save
    step_request: Signal<Option<KeyStep>>,
    toast: ToastManager,
    /// The last step's toast, replaced by the next so fast cycling doesn't stack them
    step_toast: Signal<Option<u32>>,
    /// `Date.now()` ms
    last_step: Signal<f64>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum KeyStep {
    Prev,
    Next,
    Flip,
}

/// Every step redraws all charts and saves the config; a mashed key froze the web view
const STEP_GAP_MS: f64 = 250.0;

pub fn use_theme() -> ThemeCtl {
    let rev = use_signal(|| 0u32);
    use_context_provider(|| ActiveTheme(rev));
    let ctl = ThemeCtl {
        choice: use_signal(|| DEFAULT),
        vision: use_signal(|| ""),
        rev,
        step_request: use_signal(|| None),
        toast: use_toast(),
        step_toast: use_signal(|| None),
        last_step: use_signal(|| 0.0),
    };
    use_context_provider(|| ctl);
    let mut step_request = ctl.step_request;
    use_effect(move || {
        if let Some(key) = step_request() {
            step_request.set(None);
            match key {
                KeyStep::Prev => ctl.step(false),
                KeyStep::Next => ctl.step(true),
                KeyStep::Flip => ctl.flip(),
            }
        }
    });
    use_hook(move || {
        if let Some(query) = system_light_query() {
            let on_change = Closure::<dyn Fn()>::new(move || {
                if *ctl.choice.peek() == AUTO {
                    ctl.apply();
                }
            });
            let _ = query.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
            on_change.forget();
        }
    });
    ctl
}

fn system_light_query() -> Option<web_sys::MediaQueryList> {
    web_sys::window()?
        .match_media("(prefers-color-scheme: light)")
        .ok()
        .flatten()
}

impl ThemeCtl {
    /// Doesn't write it back
    pub fn load(mut self, theme: &str, vision: &str) {
        self.choice.set(resolve(theme));
        self.vision.set(resolve_vision(vision));
        self.apply();
    }

    pub fn set(mut self, id: &'static str) {
        self.choice.set(id);
        self.apply();
        let toast = self.toast;
        spawn(async move {
            save(toast, "theme", move |cfg| cfg.display.theme = id.to_string()).await;
        });
    }

    /// Overlays read the mode from the saved config, so redraw them once it lands
    pub fn set_vision(mut self, id: &'static str) {
        self.vision.set(id);
        self.apply();
        let toast = self.toast;
        spawn(async move {
            let change = move |cfg: &mut AppConfig| cfg.display.color_vision = id.to_string();
            if save(toast, "color vision", change).await {
                crate::api::refresh_overlay_settings().await;
            }
        });
    }

    /// From a raw DOM listener (no component runtime to save from)
    pub fn request_step(mut self, key: KeyStep) {
        let now = js_sys::Date::now();
        if now - *self.last_step.peek() < STEP_GAP_MS {
            return;
        }
        self.last_step.set(now);
        self.step_request.set(Some(key));
    }

    /// Reactive on the choice and, through `rev`, on the system preference while Auto is chosen
    pub fn is_light(self) -> bool {
        (self.rev)();
        is_light(shown((self.choice)()))
    }

    /// Within the shown scheme, wrapping, so cycling never flips between dark and light
    pub fn step(self, forward: bool) {
        let current = shown(*self.choice.peek());
        let light = is_light(current);
        let order: Vec<&'static str> = THEMES.iter().filter(|t| t.light == light).map(|t| t.id).collect();
        let n = order.len();
        let i = order.iter().position(|id| *id == current).unwrap_or(0);
        self.set_toasted(order[if forward { (i + 1) % n } else { (i + n - 1) % n }]);
    }

    pub fn flip(self) {
        let light = is_light(shown(*self.choice.peek()));
        self.set_toasted(if light { DEFAULT } else { "light" });
    }

    pub fn set_scheme(self, light: bool) {
        if is_light(shown(*self.choice.peek())) != light {
            self.flip();
        }
    }

    fn set_toasted(mut self, id: &'static str) {
        self.set(id);
        if let Some(t) = self.step_toast.take() {
            self.toast.dismiss(t);
        }
        let other = if is_light(id) { "dark" } else { "light" };
        let t = self.toast.show_id(
            key_text(&format!(
                "Theme: {}  (Ctrl+[ / Ctrl+] · Ctrl+\\ for {other})",
                label(id)
            )),
            ToastSeverity::Info,
        );
        self.step_toast.set(Some(t));
    }

    fn apply(mut self) {
        let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        else {
            return;
        };
        let id = shown(*self.choice.peek());
        let _ = match id {
            DEFAULT => root.remove_attribute("data-theme"),
            _ => root.set_attribute("data-theme", id),
        };
        let _ = match is_light(id) {
            true => root.set_attribute("data-scheme", "light"),
            false => root.remove_attribute("data-scheme"),
        };
        let _ = match *self.vision.peek() {
            "" => root.remove_attribute("data-vision"),
            vision => root.set_attribute("data-vision", vision),
        };
        *self.rev.write() += 1;
    }
}

fn shown(choice: &'static str) -> &'static str {
    match choice {
        AUTO if system_light_query().is_some_and(|q| q.matches()) => "light",
        AUTO => DEFAULT,
        _ => choice,
    }
}

fn is_light(id: &str) -> bool {
    find(id).is_some_and(|t| t.light)
}

/// Toasts on failure; true once it saved
async fn save(mut toast: ToastManager, what: &str, change: impl FnOnce(&mut AppConfig)) -> bool {
    let result = crate::api::patch_config(change).await;
    if let Err(err) = &result {
        toast.show(format!("Failed to save {what}: {err}"), ToastSeverity::Normal);
    }
    result.is_ok()
}
