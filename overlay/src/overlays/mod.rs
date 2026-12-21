//! Complete overlay implementations
//!
//! Each overlay type is a self-contained window that displays specific
//! combat information. Overlays use the OverlayFrame for common chrome
//! and the platform layer for window management.
//!
//! # Overlay Trait
//!
//! All overlays implement the `Overlay` trait, which provides a unified
//! interface for the application layer to interact with any overlay type.

mod ability_cast;
mod alerts;
mod boss_health;
mod boss_priority;
mod challenges;
mod combat_time;
mod cooldowns;
mod dot_tracker;
mod effects;
mod enemy_frames;
mod metric;
mod notes;
mod operation_timer;
mod personal;
mod pvp_scorecard;
mod raid;
mod samples;
mod timers;

pub use ability_cast::{AbilityCastData, AbilityCastEntry, AbilityCastOverlay};
pub use alerts::{AlertEntry, AlertsData, AlertsOverlay};
pub use boss_health::{BossEffectIcon, BossHealthData, BossHealthOverlay};
pub use boss_priority::{BossPriorityAbility, BossPriorityData, BossPriorityOverlay, BossPriorityRow};
pub use challenges::{ChallengeData, ChallengeEntry, ChallengeOverlay, PlayerContribution};
pub use combat_time::{CombatTimeData, CombatTimeOverlay};
pub use cooldowns::{CooldownData, CooldownEntry, CooldownOverlay};
pub use dot_tracker::{DotEntry, DotTarget, DotTrackerData, DotTrackerOverlay};
pub use effects::{EffectEntry, EffectsData, EffectsOverlay};
pub use enemy_frames::{EnemyFrame, EnemyFramesData, EnemyFramesOverlay};
pub use metric::{MetricData, MetricEntry, MetricOverlay};
pub use notes::{NotesData, NotesOverlay};
pub use operation_timer::{OperationTimerData, OperationTimerOverlay};
pub use personal::{PersonalOverlay, PersonalStats};
pub use pvp_scorecard::{PvpScorecardData, PvpScorecardOverlay};
pub use raid::{
    // Effect config bounds (for UI sliders, validation, etc.)
    InteractionMode,
    PlayerRole,
    RaidEffect,
    RaidFrame,
    RaidFrameData,
    RaidGridLayout,
    RaidOverlay,
    SwapState,
    raid_slot_rects,
};
pub use timers::{TimerData, TimerEntry, TimerOverlay};

// ─────────────────────────────────────────────────────────────────────────────
// Registry Action (for raid overlay → service communication)
// ─────────────────────────────────────────────────────────────────────────────

/// Actions that the raid overlay wants to perform on the registry.
/// These are collected by the overlay and polled by the spawn loop.
#[derive(Debug)]
pub enum RaidRegistryAction {
    /// Swap two slots
    SwapSlots(u8, u8),
    /// Clear a specific slot
    ClearSlot(u8),
    /// Clear every slot
    ClearAll,
    /// Ask the app to open screen capture permission.
    CapturePermissionRequired,
    /// Captured pixels and overlay-local slot rectangles.
    DetectNames {
        started_at: std::time::Instant,
        image: crate::capture::CapturedImage,
        slots: Vec<(u8, i32, i32, u32, u32)>,
        result_tx: std::sync::mpsc::Sender<String>,
    },
}

use crate::frame::OverlayFrame;
use crate::stepper::StepRequest;
use baras_core::context::{
    AlertsOverlayConfig, BossHealthConfig, ChallengeOverlayConfig, OverlayAppearanceConfig, PersonalOverlayConfig,
    TimerOverlayConfig,
};
use baras_types::{
    AbilityCastOverlayConfig, ClassColorConfig, ClassIconMode, CombatTimeOverlayConfig, CooldownTrackerConfig,
    DotTrackerConfig, EffectsConfig, EnemyFramesConfig, MetricOptions, NotesOverlayConfig, OperationTimerOverlayConfig,
    OverlayType, RaidOverlaySettings,
};

// ─────────────────────────────────────────────────────────────────────────────
// Data Types
// ─────────────────────────────────────────────────────────────────────────────

