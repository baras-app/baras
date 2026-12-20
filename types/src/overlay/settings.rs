//! Overlay profiles and combined overlay settings

use crate::appearance::{MAX_BAR_GAP, default_bar_gap, unmigrated_bar_gap};
use crate::serde_defaults::default_true;
use crate::{
    AbilityCastOverlayConfig, AlertsOverlayConfig, BossHealthConfig, BossPriorityOverlayConfig, ChallengeOverlayConfig,
    ClassColorConfig, ClassIconMode, CombatTimeOverlayConfig, CooldownTrackerConfig, DotTrackerConfig, EffectsConfig,
    EnemyFramesConfig, FrameStyle, FrameStyleOverride, MetricOptions, MetricOverrides, MetricType, NotesOverlayConfig,
    OperationTimerOverlayConfig, OverlayAppearanceConfig, OverlayPositionConfig, OverlayType, PersonalOverlayConfig,
    ProfileMatch, PvpScorecardOverlayConfig, RaidOverlaySettings, TimerOverlayConfig,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Profiles
// ─────────────────────────────────────────────────────────────────────────────

/// Maximum number of profiles a user can create
pub const MAX_PROFILES: usize = 12;

/// A named snapshot of all overlay settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayProfile {
    pub name: String,
    /// Conditions that load this profile automatically
    #[serde(default, rename = "match")]
    pub match_rule: ProfileMatch,
    /// Loads when no profile's conditions match
    #[serde(default)]
    pub is_default: bool,
    /// Position in the profile list; breaks ties between equal matches
    #[serde(default)]
    pub order: u16,
    pub settings: OverlaySettings,
}

