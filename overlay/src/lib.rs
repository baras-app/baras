//! Baras Overlay Library
//!
//! Cross-platform overlay rendering for combat log statistics.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────┐
//! │                    overlays/                        │
//! │   MetricOverlay, TimerOverlay, BossHealthOverlay     │
//! │          (complete overlay implementations)          │
//! ├─────────────────────────────────────────────────────┤
//! │                    widgets/                          │
//! │        ProgressBar, Header, IconBarRow               │
//! │            (reusable UI components)                  │
//! ├─────────────────────────────────────────────────────┤
//! │                    manager                           │
//! │                  OverlayWindow                       │
//! │          (window + renderer wrapper)                 │
//! ├─────────────────────────────────────────────────────┤
//! │                    renderer                          │
//! │            tiny-skia + cosmic-text                   │
//! │              (drawing primitives)                    │
//! ├─────────────────────────────────────────────────────┤
//! │                    platform/                         │
//! │         wayland, x11, windows, macos                 │
//! │            (OS window management)                    │
//! └─────────────────────────────────────────────────────┘
//! ```

pub mod animation;
pub mod capture;
pub mod class_icons;
mod fill;
pub mod frame;
pub mod icons;
pub mod manager;
pub mod name_cover;
pub mod outlined_text;
pub mod overlays;
pub mod platform;
pub mod renderer;
pub mod stepper;
pub mod summary_card;
pub mod utils;
pub mod widgets;

// Re-export commonly used types
pub use class_icons::{
    ClassIcon, Role, get_class_icon, get_role_colored_class_icon, get_role_icon, get_white_class_icon,
};
pub use frame::OverlayFrame;
pub use manager::OverlayWindow;
pub use overlays::{
    // Ability cast overlay
    AbilityCastData,
    AbilityCastEntry,
    AbilityCastOverlay,
    AlertEntry,
    AlertsData,
    AlertsOverlay,
    BossEffectIcon,
    BossHealthData,
    BossHealthOverlay,
    BossPriorityAbility,
    BossPriorityData,
    BossPriorityOverlay,
    BossPriorityRow,
    ChallengeData,
    ChallengeEntry,
    ChallengeOverlay,
    // Combat time overlay
    CombatTimeData,
    CombatTimeOverlay,
    // Cooldowns overlay
    CooldownData,
    CooldownEntry,
    CooldownOverlay,
    // DOT tracker overlay
    DotEntry,
    DotTarget,
    DotTrackerData,
    DotTrackerOverlay,
    // Effects A/B/C overlays (consolidated personal effects)
    EffectEntry,
    EffectsData,
    EffectsOverlay,
    EnemyFrame,
    EnemyFramesData,
    EnemyFramesOverlay,
    InteractionMode,
    MetricData,
    MetricEntry,
    MetricOverlay,
    // Notes overlay
    NotesData,
    NotesOverlay,
    // Operation timer overlay
    OperationTimerData,
    OperationTimerOverlay,
    Overlay,
    OverlayConfigUpdate,
    OverlayData,
    OverlayPosition,
    PersonalOverlay,
    PersonalStats,
    PlayerContribution,
    PlayerRole,
    // PvP scorecard overlay
    PvpScorecardData,
    PvpScorecardOverlay,
    RaidEffect,
    RaidFrame,
    RaidFrameData,
    RaidGridLayout,
    RaidOverlay,
    RaidRegistryAction,
    SwapState,
    TimerData,
    TimerEntry,
    TimerOverlay,
    raid_slot_rects,
};
pub use platform::{
    MonitorInfo, NativeOverlay, OverlayConfig, OverlayPlatform, PlatformError, VirtualScreenBounds,
    clamp_to_virtual_screen, find_monitor_at, find_monitor_by_id, get_all_monitors, resolve_absolute_position,
};
pub use renderer::{DEFAULT_FONT_FAMILY, Renderer, available_font_families};
pub use stepper::{StepRequest, Stepper, StepperId};
pub use utils::color_from_rgba;
pub use widgets::{Footer, Header, LabeledValue, ProgressBar, colors};

// Re-export tiny_skia Color for external use
pub use tiny_skia::Color;
