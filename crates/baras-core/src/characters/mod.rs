//! A character is a (name, server) pair. What the logs tell (classes, kills, lockouts) is derived from the
//! `PullIndex` on every query; the user-owned half is `CharacterStore`, which a re-parse never touches.

mod lockouts;
mod roster;
mod store;

pub use roster::roster;
pub use store::CharacterStore;