impl OverlayProfile {
    pub fn new(name: String, settings: OverlaySettings) -> Self {
        Self {
            name,
            match_rule: ProfileMatch::default(),
            is_default: false,
            order: 0,
            settings,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Settings (combined)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySettings {
    #[serde(default)]
    pub positions: HashMap<String, OverlayPositionConfig>,
    #[serde(default)]
    pub appearances: HashMap<String, OverlayAppearanceConfig>,
    #[serde(default, alias = "visibility")]
    pub enabled: HashMap<String, bool>,
    /// Global font family for all overlay text. Empty = bundled default (Inter).
    #[serde(default = "default_overlay_font_family")]
    pub overlay_font_family: String,
    /// Window chrome applied to every overlay unless overridden
    #[serde(default = "unmigrated_frame_style")]
    pub frame_style: FrameStyle,
    /// Per-overlay chrome and font overrides, keyed like `positions`
    #[serde(default)]
    pub frame_overrides: HashMap<String, FrameStyleOverride>,
    /// Fixed render scale of each list overlay, keyed like `positions`; the
    /// window size only sets bounds. Filled by `migrate_legacy`.
    #[serde(default)]
    pub scales: HashMap<String, f32>,
    #[serde(default)]
    pub personal_overlay: PersonalOverlayConfig,
    #[serde(default = "default_true")]
    pub metric_show_empty_bars: bool,
    #[serde(default)]
    pub metric_stack_from_bottom: bool,
    /// Pre-scale-only bar thickness of the metric overlays; read once by `migrate_bar_thickness`
    #[serde(default, skip_serializing, rename = "metric_scaling_factor")]
    pub legacy_metric_bar_thickness: Option<f32>,
    /// Gap between metric bars in pixels, unscaled; overlays may override it
    /// with `OverlayAppearanceConfig::bar_gap`
    #[serde(default = "unmigrated_bar_gap")]
    pub metric_bar_gap: f32,
    /// Pre-`metric_bar_gap` gap as a fraction of bar height; read once by `migrate_legacy`
    #[serde(default, skip_serializing, rename = "metric_bar_spacing")]
    pub legacy_metric_bar_spacing: Option<f32>,
    /// Pre-`FrameStyle::element_radius` metric bar radius; read once by `migrate_bar_radius`
    #[serde(default, skip_serializing, rename = "metric_bar_radius")]
    pub legacy_metric_bar_radius: Option<f32>,
    /// Pre-`FrameStyle::font_scale` value of the metric overlays; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "metric_font_scale")]
    pub legacy_metric_font_scale: Option<f32>,
    /// Pre-`FrameStyle::bar_gradient` metric value; read once by `migrate_bar_gradient`
    #[serde(default, skip_serializing, rename = "metric_gradient_intensity")]
    pub legacy_metric_gradient_intensity: Option<f32>,
    /// When true, metric overlay backgrounds shrink to fit content
    #[serde(default)]
    pub metric_dynamic_background: bool,
    /// Pre-`FrameStyle::bar_track` metric toggle; read once by `migrate_bar_track`
    #[serde(default, skip_serializing, rename = "metric_show_background_bar")]
    pub legacy_metric_show_background_bar: Option<bool>,
    /// Pre-`METRIC_STYLE_KEY` content opacity of the metric overlays; read once by `migrate_legacy`
    #[serde(default, skip_serializing, rename = "metric_content_opacity")]
    pub legacy_metric_content_opacity: Option<u8>,
    #[serde(default)]
    pub class_icon_mode: ClassIconMode,
    #[serde(default)]
    pub default_appearances: HashMap<String, OverlayAppearanceConfig>,
    #[serde(default)]
    pub raid_overlay: RaidOverlaySettings,
    #[serde(default)]
    pub boss_health: BossHealthConfig,
    #[serde(default, alias = "timer_overlay")]
    pub timers_a_overlay: TimerOverlayConfig,
    #[serde(default)]
    pub timers_b_overlay: TimerOverlayConfig,
    #[serde(default)]
    pub effects_overlay: TimerOverlayConfig,
    #[serde(default)]
    pub challenge_overlay: ChallengeOverlayConfig,
    #[serde(default)]
    pub alerts_overlay: AlertsOverlayConfig,
    #[serde(default, alias = "personal_buffs")]
    pub effects_a: EffectsConfig,
    #[serde(default, alias = "personal_debuffs")]
    pub effects_b: EffectsConfig,
    #[serde(default)]
    pub effects_c: EffectsConfig,
    #[serde(default)]
    pub cooldown_tracker: CooldownTrackerConfig,
    #[serde(default)]
    pub cooldown_tracker_b: CooldownTrackerConfig,
    #[serde(default)]
    pub dot_tracker: DotTrackerConfig,
    #[serde(default)]
    pub notes_overlay: NotesOverlayConfig,
    #[serde(default)]
    pub combat_time: CombatTimeOverlayConfig,
    #[serde(default)]
    pub boss_priority: BossPriorityOverlayConfig,
    #[serde(default)]
    pub operation_timer: OperationTimerOverlayConfig,
    #[serde(default)]
    pub enemy_frames: EnemyFramesConfig,
    #[serde(default)]
    pub ability_cast: AbilityCastOverlayConfig,
    #[serde(default)]
    pub pvp_scorecard: PvpScorecardOverlayConfig,
    // Pre-`frame_overrides` per-overlay opacities; read once by `migrate_legacy`
    #[serde(default, skip_serializing)]
    metric_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    personal_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    raid_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    boss_health_opacity: Option<u8>,
    #[serde(default, skip_serializing, alias = "timer_opacity")]
    timers_a_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    timers_b_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    effects_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    challenge_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    alerts_opacity: Option<u8>,
    #[serde(default, skip_serializing, alias = "personal_buffs_opacity")]
    effects_a_opacity: Option<u8>,
    #[serde(default, skip_serializing, alias = "personal_debuffs_opacity")]
    effects_b_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    effects_c_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    cooldown_tracker_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    cooldown_tracker_b_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    dot_tracker_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    notes_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    combat_time_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    operation_timer_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    enemy_frames_opacity: Option<u8>,
    #[serde(default, skip_serializing)]
    ability_cast_opacity: Option<u8>,
    /// One-shot overlay animations: the cooldown ready pulse and the timer
    /// emphasis flash. Off unless the user opts in
    #[serde(default)]
    pub animations: bool,
    /// Countdown dimming over icons with a duration (effects, cooldowns, DoT
    /// tracker, boss health, raid frames)
    #[serde(default = "default_true")]
    pub icon_wipe: bool,
    /// Per-archetype bar colors used when `use_class_color` is enabled on a metric overlay.
    #[serde(default)]
    pub class_colors: ClassColorConfig,
}

/// Whether an overlay draws with the metric style layer between its own
/// overrides and Global: the metric overlays and Challenges
pub fn uses_metric_layer(overlay_type: &str) -> bool {
    MetricType::from_config_key(overlay_type).is_some() || overlay_type == "challenges"
}

/// Default overlay font family. Must match `baras_overlay::DEFAULT_FONT_FAMILY`
/// (the bundled Inter face); kept as a literal here since `baras-types` is the
/// lowest crate and cannot depend on `baras-overlay`.
fn default_overlay_font_family() -> String {
    "Inter".to_string()
}

/// `frame_overrides` key of the style layer shared by the metric overlays and
/// Challenges: between the global style and an overlay's own overrides
pub const METRIC_STYLE_KEY: &str = "metrics";

/// A config without a window style predates `FrameStyle::bar_gradient` too
fn unmigrated_frame_style() -> FrameStyle {
    FrameStyle {
        bar_gradient: crate::frame_style::unmigrated_bar_gradient(),
        bar_outline_color: None,
        legacy_bar_track_tint: Some(false),
        ..FrameStyle::default()
    }
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            // Fits two 8-player cards at 100%, beside the default Alerts window
            positions: HashMap::from([(
                "challenges".to_string(),
                OverlayPositionConfig {
                    x: 1250,
                    y: 50,
                    width: 320,
                    height: 400,
                    monitor_id: None,
                },
            )]),
            appearances: HashMap::new(),
            enabled: HashMap::new(),
            overlay_font_family: default_overlay_font_family(),
            frame_style: FrameStyle::default(),
            // Metric bars start without a track
            frame_overrides: HashMap::from([(
                METRIC_STYLE_KEY.to_string(),
                FrameStyleOverride {
                    bar_track: Some(crate::BarTrack::None),
                    ..Default::default()
                },
            )]),
            scales: OverlayType::all()
                .filter(|kind| legacy_base_size(*kind).is_some())
                .map(|kind| (kind.config_key().to_string(), 1.0))
                .chain([("personal".to_string(), 1.0)])
                .collect(),
            personal_overlay: PersonalOverlayConfig::default(),
            metric_show_empty_bars: true,
            metric_stack_from_bottom: false,
            legacy_metric_bar_thickness: None,
            metric_bar_gap: default_bar_gap(),
            legacy_metric_bar_spacing: None,
            legacy_metric_bar_radius: None,
            legacy_metric_font_scale: None,
            legacy_metric_gradient_intensity: None,
            metric_dynamic_background: false,
            legacy_metric_show_background_bar: None,
            legacy_metric_content_opacity: None,
            class_icon_mode: ClassIconMode::Class,
            default_appearances: HashMap::new(),
            class_colors: ClassColorConfig::default(),
            raid_overlay: RaidOverlaySettings::default(),
            boss_health: BossHealthConfig::default(),
            timers_a_overlay: TimerOverlayConfig::default(),
            timers_b_overlay: TimerOverlayConfig::default(),
            effects_overlay: TimerOverlayConfig::default(),
            challenge_overlay: ChallengeOverlayConfig::default(),
            alerts_overlay: AlertsOverlayConfig::default(),
            effects_a: EffectsConfig::default(),
            effects_b: EffectsConfig::default(),
            effects_c: EffectsConfig::default(),
            cooldown_tracker: CooldownTrackerConfig::default(),
            cooldown_tracker_b: CooldownTrackerConfig::default(),
            dot_tracker: DotTrackerConfig::default(),
            notes_overlay: NotesOverlayConfig::default(),
            combat_time: CombatTimeOverlayConfig::default(),
            boss_priority: BossPriorityOverlayConfig::default(),
            pvp_scorecard: PvpScorecardOverlayConfig::default(),
            operation_timer: OperationTimerOverlayConfig::default(),
            enemy_frames: EnemyFramesConfig::default(),
            ability_cast: AbilityCastOverlayConfig::default(),
            metric_opacity: None,
            personal_opacity: None,
            raid_opacity: None,
            boss_health_opacity: None,
            timers_a_opacity: None,
            timers_b_opacity: None,
            effects_opacity: None,
            challenge_opacity: None,
            alerts_opacity: None,
            effects_a_opacity: None,
            effects_b_opacity: None,
            effects_c_opacity: None,
            cooldown_tracker_opacity: None,
            cooldown_tracker_b_opacity: None,
            dot_tracker_opacity: None,
            notes_opacity: None,
            combat_time_opacity: None,
            operation_timer_opacity: None,
            enemy_frames_opacity: None,
            ability_cast_opacity: None,
            animations: false,
            icon_wipe: true,
        }
    }
}

/// Scale bounds offered for list overlays
pub const MIN_LIST_SCALE: f32 = 0.25;
pub const MAX_LIST_SCALE: f32 = 4.0;

/// Window size at which a list overlay rendered at 100% while it still scaled
/// with its window, `None` for overlays that still do (and Personal Stats,
/// which followed width only; see `list_scale`). Only converts setups saved
/// before scales were stored, so the values must never change.
fn legacy_base_size(kind: OverlayType) -> Option<(f32, f32)> {
    Some(match kind {
        OverlayType::Metric(_) | OverlayType::DotTracker => (280.0, 200.0),
        // Always stored by `migrate_boss_health_scale`, so never derived from this
        OverlayType::BossHealth => (250.0, 100.0),
        OverlayType::TimersA | OverlayType::TimersB => (220.0, 150.0),
        OverlayType::Alerts => (220.0, 120.0),
        OverlayType::Challenges => (320.0, 400.0),
        OverlayType::EffectsA | OverlayType::EffectsB | OverlayType::EffectsC => (300.0, 300.0),
        OverlayType::Cooldowns | OverlayType::CooldownsB => (180.0, 300.0),
        OverlayType::Notes => (400.0, 300.0),
        OverlayType::AbilityCast => (200.0, 240.0),
        OverlayType::BossPriority => (240.0, 210.0),
        _ => return None,
    })
}

/// Where an overlay first opens when it has no saved position, so a new set of
/// overlays doesn't open stacked in one corner
fn default_origin(overlay_type: &str) -> (i32, i32) {
    match overlay_type {
        "dps" | "edps" | "bossdps" => (50, 50),
        "hps" | "ehps" => (50, 310),
        "tps" => (50, 570),
        "incoming_damage" => (50, 830),
        "dtps" => (350, 50),
        "abs" => (350, 310),
        "apm" => (350, 570),
        "interrupts" => (350, 830),
        "personal" => (1250, 470),
        "raid" => (650, 50),
        "boss_health" => (650, 280),
        "timers_a" => (650, 510),
        "timers_b" => (650, 740),
        "challenges" => (950, 50),
        "alerts" => (950, 400),
        "effects_a" => (350, 200),
        "effects_b" => (350, 280),
        "effects_c" => (350, 360),
        "cooldowns" => (50, 500),
        "cooldowns_b" => (250, 500),
        "dot_tracker" => (50, 650),
        "notes" => (950, 550),
        "combat_time" => (400, 100),
        "operation_timer" => (400, 200),
        "enemy_frames" => (900, 200),
        "ability_cast" => (50, 800),
        "pvp_scorecard" => (350, 620),
        "boss_priority" => (950, 160),
        _ => (50, 50),
    }
}

impl OverlaySettings {
    pub fn get_position(&self, overlay_type: &str) -> OverlayPositionConfig {
        self.positions.get(overlay_type).cloned().unwrap_or_else(|| {
            let (x, y) = default_origin(overlay_type);
            let default = OverlayPositionConfig {
                x,
                y,
                ..OverlayPositionConfig::default()
            };
            if MetricType::from_config_key(overlay_type).is_some() {
                // Eight players and the total at 100%
                return OverlayPositionConfig { height: 240, ..default };
            }
            match overlay_type {
                // The default stat rows at 100%
                "personal" => OverlayPositionConfig {
                    width: 200,
                    height: 175,
                    ..default
                },
                // Readouts fill their window
                "combat_time" => OverlayPositionConfig {
                    width: 160,
                    height: 80,
                    ..default
                },
                "operation_timer" => OverlayPositionConfig {
                    width: 180,
                    height: 80,
                    ..default
                },
                // its base size: a short bar over seven rows
                "boss_priority" => OverlayPositionConfig {
                    width: 240,
                    height: 210,
                    ..default
                },
                _ => default,
            }
        })
    }