/// Data that can be sent to overlays for display updates
#[derive(Debug, Clone)]
pub enum OverlayData {
    /// Metric entries for DPS/HPS/TPS meters
    Metrics(MetricData),
    /// Personal player statistics
    Personal(PersonalStats),
    /// Raid frame data
    Raid(RaidFrameData),
    /// Boss health bar data
    BossHealth(BossHealthData),
    /// Timer A countdown bars (default)
    TimersA(TimerData),
    /// Timer B countdown bars
    TimersB(TimerData),
    /// Challenge metrics during boss encounters
    Challenges(ChallengeData),
    /// Alert text notifications
    Alerts(AlertsData),
    /// Effects A overlay (consolidated personal effects)
    EffectsA(EffectsData),
    /// Effects B overlay (consolidated personal effects)
    EffectsB(EffectsData),
    /// Effects C overlay (consolidated personal effects)
    EffectsC(EffectsData),
    /// Ability cooldowns
    Cooldowns(CooldownData),
    /// Ability cooldowns (second tracker)
    CooldownsB(CooldownData),
    /// DOTs on enemy targets
    DotTracker(DotTrackerData),
    /// Encounter notes (Markdown text)
    Notes(NotesData),
    /// Standalone combat time display
    CombatTime(CombatTimeData),
    /// Operation timer (persistent across encounters)
    OperationTimer(OperationTimerData),
    /// Enemy HP frames (PvP)
    EnemyFrames(EnemyFramesData),
    /// Local player's PvP scorecard (None = nothing to show)
    PvpScorecard(Option<PvpScorecardData>),
    /// Recently cast abilities (local player)
    AbilityCast(AbilityCastData),
    /// The boss's next major cast and its ability cooldowns, from its model
    BossPriority(BossPriorityData),
}

impl OverlayData {
    /// The overlay this data is for. `None` for `Metrics`: one shape serves every metric overlay.
    pub fn kind(&self) -> Option<OverlayType> {
        Some(match self {
            Self::Metrics(_) => return None,
            Self::Personal(_) => OverlayType::Personal,
            Self::Raid(_) => OverlayType::Raid,
            Self::BossHealth(_) => OverlayType::BossHealth,
            Self::TimersA(_) => OverlayType::TimersA,
            Self::TimersB(_) => OverlayType::TimersB,
            Self::Challenges(_) => OverlayType::Challenges,
            Self::Alerts(_) => OverlayType::Alerts,
            Self::EffectsA(_) => OverlayType::EffectsA,
            Self::EffectsB(_) => OverlayType::EffectsB,
            Self::EffectsC(_) => OverlayType::EffectsC,
            Self::Cooldowns(_) => OverlayType::Cooldowns,
            Self::CooldownsB(_) => OverlayType::CooldownsB,
            Self::DotTracker(_) => OverlayType::DotTracker,
            Self::Notes(_) => OverlayType::Notes,
            Self::CombatTime(_) => OverlayType::CombatTime,
            Self::OperationTimer(_) => OverlayType::OperationTimer,
            Self::EnemyFrames(_) => OverlayType::EnemyFrames,
            Self::PvpScorecard(_) => OverlayType::PvpScorecard,
            Self::AbilityCast(_) => OverlayType::AbilityCast,
            Self::BossPriority(_) => OverlayType::BossPriority,
        })
    }

    /// What clears an overlay's display. `None` for Alerts: alerts only add entries and expire.
    pub fn empty(kind: OverlayType) -> Option<Self> {
        Some(match kind {
            OverlayType::Metric(_) => Self::Metrics(MetricData::default()),
            OverlayType::Personal => Self::Personal(PersonalStats::default()),
            OverlayType::Raid => Self::Raid(RaidFrameData { frames: Vec::new() }),
            OverlayType::BossHealth => Self::BossHealth(BossHealthData::default()),
            OverlayType::TimersA => Self::TimersA(TimerData::default()),
            OverlayType::TimersB => Self::TimersB(TimerData::default()),
            OverlayType::Challenges => Self::Challenges(ChallengeData::default()),
            OverlayType::Alerts => return None,
            OverlayType::EffectsA => Self::EffectsA(EffectsData::default()),
            OverlayType::EffectsB => Self::EffectsB(EffectsData::default()),
            OverlayType::EffectsC => Self::EffectsC(EffectsData::default()),
            OverlayType::Cooldowns => Self::Cooldowns(CooldownData::default()),
            OverlayType::CooldownsB => Self::CooldownsB(CooldownData::default()),
            OverlayType::DotTracker => Self::DotTracker(DotTrackerData::default()),
            OverlayType::Notes => Self::Notes(NotesData::default()),
            OverlayType::CombatTime => Self::CombatTime(CombatTimeData::default()),
            OverlayType::OperationTimer => Self::OperationTimer(OperationTimerData::default()),
            OverlayType::EnemyFrames => Self::EnemyFrames(EnemyFramesData::default()),
            OverlayType::PvpScorecard => Self::PvpScorecard(None),
            OverlayType::AbilityCast => Self::AbilityCast(AbilityCastData::default()),
            OverlayType::BossPriority => Self::BossPriority(BossPriorityData::default()),
        })
    }
}

