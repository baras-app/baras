//! Per-overlay configuration

mod bar_thickness_migration;
mod behavior;
mod boss_health;
mod boss_priority;
mod challenge;
mod contents;
mod effects;
mod font_scale_migration;
mod kind;
mod misc;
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
pub use boss_priority::BossPriorityOverlayConfig;
pub use challenge::*;
pub use contents::*;
pub use effects::*;
pub use kind::{MetricType, OverlayType};
pub use misc::*;
pub use personal::*;
pub use profile_match::{InstanceKind, ProfileContext, ProfileMatch};
pub use pvp_scorecard::*;
pub use raid::*;
pub use settings::*;
pub use step::OverlayStepPatch;
pub use style_preset::StylePreset;
pub use timers::*;