    pub fn set_position(&mut self, overlay_type: &str, config: OverlayPositionConfig) {
        self.positions.insert(overlay_type.to_string(), config);
    }

    pub fn get_appearance(&self, overlay_type: &str) -> OverlayAppearanceConfig {
        self.appearances.get(overlay_type).cloned().unwrap_or_default()
    }

    pub fn set_appearance(&mut self, overlay_type: &str, config: OverlayAppearanceConfig) {
        self.appearances.insert(overlay_type.to_string(), config);
    }

    /// Render scale of a list overlay, `None` for overlays that scale with
    /// their window. An overlay without a stored scale gets the one its saved
    /// window size produced under the old window-driven model.
    pub fn list_scale(&self, overlay_type: &str) -> Option<f32> {
        let kind = OverlayType::from_config_key(overlay_type)?;
        let pos = self.legacy_position(overlay_type);
        let legacy = match kind {
            // Its text followed the window width alone: 100% at 200px
            OverlayType::Personal => pos.width as f32 / 200.0,
            _ => {
                let (base_w, base_h) = legacy_base_size(kind)?;
                ((pos.width as f32 / base_w) * (pos.height as f32 / base_h)).sqrt()
            }
        };
        Some(self.scales.get(overlay_type).copied().unwrap_or(legacy))
    }