/// Configuration updates that can be sent to overlays
///
/// Each variant carries the overlay-specific config and, where numbers are
/// shown, `european_number_format` (`bool`).
#[derive(Debug, Clone)]
pub enum OverlayConfigUpdate {
    /// Appearance config for metric overlays (+ show_empty, stack_bottom, icon_mode, dynamic_background, european, class_colors)
    Metric(
        OverlayAppearanceConfig,
        bool,
        bool,
        ClassIconMode,
        bool,
        bool,
        ClassColorConfig,
    ),
    /// Config for personal overlay (+ european)
    Personal(PersonalOverlayConfig, bool),
    /// Config for raid overlay (+ european, resize the window for a grid change)
    Raid(RaidOverlaySettings, bool, bool),
    /// Config for boss health overlay (+ european)
    BossHealth(BossHealthConfig, bool),
    /// Config for timer A overlay (+ european)
    TimersA(TimerOverlayConfig, bool),
    /// Config for timer B overlay (+ european)
    TimersB(TimerOverlayConfig, bool),
    /// Config for challenge overlay: card layout, shared metric appearance (spacing
    /// and radius resolved) and options, class colors, european
    Challenge(
        ChallengeOverlayConfig,
        OverlayAppearanceConfig,
        MetricOptions,
        ClassColorConfig,
        bool,
    ),
    /// Config for alerts overlay (+ european)
    Alerts(AlertsOverlayConfig, bool),
    /// Config for Effects A overlay (+ european)
    EffectsA(EffectsConfig, bool),
    /// Config for Effects B overlay (+ european)
    EffectsB(EffectsConfig, bool),
    /// Config for Effects C overlay (+ european)
    EffectsC(EffectsConfig, bool),
    /// Config for cooldown overlay (+ european)
    Cooldowns(CooldownTrackerConfig, bool),
    /// Config for cooldown B overlay (+ european)
    CooldownsB(CooldownTrackerConfig, bool),
    /// Config for DOT tracker overlay (+ european)
    DotTracker(DotTrackerConfig, bool),
    /// Config for notes overlay (+ european)
    Notes(NotesOverlayConfig, bool),
    /// Config for combat time overlay (+ european)
    CombatTime(CombatTimeOverlayConfig, bool),
    /// Config for operation timer overlay
    OperationTimer(OperationTimerOverlayConfig),
    /// Config for enemy frames overlay (+ class colors, european)
    EnemyFrames(EnemyFramesConfig, ClassColorConfig, bool),
    /// Config for ability cast overlay
    AbilityCast(AbilityCastOverlayConfig),
    /// Config for the boss priority overlay
    BossPriority(baras_types::BossPriorityOverlayConfig),
    /// Config for PvP scorecard overlay (+ european)
    PvpScorecard(baras_types::PvpScorecardOverlayConfig, bool),
}

/// Position information for an overlay
#[derive(Debug, Clone, Copy)]
pub struct OverlayPosition {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait
// ─────────────────────────────────────────────────────────────────────────────

/// Trait implemented by all overlay types
///
/// This provides a unified interface for the application layer to interact
/// with any overlay type without needing to know its specific implementation.
///
/// Note: Overlays do NOT need to implement Send because they are created
/// inside their dedicated thread via spawn_overlay_with_factory. Only the
/// factory closure (which captures config data) needs to be Send.
pub trait Overlay: 'static {
    /// Update the overlay with new data
    ///
    /// Returns `true` if the data changed meaningfully and a re-render is needed.
    /// Returns `false` if the data is unchanged (e.g., empty -> empty).
    ///
    /// Implementations should check if the data variant matches their type
    /// and update accordingly. Mismatched variants return `false`.
    fn update_data(&mut self, data: OverlayData) -> bool;

