//! Effect windows rebuilt from apply/remove events in log order.
//!
//! An apply opens a window on its instance unless one is open (a refresh), a
//! remove closes it, a remove with nothing ever seen means the effect was up
//! when the fight began (counted from 0), and a window still open at the end
//! runs to the end of the fight.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

pub(super) struct WindowBuilder<K> {
    open: HashMap<K, f32>,
    seen: HashSet<K>,
}

impl<K: Hash + Eq + Copy> WindowBuilder<K> {
    pub fn new() -> Self {
        Self {
            open: HashMap::new(),
            seen: HashSet::new(),
        }
    }

    pub(crate) fn apply(&mut self, key: K, t: f32) {
        self.open.entry(key).or_insert(t);
        self.seen.insert(key);
    }

    /// The window this remove closes, if any
    pub fn remove(&mut self, key: K, t: f32) -> Option<(f32, f32)> {
        let from = match self.open.remove(&key) {
            Some(from) => Some(from),
            None if !self.seen.contains(&key) => Some(0.0),
            None => None,
        };
        self.seen.insert(key);
        from.map(|from| (from, t))
    }

    /// Windows still open, run to `end`
    pub(crate) fn finish(self, end: f32) -> impl Iterator<Item = (K, (f32, f32))> {
        self.open.into_iter().map(move |(k, from)| (k, (from, end)))
    }
}

/// The windows' union, clipped to [start, end], in order
pub(super) fn merge(windows: &mut [(f32, f32)], start: f32, end: f32) -> Vec<(f32, f32)> {
    windows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for &(a, b) in windows.iter() {
        let (a, b) = (a.max(start), b.min(end));
        if b <= a {
            continue;
        }
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}