    /// The saved window, or the default one from before scales were stored:
    /// what an overlay was drawn in when its size still came from the window
    fn legacy_position(&self, overlay_type: &str) -> OverlayPositionConfig {
        self.positions.get(overlay_type).cloned().unwrap_or(match overlay_type {
            "personal" => OverlayPositionConfig {
                height: 240,
                ..Default::default()
            },
            "boss_priority" => OverlayPositionConfig {
                width: 240,
                height: 210,
                ..Default::default()
            },
            _ => OverlayPositionConfig::default(),
        })
    }

    pub fn set_list_scale(&mut self, overlay_type: &str, scale: f32) {
        self.scales
            .insert(overlay_type.to_string(), scale.clamp(MIN_LIST_SCALE, MAX_LIST_SCALE));
    }

    /// Pin every list overlay's scale to what it currently renders at, so
    /// later window resizes stop changing it. Stored scales are left alone.
    fn freeze_list_scales(&mut self) {
        for key in OverlayType::all().map(|kind| kind.config_key()) {
            if !self.scales.contains_key(key)
                && let Some(scale) = self.list_scale(key)
            {
                self.scales.insert(key.to_string(), scale);
            }
        }
    }

    /// Turn the old bar spacing (a fraction of bar height, scaled with the
    /// overlay) into pixel gaps: the global one as drawn at 100% scale, plus an
    /// override on each placed overlay whose scale drew it differently.
    fn migrate_bar_gaps(&mut self) {
        /// Metric bar height at 100% scale and thickness
        const BASE_BAR_HEIGHT: f32 = 20.0;
        let gap = |ratio: f32, thickness: f32, scale: f32| {
            (ratio.clamp(0.0, 0.6) * BASE_BAR_HEIGHT * thickness.clamp(0.3, 2.0) * scale)
                .round()
                .min(MAX_BAR_GAP)
        };
        let legacy = &mut self.challenge_overlay.legacy;
        let challenge_ratio = legacy.bar_spacing_ratio.take().unwrap_or(0.2);
        if legacy.bar_gap.is_some_and(|g| g < 0.0) {
            /// Challenge bar height at 100% scale
            const CHALLENGE_BAR_HEIGHT: f32 = 18.0;
            let scale = self.list_scale("challenges").unwrap_or(1.0);
            self.challenge_overlay.legacy.bar_gap = Some(gap(
                challenge_ratio * CHALLENGE_BAR_HEIGHT / BASE_BAR_HEIGHT,
                1.0,
                scale,
            ));
        }

        let ratio = self.legacy_metric_bar_spacing.take().unwrap_or(0.2);
        let global_thickness = self.legacy_metric_bar_thickness.unwrap_or(1.0);
        let migrate = self.metric_bar_gap < 0.0;
        if migrate {
            self.metric_bar_gap = gap(ratio, global_thickness, 1.0);
        }
        for key in MetricType::keys() {
            let a = self.appearances.get_mut(key);
            let old = a.and_then(|a| a.legacy_bar_spacing.take().or(a.legacy_bar_spacing_ratio.take()));
            if !migrate {
                continue;
            }
            let thickness = self
                .appearances
                .get(key)
                .and_then(|a| a.overrides.legacy_bar_thickness)
                .unwrap_or(global_thickness);
            let scale = match self.positions.contains_key(key) {
                true => self.list_scale(key).unwrap_or(1.0),
                false => 1.0,
            };
            let px = gap(old.unwrap_or(ratio), thickness, scale);
            if px != self.metric_bar_gap {
                self.appearances
                    .entry(key.to_string())
                    .or_insert_with(|| OverlayAppearanceConfig::default_for_type(key))
                    .bar_gap = Some(px);
            }
        }
    }

