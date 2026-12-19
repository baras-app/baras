//! Reactive boss timers: a per-NPC model, generated from game data, that predicts when a boss
//! casts each ability and re-predicts on every cast. Display only: never feeds phases or counters.

mod boss_board;
mod data;
mod npc;
mod tracker;

#[cfg(test)]
mod npc_tests;
#[cfg(test)]
mod shown_bar_tests;
#[cfg(test)]
mod tracker_tests;

pub(in crate::timers) use boss_board::label as label_board;
pub use boss_board::{BossBoard, BossBoardRow};
pub use data::{AreaModels, NpcData, load_area_models, model_path_for};
pub use npc::{Board, BoardRow, NpcModel, Prediction};
pub use tracker::{Forecast, ReactiveTracker};
