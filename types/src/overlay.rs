//! Per-overlay configuration

mod bar_gradient_migration;
mod bar_radius_migration;
mod bar_thickness_migration;
mod bar_track_migration;
mod behavior;
mod boss_health;
mod boss_health_layout;
mod boss_priority;
mod challenge;
mod challenge_layout;
mod contents;
mod effects;
mod font_scale_migration;
mod icon_size_migration;
mod kind;
mod metric_layout;
mod misc;
mod opacity_migration;
mod personal;
mod profile_match;
mod pvp_scorecard;
mod raid;
mod settings;
mod step;
mod style_preset;
mod text_color_migration;
mod timers;

pub use behavior::OverlayBehavior;
pub use boss_health::*;
pub use boss_health_layout::{
    BOSS_ENTRY_SPACING, BOSS_PADDING, BossRows, ICON_ROW_GAP, bosses_that_fit, is_icon_row, lower_bar_scale,
};
pub use boss_priority::BossPriorityOverlayConfig;
pub use challenge::*;
pub use challenge_layout::{CARD_MAX_PLAYERS, CARD_SPACING, CHALLENGE_NATURAL_WIDTH, CardSizes};
pub use contents::*;
pub use effects::*;
pub use kind::{MetricType, OverlayType};
pub use metric_layout::{DIVIDER_THICKNESS, EDGE_MARGIN, MetricSizes, header_height, rows_that_fit};
pub use misc::*;
pub use personal::*;
pub use profile_match::{InstanceKind, ProfileContext, ProfileMatch};
pub use pvp_scorecard::*;
pub use raid::*;
pub use settings::*;
pub use step::OverlayStepPatch;
pub use style_preset::StylePreset;
pub use timers::*;