    /// Move the challenge overlay's own bar style into its shared metric
    /// appearance: plain fields directly, the options shared by metric overlays
    /// as overrides where they differ from the global value
    fn migrate_challenge_style(&mut self) {
        let legacy = std::mem::take(&mut self.challenge_overlay.legacy);
        if legacy.font_color.is_none() && legacy.bar_gap.is_none() {
            return;
        }
        let differs = |v: Option<bool>, global: bool| v.filter(|&v| v != global);
        let overrides = MetricOverrides {
            legacy_font_scale: legacy.font_scale,
            dynamic_background: differs(legacy.dynamic_background, self.metric_dynamic_background),
            legacy_show_background_bar: legacy.show_background_bar,
            ..Default::default()
        };
        let a = self
            .appearances
            .entry("challenges".to_string())
            .or_insert_with(|| OverlayAppearanceConfig::default_for_type("challenges"));
        a.legacy_font_color = legacy.font_color.or(a.legacy_font_color);
        a.bar_color = legacy.default_bar_color.unwrap_or(a.bar_color);
        a.show_footer = legacy.show_footer.unwrap_or(a.show_footer);
        a.show_duration = legacy.show_duration.unwrap_or(a.show_duration);
        a.legacy_bar_gradient = legacy.bar_gradient.or(a.legacy_bar_gradient);
        a.bar_gap = legacy.bar_gap.filter(|&g| g != self.metric_bar_gap);
        a.overrides = overrides;
    }

