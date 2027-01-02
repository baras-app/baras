//! Mode clocks: the NPC's tagged effects (Corruptor Zero's Melee / Ranged Mode), followed through
//! their expiry chain, gate the abilities that need or are blocked by a mode. A clock's switch can
//! keep the NPC busy (`expire_gcd`), logged or projected.

use super::{Ability, HORIZON, NpcModel};

impl NpcModel {
    /// (start, end, tags) of the active tagged effects, followed through their expiry chain
    pub(super) fn mode_windows(&self, now: f64) -> Vec<(f64, f64, &[u16])> {
        let mut out = Vec::new();
        for (i, at) in self.active.iter().enumerate() {
            let Some(mut start) = *at else { continue };
            let mut fx = &self.tag_fx[i];
            let mut level = self.levels[i];
            for _ in 0..20 {
                let end = if fx.duration > 0.0 {
                    start + fx.duration
                } else {
                    f64::INFINITY
                };
                out.push((start, end, fx.tags_at(level)));
                level = 1;
                let Some(next) = fx.then else { break };
                if end > now + HORIZON {
                    break;
                }
                start = end;
                fx = &self.tag_fx[next];
            }
        }
        out
    }

    /// Earliest time >= t inside a required mode and outside any blocking one
    pub(super) fn mode_ready(&self, index: usize, mut t: f64) -> f64 {
        let Ability { need, block, .. } = &self.abilities[index];
        if need.is_empty() && block.is_empty() {
            return t;
        }
        let wins = self.mode_windows(t);
        let any = |tags: &[u16], set: &[u16]| tags.iter().any(|x| set.contains(x));
        for _ in 0..40 {
            if !need.is_empty() && !wins.iter().any(|&(s, e, w)| s <= t && t < e && any(w, need)) {
                let next = wins
                    .iter()
                    .filter(|&&(s, _, w)| s > t && any(w, need))
                    .map(|w| w.0)
                    .reduce(f64::min);
                match next {
                    Some(start) => t = start,
                    None => return f64::INFINITY,
                }
                continue;
            }
            let blocked_until = wins
                .iter()
                .filter(|&&(s, e, w)| s <= t && t < e && any(w, block))
                .map(|w| w.1)
                .reduce(f64::max);
            match blocked_until {
                Some(end) if end.is_infinite() => return end,
                Some(end) => t = end,
                None => return t,
            }
        }
        f64::INFINITY
    }

    /// `t` moved past the busy time of any mode switch the running clocks put it inside
    pub(super) fn past_switches(&self, mut t: f64) -> f64 {
        for _ in 0..4 {
            let mut until: Option<f64> = None;
            for (i, at) in self.active.iter().enumerate() {
                let Some(mut start) = *at else { continue };
                let mut fx = &self.tag_fx[i];
                for _ in 0..20 {
                    let Some(next) = fx.then.filter(|_| fx.duration > 0.0) else {
                        break;
                    };
                    start += fx.duration;
                    fx = &self.tag_fx[next];
                    if start > t {
                        break;
                    }
                    if t < start + fx.switch_gcd {
                        until = Some(until.map_or(start + fx.switch_gcd, |u| u.max(start + fx.switch_gcd)));
                    }
                }
            }
            match until {
                Some(u) => t = u,
                None => return t,
            }
        }
        t
    }
}
