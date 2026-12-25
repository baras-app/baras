//! What several fights or logs say together: which pulls make a run, which rounds a match, which names are one
//! character. A program can ask with the fights of an [`Engine`](crate::Engine) or with its own records of them

mod catalog;
mod characters;
mod matches;
mod runs;
#[cfg(test)]
mod runs_tests;

pub use catalog::{AreaCatalog, AreaDef, CatalogBoss, TimerRule};
pub use characters::{Characters, LoggedAs, Rename, resolve_characters};
pub use matches::{MatchRound, PvpMatch, pvp_matches};
pub use runs::{FightAt, Run, RunClock, RunFight, RunLog, close_open_visit, runs};