    /// Move the old per-overlay `*_opacity` fields into `frame_overrides`, old
    /// bar spacing fractions into pixel gaps, and the old metric column toggles
    /// into templates; freeze list overlay scales.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub fn migrate_legacy(&mut self) {
        self.migrate_boss_health_scale();
        self.freeze_list_scales();
        self.migrate_bar_gaps();
        self.migrate_challenge_style();
        self.migrate_text_color();
        self.migrate_font_scale();
        self.migrate_bar_thickness();
        self.migrate_bar_radius();
        self.migrate_challenge_scale();
        if let Some(opacity) = self.legacy_metric_content_opacity.take() {
            let layer = self.frame_overrides.entry(METRIC_STYLE_KEY.to_string()).or_default();
            layer.content_opacity = layer.content_opacity.or(Some(opacity));
        }
        self.migrate_bar_gradient();
        self.migrate_bar_track();
        self.migrate_max_entries();
        // The bar outline drew in the border color until it had its own
        if self.frame_style.bar_outline_color.is_none() {
            self.frame_style.bar_outline_color = Some(self.frame_style.border_color);
            for o in self.frame_overrides.values_mut() {
                o.bar_outline_color = o.bar_outline_color.or(o.border_color);
            }
        }
        for effects in [&mut self.effects_a, &mut self.effects_b, &mut self.effects_c] {
            effects.migrate_layout();
        }
        // After the layout: icon layouts sized their text by the icon
        self.migrate_icon_size();
        for a in self
            .appearances
            .values_mut()
            .chain(self.default_appearances.values_mut())
        {
            let (per_second, total) = (a.legacy_show_per_second.take(), a.legacy_show_total.take());
            if per_second.is_some() || total.is_some() {
                a.template = match (per_second.unwrap_or(true), total.unwrap_or(false)) {
                    (true, true) => "{total} | {rate}",
                    (true, false) => "{rate}",
                    (false, true) => "{total}",
                    (false, false) => "",
                }
                .to_string();
            }
        }

        // The raid and legacy effects overlays never drew this background
        self.raid_opacity = None;
        self.effects_opacity = None;

