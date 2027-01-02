use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Color Type
// ─────────────────────────────────────────────────────────────────────────────

/// [r, g, b, a]
pub type Color = [u8; 4];

// ─────────────────────────────────────────────────────────────────────────────
// Default Color Constants
// ─────────────────────────────────────────────────────────────────────────────

pub mod overlay_colors {
    use super::Color;

    pub const WHITE: Color = [255, 255, 255, 255];
    pub const DPS: Color = [180, 50, 50, 255];
    pub const HPS: Color = [50, 180, 50, 255];
    pub const TPS: Color = [50, 100, 180, 255];
    pub const DTPS: Color = [180, 80, 80, 255];
    pub const ABS: Color = [100, 150, 200, 255];
    pub const APM: Color = [140, 140, 140, 255];
    pub const INTERRUPTS: Color = [180, 130, 50, 255];
    pub const BOSS_BAR: Color = [200, 50, 50, 255];
    pub const FRAME_BG: Color = [40, 40, 40, 200];

    pub fn for_key(key: &str) -> Color {
        use crate::MetricType as M;
        match M::from_config_key(key) {
            Some(M::Dps | M::EDps | M::BossDps) | None => DPS,
            Some(M::Hps | M::EHps | M::Htps) => HPS,
            Some(M::Tps) => TPS,
            Some(M::Dtps | M::IncomingDamage) => DTPS,
            Some(M::Apm) => APM,
            Some(M::Interrupts) => INTERRUPTS,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Appearance Config
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClassIconMode {
    None,
    /// Role-tinted
    #[default]
    Class,
    /// Full color
    Discipline,
}

// ─────────────────────────────────────────────────────────────────────────────
// Class Color Config
// ─────────────────────────────────────────────────────────────────────────────

/// Each field covers a mirror-class pair (Imperial / Republic)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassColorConfig {
    #[serde(default = "default_class_color_sorcerer")]
    pub sorcerer_sage: Color,
    #[serde(default = "default_class_color_assassin")]
    pub assassin_shadow: Color,
    #[serde(default = "default_class_color_juggernaut")]
    pub juggernaut_guardian: Color,
    #[serde(default = "default_class_color_marauder")]
    pub marauder_sentinel: Color,
    #[serde(default = "default_class_color_mercenary")]
    pub mercenary_commando: Color,
    #[serde(default = "default_class_color_powertech")]
    pub powertech_vanguard: Color,
    #[serde(default = "default_class_color_operative")]
    pub operative_scoundrel: Color,
    #[serde(default = "default_class_color_sniper")]
    pub sniper_gunslinger: Color,
}

fn default_class_color_sorcerer() -> Color {
    [128, 64, 192, 255]
}
fn default_class_color_assassin() -> Color {
    [90, 48, 128, 255]
}
fn default_class_color_juggernaut() -> Color {
    [192, 48, 48, 255]
}
fn default_class_color_marauder() -> Color {
    [208, 80, 32, 255]
}
fn default_class_color_mercenary() -> Color {
    [64, 128, 64, 255]
}
fn default_class_color_powertech() -> Color {
    [192, 104, 32, 255]
}
fn default_class_color_operative() -> Color {
    [96, 120, 48, 255]
}
fn default_class_color_sniper() -> Color {
    [192, 160, 32, 255]
}

impl Default for ClassColorConfig {
    fn default() -> Self {
        Self {
            sorcerer_sage: default_class_color_sorcerer(),
            assassin_shadow: default_class_color_assassin(),
            juggernaut_guardian: default_class_color_juggernaut(),
            marauder_sentinel: default_class_color_marauder(),
            mercenary_commando: default_class_color_mercenary(),
            powertech_vanguard: default_class_color_powertech(),
            operative_scoundrel: default_class_color_operative(),
            sniper_gunslinger: default_class_color_sniper(),
        }
    }
}

impl ClassColorConfig {
    /// Imperial or Republic name; `None` falls back to the configured bar color
    pub fn for_class_name(&self, name: &str) -> Option<Color> {
        match name {
            "Sorcerer" | "Sage" => Some(self.sorcerer_sage),
            "Assassin" | "Shadow" => Some(self.assassin_shadow),
            "Juggernaut" | "Guardian" => Some(self.juggernaut_guardian),
            "Marauder" | "Sentinel" => Some(self.marauder_sentinel),
            "Mercenary" | "Commando" => Some(self.mercenary_commando),
            "Powertech" | "Vanguard" => Some(self.powertech_vanguard),
            "Operative" | "Scoundrel" => Some(self.operative_scoundrel),
            "Sniper" | "Gunslinger" => Some(self.sniper_gunslinger),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayAppearanceConfig {
    #[serde(default = "default_true")]
    pub show_header: bool,
    #[serde(default = "default_true")]
    pub show_footer: bool,
    #[serde(default = "default_true")]
    pub show_class_icons: bool,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default = "default_bar_color")]
    pub bar_color: Color,
    /// The local player takes the last row, with their rank, when cut from the list
    #[serde(default)]
    pub always_show_self: bool,
    #[serde(default)]
    pub show_rank: bool,
    /// Rows shrink below the overlay's scale until up to `max_entries` fit the window
    #[serde(default)]
    pub shrink_to_fit: bool,
    /// Only applies with `shrink_to_fit`
    #[serde(default = "default_max_entries")]
    pub max_entries: u8,
    /// See `metric_template`
    #[serde(default = "default_metric_template")]
    pub template: String,
    #[serde(default, skip_serializing, rename = "show_total")]
    pub legacy_show_total: Option<bool>,
    #[serde(default, skip_serializing, rename = "show_per_second")]
    pub legacy_show_per_second: Option<bool>,
    #[serde(default = "default_true")]
    pub show_percent: bool,
    #[serde(default = "default_true")]
    pub show_duration: bool,
    /// Falls back to `bar_color` when class is unknown
    #[serde(default)]
    pub use_class_color: bool,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
    /// Pixels (0 = connected); `None` follows `OverlaySettings::bar_gap_for`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_gap: Option<f32>,
    #[serde(default, skip_serializing, rename = "bar_spacing")]
    pub legacy_bar_spacing: Option<f32>,
    #[serde(default, skip_serializing, rename = "bar_radius")]
    pub legacy_bar_radius: Option<f32>,
    #[serde(default, skip_serializing, rename = "bar_spacing_ratio")]
    pub legacy_bar_spacing_ratio: Option<f32>,
    #[serde(default, skip_serializing_if = "MetricOverrides::is_empty")]
    pub overrides: MetricOverrides,
}

/// `None` inherits the global `OverlaySettings::metric_*` option
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetricOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_empty_bars: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_from_bottom: Option<bool>,
    #[serde(skip_serializing, rename = "scaling_factor")]
    pub legacy_bar_thickness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_icon_mode: Option<ClassIconMode>,
    #[serde(skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(skip_serializing, rename = "show_background_bar")]
    pub legacy_show_background_bar: Option<bool>,
    #[serde(skip_serializing, rename = "gradient_intensity")]
    pub legacy_gradient_intensity: Option<f32>,
}

impl MetricOverrides {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricOptions {
    pub show_empty_bars: bool,
    pub stack_from_bottom: bool,
    pub class_icon_mode: ClassIconMode,
}

fn default_metric_template() -> String {
    "{rate}".to_string()
}

pub const MAX_BAR_GAP: f32 = 40.0;
pub const MAX_METRIC_ENTRIES: u8 = 16;

fn default_max_entries() -> u8 {
    MAX_METRIC_ENTRIES
}

pub(crate) fn default_bar_gap() -> f32 {
    2.0
}

/// Marks a config written before `metric_bar_gap` existed
pub(crate) fn unmigrated_bar_gap() -> f32 {
    -1.0
}

fn default_bar_color() -> Color {
    overlay_colors::DPS
}

impl Default for OverlayAppearanceConfig {
    fn default() -> Self {
        Self {
            show_header: true,
            show_footer: true,
            show_class_icons: true,
            legacy_font_color: None,
            bar_color: overlay_colors::DPS,
            always_show_self: false,
            show_rank: false,
            shrink_to_fit: false,
            max_entries: MAX_METRIC_ENTRIES,
            template: default_metric_template(),
            legacy_show_total: None,
            legacy_show_per_second: None,
            show_percent: true,
            show_duration: true,
            use_class_color: false,
            legacy_bar_gradient: None,
            bar_gap: None,
            legacy_bar_spacing: None,
            legacy_bar_radius: None,
            legacy_bar_spacing_ratio: None,
            overrides: MetricOverrides::default(),
        }
    }
}

impl OverlayAppearanceConfig {
    pub fn default_for_type(key: &str) -> Self {
        Self {
            bar_color: overlay_colors::for_key(key),
            ..Self::default()
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Position
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayPositionConfig {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_id: Option<String>,
}

impl Default for OverlayPositionConfig {
    fn default() -> Self {
        Self {
            x: 50,
            y: 50,
            width: 280,
            height: 200,
            monitor_id: None,
        }
    }
}
