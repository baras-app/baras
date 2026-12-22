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
    InteractionMode, PlayerRole, RaidEffect, RaidFrame, RaidFrameData, RaidGridLayout, RaidOverlay, SwapState,
};
pub use timers::{TimerData, TimerEntry, TimerOverlay};

// ─────────────────────────────────────────────────────────────────────────────
// Registry Action (for raid overlay → service communication)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum RaidRegistryAction {
    SwapSlots(u8, u8),
    ClearSlot(u8),
    ClearAll,
    CapturePermissionRequired,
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

#[derive(Debug, Clone)]
pub enum OverlayData {
    Metrics(MetricData),
    Personal(PersonalStats),
    Raid(RaidFrameData),
    BossHealth(BossHealthData),
    TimersA(TimerData),
    TimersB(TimerData),
    TimersFocus(TimerData),
    Challenges(ChallengeData),
    Alerts(AlertsData),
    EffectsA(EffectsData),
    EffectsB(EffectsData),
    EffectsC(EffectsData),
    Cooldowns(CooldownData),
    CooldownsB(CooldownData),
    DotTracker(DotTrackerData),
    Notes(NotesData),
    CombatTime(CombatTimeData),
    OperationTimer(OperationTimerData),
    EnemyFrames(EnemyFramesData),
    /// None = nothing to show
    PvpScorecard(Option<PvpScorecardData>),
    AbilityCast(AbilityCastData),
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
            Self::TimersFocus(_) => OverlayType::TimersFocus,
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
            OverlayType::TimersFocus => Self::TimersFocus(TimerData::default()),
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

/// Where numbers are shown, the trailing `bool` is `european_number_format`
#[derive(Debug, Clone)]
pub enum OverlayConfigUpdate {
    /// (+ show_empty, stack_bottom, icon_mode, european, class_colors)
    Metric(
        OverlayAppearanceConfig,
        bool,
        bool,
        ClassIconMode,
        bool,
        ClassColorConfig,
    ),
    Personal(PersonalOverlayConfig, bool),
    /// (+ european, resize the window for a grid change)
    Raid(RaidOverlaySettings, bool, bool),
    BossHealth(BossHealthConfig, bool),
    TimersA(TimerOverlayConfig, bool),
    TimersB(TimerOverlayConfig, bool),
    TimersFocus(TimerOverlayConfig, bool),
    /// Card layout, shared metric appearance (spacing and radius resolved), options, class colors, european
    Challenge(
        ChallengeOverlayConfig,
        OverlayAppearanceConfig,
        MetricOptions,
        ClassColorConfig,
        bool,
    ),
    Alerts(AlertsOverlayConfig, bool),
    EffectsA(EffectsConfig, bool),
    EffectsB(EffectsConfig, bool),
    EffectsC(EffectsConfig, bool),
    Cooldowns(CooldownTrackerConfig, bool),
    CooldownsB(CooldownTrackerConfig, bool),
    DotTracker(DotTrackerConfig, bool),
    Notes(NotesOverlayConfig, bool),
    CombatTime(CombatTimeOverlayConfig, bool),
    OperationTimer(OperationTimerOverlayConfig),
    /// (+ class colors, european)
    EnemyFrames(EnemyFramesConfig, ClassColorConfig, bool),
    AbilityCast(AbilityCastOverlayConfig),
    BossPriority(baras_types::BossPriorityOverlayConfig),
    PvpScorecard(baras_types::PvpScorecardOverlayConfig, bool),
}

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

/// Not Send: created inside its own thread; only the factory closure must be Send
pub trait Overlay: 'static {
    fn update_data(&mut self, data: OverlayData) -> bool;

    fn update_config(&mut self, config: OverlayConfigUpdate);

    fn render(&mut self);

    fn poll_events(&mut self) -> bool {
        self.frame_mut().poll_events()
    }

    fn take_pending_steps(&mut self) -> Vec<StepRequest> {
        self.frame_mut().take_pending_steps()
    }

    fn frame(&self) -> &OverlayFrame;

    fn frame_mut(&mut self) -> &mut OverlayFrame;

    fn take_position_dirty(&mut self) -> bool {
        self.frame_mut().take_position_dirty()
    }

    fn position(&self) -> OverlayPosition {
        let frame = self.frame();
        OverlayPosition {
            x: frame.x(),
            y: frame.y(),
            width: frame.width(),
            height: frame.height(),
        }
    }

    fn set_click_through(&mut self, enabled: bool) {
        self.frame_mut().set_click_through(enabled);
    }

    fn set_move_mode(&mut self, enabled: bool) {
        self.set_click_through(!enabled);
    }

    fn is_interactive(&self) -> bool {
        self.frame().is_interactive()
    }

    fn in_resize_corner(&self) -> bool {
        self.frame().in_resize_corner()
    }

    fn is_resizing(&self) -> bool {
        self.frame().is_resizing()
    }

    fn set_rearrange_mode(&mut self, _enabled: bool) {
        // Default: no-op for non-raid overlays
    }

    fn request_raid_detection(&mut self) {}

    fn take_pending_registry_actions(&mut self) -> Vec<RaidRegistryAction> {
        Vec::new()
    }

    fn needs_render(&self) -> bool {
        false
    }

    /// Style, font or size changed outside `update_config`: repaint even if the data is unchanged
    fn invalidate(&mut self) {}
}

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