        let global = self.frame_style.opacity;
        let metric = self.metric_opacity.take();
        let single = [
            ("personal", self.personal_opacity.take()),
            ("boss_health", self.boss_health_opacity.take()),
            ("timers_a", self.timers_a_opacity.take()),
            ("timers_b", self.timers_b_opacity.take()),
            ("challenges", self.challenge_opacity.take()),
            ("alerts", self.alerts_opacity.take()),
            ("effects_a", self.effects_a_opacity.take()),
            ("effects_b", self.effects_b_opacity.take()),
            ("effects_c", self.effects_c_opacity.take()),
            ("cooldowns", self.cooldown_tracker_opacity.take()),
            ("cooldowns_b", self.cooldown_tracker_b_opacity.take()),
            ("dot_tracker", self.dot_tracker_opacity.take()),
            ("notes", self.notes_opacity.take()),
            ("combat_time", self.combat_time_opacity.take()),
            ("operation_timer", self.operation_timer_opacity.take()),
            ("enemy_frames", self.enemy_frames_opacity.take()),
            ("ability_cast", self.ability_cast_opacity.take()),
        ];
        let legacy = MetricType::keys().map(|k| (k, metric)).chain(single);
        for (key, opacity) in legacy {
            if let Some(opacity) = opacity
                && opacity != global
            {
                self.frame_overrides.entry(key.to_string()).or_default().opacity = Some(opacity);
            }
        }
    }

    /// The global metric options with one overlay's overrides applied
    pub fn metric_options_for(&self, o: &MetricOverrides) -> MetricOptions {
        MetricOptions {
            show_empty_bars: o.show_empty_bars.unwrap_or(self.metric_show_empty_bars),
            stack_from_bottom: o.stack_from_bottom.unwrap_or(self.metric_stack_from_bottom),
            class_icon_mode: o.class_icon_mode.unwrap_or(self.class_icon_mode),
            dynamic_background: o.dynamic_background.unwrap_or(self.metric_dynamic_background),
        }
    }

    /// The overlay's own overrides, then the metric layer's (metric overlays
    /// and Challenges), then the global style. `METRIC_STYLE_KEY` resolves the layer itself
    pub fn frame_style_for(&self, overlay_type: &str) -> FrameStyle {
        self.style_layers(overlay_type)
            .rev()
            .fold(self.frame_style, |style, o| style.with_override(o))
    }

    /// Whether an overlay sets any value it would otherwise take from Global
    /// or the metric layer
    pub fn has_overrides(&self, overlay_type: &str) -> bool {
        self.frame_overrides.get(overlay_type).is_some_and(|o| !o.is_empty())
            || self
                .appearances
                .get(overlay_type)
                .is_some_and(|a| !a.overrides.is_empty() || a.bar_gap.is_some())
    }

    /// Every overlay follows Global and the metric layer again; the layer stays
    pub fn clear_overrides(&mut self) {
        self.frame_overrides.retain(|key, _| key == METRIC_STYLE_KEY);
        for a in self.appearances.values_mut() {
            a.overrides = MetricOverrides::default();
            a.bar_gap = None;
        }
    }

    pub fn font_family_for(&self, overlay_type: &str) -> &str {
        self.style_layers(overlay_type)
            .find_map(|o| o.font_family.as_deref())
            .unwrap_or(&self.overlay_font_family)
    }

    /// The overrides an overlay draws with, the one that wins first
    fn style_layers(&self, overlay_type: &str) -> impl DoubleEndedIterator<Item = &FrameStyleOverride> {
        let layer = uses_metric_layer(overlay_type)
            .then(|| self.frame_overrides.get(METRIC_STYLE_KEY))
            .flatten();
        self.frame_overrides.get(overlay_type).into_iter().chain(layer)
    }

    pub fn is_enabled(&self, overlay_type: &str) -> bool {
        self.enabled.get(overlay_type).copied().unwrap_or(false)
    }

    pub fn set_enabled(&mut self, overlay_type: &str, enabled: bool) {
        self.enabled.insert(overlay_type.to_string(), enabled);
    }

    pub fn enabled_types(&self) -> Vec<String> {
        self.enabled
            .iter()
            .filter_map(|(k, &v)| if v { Some(k.clone()) } else { None })
            .collect()
    }
}

#[cfg(test)]
mod challenge_style_tests {
    use super::*;
    use crate::BarTrack;

    const OLD: &str = r#"
[challenge_overlay]
font_color = [200, 200, 200, 255]
default_bar_color = [180, 50, 50, 255]
show_footer = false
show_duration = true
max_display = 3
layout = "horizontal"
show_background_bar = true
font_scale = 1.0
dynamic_background = false
bar_gradient = false
bar_gap = 6.0
visible_challenges = 2
stack_from_end = true
"#;

    #[test]
    fn old_challenge_style_moves_to_shared_appearance() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();