    /// Update the overlay configuration/appearance
    ///
    /// Implementations should check if the config variant matches their type
    /// and update accordingly. Mismatched variants are silently ignored.
    fn update_config(&mut self, config: OverlayConfigUpdate);

    /// Render the overlay content
    fn render(&mut self);

    /// Poll for window events (non-blocking)
    ///
    /// Returns `false` if the window should close (e.g., user closed it).
    fn poll_events(&mut self) -> bool {
        self.frame_mut().poll_events()
    }

    /// Stepper clicks made in move mode since the last call
    fn take_pending_steps(&mut self) -> Vec<StepRequest> {
        self.frame_mut().take_pending_steps()
    }

    /// Get the underlying frame for position/size queries
    fn frame(&self) -> &OverlayFrame;

    /// Get mutable access to the underlying frame
    fn frame_mut(&mut self) -> &mut OverlayFrame;

    /// Check if position/size changed since last check (clears dirty flag)
    fn take_position_dirty(&mut self) -> bool {
        self.frame_mut().take_position_dirty()
    }

    /// Get the current position and size
    fn position(&self) -> OverlayPosition {
        let frame = self.frame();
        OverlayPosition {
            x: frame.x(),
            y: frame.y(),
            width: frame.width(),
            height: frame.height(),
        }
    }

    /// Set click-through mode (true = clicks pass through, false = interactive)
    fn set_click_through(&mut self, enabled: bool) {
        self.frame_mut().set_click_through(enabled);
    }

    /// Set move mode (global overlay repositioning mode)
    /// Default implementation just toggles click-through. Override for custom behavior.
    fn set_move_mode(&mut self, enabled: bool) {
        self.set_click_through(!enabled);
    }

    /// Check if the overlay is in interactive mode (not click-through)
    fn is_interactive(&self) -> bool {
        self.frame().is_interactive()
    }

    /// Check if currently in resize corner
    fn in_resize_corner(&self) -> bool {
        self.frame().in_resize_corner()
    }

    /// Check if currently resizing
    fn is_resizing(&self) -> bool {
        self.frame().is_resizing()
    }

    /// Set rearrange mode (raid overlay only - click-to-swap frames)
    /// Default implementation does nothing. Override in RaidOverlay.
    fn set_rearrange_mode(&mut self, _enabled: bool) {
        // Default: no-op for non-raid overlays
    }

    fn request_raid_detection(&mut self) {}

    /// Take any pending registry actions (raid overlay only).
    /// Returns actions that need to be sent to the service for registry updates.
    /// Default implementation returns empty vec.
    fn take_pending_registry_actions(&mut self) -> Vec<RaidRegistryAction> {
        Vec::new()
    }

    /// Check if the overlay has internal state requiring a render.
    /// Returns `true` if the overlay has pending state changes (e.g., click handling)
    /// that require a render pass. The overlay's `render()` method clears this flag.
    /// Default implementation returns `false` (most overlays don't track this internally).
    fn needs_render(&self) -> bool {
        false
    }

    /// Called when the frame's style, font or size changed outside `update_config`,
    /// so an overlay that skips unchanged frames repaints anyway.
    fn invalidate(&mut self) {}
}

/// Source/target annotation for personal overlays (Effects A/B/C, Cooldowns).
/// Both → `Source → Target`; target only → `T: Target`; source only → `Source`.
pub(crate) fn entity_label(display_source: bool, source: &str, show_target: bool, target: &str) -> Option<String> {
    let src = display_source && !source.is_empty();
    let tgt = show_target && !target.is_empty();
    match (src, tgt) {
        (true, true) => Some(format!("{source} → {target}")),
        (true, false) => Some(source.to_string()),
        (false, true) => Some(format!("T: {target}")),
        (false, false) => None,
    }
}