        let c = &s.challenge_overlay;
        assert_eq!((c.cards, c.stack_from_end), (2, true));
        let a = &s.appearances["challenges"];
        assert_eq!(s.frame_style_for("challenges").text_color, [200, 200, 200, 255]);
        assert_eq!(a.bar_color, [180, 50, 50, 255]);
        assert!(!a.show_footer && a.show_duration);
        assert_eq!(s.frame_style_for("challenges").bar_gradient, 0.0);
        assert_eq!(a.bar_gap, Some(6.0));
        // Only values that differ from the global metric options become overrides
        assert_eq!(s.frame_style_for("challenges").bar_track, BarTrack::Dark);
        assert_eq!(a.overrides.dynamic_background, None);
        assert_eq!(s.frame_style_for("challenges").font_scale, 1.0);

        // Legacy fields are never written back, so a second load changes nothing
        let saved = toml::to_string(&s).unwrap();
        let section = saved
            .split("[challenge_overlay]")
            .nth(1)
            .unwrap()
            .split("\n[")
            .next()
            .unwrap();
        assert!(
            !section.contains("bar_color") && !section.contains("font_scale"),
            "{section}"
        );
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.appearances["challenges"].bar_color, [180, 50, 50, 255]);
        assert_eq!(again.appearances["challenges"].overrides, a.overrides);
    }
}

#[cfg(test)]
mod effects_layout_tests {
    use super::*;
    use crate::EffectsLayout;

    const OLD: &str = r#"
[effects_a]
layout_vertical = true
layout_bar = true

[effects_b]
layout_vertical = true
layout_bar = false

[effects_c]
layout_vertical = false
layout_bar = false
"#;

    #[test]
    fn old_layout_checkboxes_become_one_layout() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        let layouts = |s: &OverlaySettings| [s.effects_a.layout, s.effects_b.layout, s.effects_c.layout];
        let expected = [EffectsLayout::Bar, EffectsLayout::Vertical, EffectsLayout::Horizontal];
        assert_eq!(layouts(&s), expected);

        // The checkboxes are never written back, and the layout survives a second load
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("layout_vertical") && !saved.contains("layout_bar = true"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(layouts(&again), expected);
    }
}

#[cfg(test)]
mod default_position_tests {
    use super::*;

    #[test]
    fn recommended_defaults_do_not_overlap() {
        let s = OverlaySettings::default();
        let keys = ["dps", "hps", "timers_a", "alerts", "boss_health", "raid", "challenges"];
        let rects: Vec<_> = keys.iter().map(|k| (*k, s.get_position(k))).collect();
        for (k, p) in &rects {
            assert!(p.x >= 0 && p.y >= 0, "{k} off screen");
            assert!(
                p.x + p.width as i32 <= 1920 && p.y + p.height as i32 <= 1080,
                "{k} past 1920x1080"
            );
        }
        for (i, (ka, a)) in rects.iter().enumerate() {
            for (kb, b) in &rects[i + 1..] {
                let apart = a.x + a.width as i32 <= b.x
                    || b.x + b.width as i32 <= a.x
                    || a.y + a.height as i32 <= b.y
                    || b.y + b.height as i32 <= a.y;
                assert!(apart, "{ka} overlaps {kb}");
            }
        }
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    /// New setups start at 100%, but a file from before scales were stored must
    /// keep the size each overlay was drawn at
    #[test]
    fn only_new_setups_start_at_full_scale() {
        let fresh = OverlaySettings::default();
        assert!(fresh.scales.values().all(|s| *s == 1.0));

        let mut old: OverlaySettings =
            toml::from_str("[positions.alerts]\nx = 0\ny = 0\nwidth = 440\nheight = 240\n").unwrap();
        old.migrate_legacy();
        assert_eq!(old.list_scale("alerts"), Some(2.0));
        // Never moved, so never saved: they were drawn in the default window
        for (key, scale) in [("timers_a", 1.3027), ("challenges", 0.6614)] {
            let unmoved = old.list_scale(key).unwrap();
            assert!((unmoved - scale).abs() < 0.001, "{key} {unmoved}");
        }
    }
}

#[cfg(test)]
mod personal_scale_tests {
    use super::*;

    #[test]
    fn personal_stats_keep_the_size_their_width_gave() {
        let old = "[positions.personal]\nx = 0\ny = 0\nwidth = 300\nheight = 600\nmonitor_id = \"m\"\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.scales.get("personal"), Some(&1.5));
        // A fresh setup starts at 100%
        assert_eq!(OverlaySettings::default().list_scale("personal"), Some(1.0));
    }
}
