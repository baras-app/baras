//! One character across renames and server transfers: the player id in the
//! log survives both, the name and server do not.

use hashbrown::{HashMap, HashSet};

use super::{IndexedLog, PullIndex};

/// One log as it named its player. `player_id` 0 = not recorded. Logs with
/// the same `started_ms` count as newer the later they come in the input.
pub(super) struct Logged<'a> {
    pub player_id: i64,
    pub name: &'a str,
    pub server: &'a str,
    pub started_ms: i64,
}

/// A character's earlier identity and the one it goes by now
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub old_name: String,
    pub old_server: String,
    pub new_name: String,
    pub new_server: String,
}

pub(super) struct Resolution {
    /// Same order as the input; set where the shown `(name, server)` differs from the logged one
    pub current: Vec<Option<(String, String)>>,
    /// Latest old identity first, so the newest record wins a chain of renames
    pub renames: Vec<Rename>,
}

fn is_named(name: &str) -> bool {
    !name.is_empty() && name != "Unknown"
}

pub(super) fn resolve(logs: &[Logged]) -> Resolution {
    let mut order: Vec<&Logged> = logs.iter().filter(|l| l.player_id != 0).collect();
    order.sort_by_key(|l| l.started_ms);

    // Newest name and newest known server per id
    let mut newest: HashMap<i64, (&str, &str)> = HashMap::new();
    let mut by_identity: HashMap<(&str, &str), HashSet<i64>> = HashMap::new();
    let mut by_name: HashMap<&str, HashSet<i64>> = HashMap::new();
    for l in &order {
        let now = newest.entry(l.player_id).or_default();
        if is_named(l.name) {
            now.0 = l.name;
            by_name.entry(l.name).or_default().insert(l.player_id);
            by_identity.entry((l.name, l.server)).or_default().insert(l.player_id);
        }
        if !l.server.is_empty() {
            now.1 = l.server;
        }
    }
    newest.retain(|_, now| !now.0.is_empty());

    let only = |ids: Option<&HashSet<i64>>| ids.filter(|s| s.len() == 1).and_then(|s| s.iter().next().copied());
    let current = logs
        .iter()
        .map(|l| {
            let id = match l.player_id {
                0 if !is_named(l.name) => None,
                0 if l.server.is_empty() => only(by_name.get(l.name)),
                0 => only(by_identity.get(&(l.name, l.server))),
                id => Some(id),
            }?;
            let now = *newest.get(&id)?;
            (now != (l.name, l.server)).then(|| (now.0.to_string(), now.1.to_string()))
        })
        .collect();

    // An old identity is only handed on when it belonged to one character
    // and no character goes by it now (one without a known server could be
    // on any)
    let taken: HashSet<(&str, &str)> = newest.values().copied().collect();
    let mut listed: HashSet<(&str, &str)> = HashSet::new();
    let renames = order
        .iter()
        .rev()
        .filter(|l| {
            let old = (l.name, l.server);
            is_named(l.name)
                && !l.server.is_empty()
                && !taken.contains(&old)
                && !taken.contains(&(l.name, ""))
                && by_identity.get(&old).is_some_and(|ids| ids.len() == 1)
                && listed.insert(old)
        })
        .filter_map(|l| {
            let now = newest.get(&l.player_id)?;
            Some(Rename {
                old_name: l.name.to_string(),
                old_server: l.server.to_string(),
                new_name: now.0.to_string(),
                new_server: now.1.to_string(),
            })
        })
        .collect();
    Resolution { current, renames }
}

impl PullIndex {
    /// Show every log under the newest name and server of its player id, so
    /// a renamed or transferred character stays one. Runs over every log on
    /// each refresh: a new log can rename the ones already loaded.
    pub(super) fn stamp_identities(&mut self) -> Vec<Rename> {
        // By filename, so logs with the same start time resolve the same way every refresh
        let mut logs: Vec<(&String, &mut IndexedLog)> = self.logs.iter_mut().collect();
        logs.sort_by_key(|(name, _)| *name);
        let mut logs: Vec<&mut IndexedLog> = logs.into_iter().map(|(_, l)| l).collect();
        let resolution = {
            let logged: Vec<Logged> = logs
                .iter()
                .map(|l| Logged {
                    player_id: l.player_id,
                    name: &l.logged_name,
                    server: &l.logged_server,
                    started_ms: l.started_ms,
                })
                .collect();
            resolve(&logged)
        };
        for (log, current) in logs.iter_mut().zip(resolution.current) {
            let (name, server) = current.unwrap_or_else(|| (log.logged_name.clone(), log.logged_server.clone()));
            if log.character != name {
                for c in log
                    .rows
                    .iter_mut()
                    .map(|r| &mut r.character)
                    .chain(log.pvp.iter_mut().map(|r| &mut r.character))
                    .chain(log.dummy.iter_mut().map(|r| &mut r.character))
                {
                    c.clone_from(&name);
                }
                log.character = name;
            }
            log.server = server;
        }
        resolution.renames
    }

    /// Every rename and server transfer the logs show, as of the last refresh
    pub fn renames(&self) -> &[Rename] {
        &self.renames
    }

    /// `(old, new)` name changes for stores that hold a bare name. A name
    /// some character still goes by, on any server, is left out.
    pub fn name_changes(&self) -> Vec<(String, String)> {
        self.renames
            .iter()
            .filter(|r| r.old_name != r.new_name && !self.logs.values().any(|l| l.character == r.old_name))
            .map(|r| (r.old_name.clone(), r.new_name.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(id: i64, name: &'static str, server: &'static str, t: i64) -> Logged<'static> {
        Logged {
            player_id: id,
            name,
            server,
            started_ms: t,
        }
    }

    fn shown(name: &str, server: &str) -> Option<(String, String)> {
        Some((name.into(), server.into()))
    }

    #[test]
    fn rename_follows_the_id() {
        let r = resolve(&[l(7, "Simonsnipes", "Star Forge", 1), l(7, "Dúbs", "Star Forge", 2)]);
        assert_eq!(r.current[0], shown("Dúbs", "Star Forge"));
        assert_eq!(r.current[1], None);
        assert_eq!(r.renames.len(), 1);
        assert_eq!(
            (r.renames[0].old_name.as_str(), r.renames[0].new_name.as_str()),
            ("Simonsnipes", "Dúbs")
        );
    }

    #[test]
    fn transfer_moves_to_the_newer_server() {
        let r = resolve(&[
            l(7, "Dtps Issue", "Star Forge", 1),
            l(7, "Dtps Issue", "Darth Malgus", 2),
        ]);
        assert_eq!(r.current[0], shown("Dtps Issue", "Darth Malgus"));
        assert_eq!(r.renames[0].new_server, "Darth Malgus");
    }

    #[test]
    fn same_name_on_two_servers_stays_two() {
        let r = resolve(&[
            l(7, "Dtps Issue", "Star Forge", 1),
            l(8, "Dtps Issue", "Darth Malgus", 2),
        ]);
        assert_eq!(r.current, vec![None, None]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn reused_name_moves_nothing() {
        // 7 gave up "Alpha"; 8 took it
        let r = resolve(&[
            l(7, "Alpha", "Star Forge", 1),
            l(7, "Beta", "Star Forge", 2),
            l(8, "Alpha", "Star Forge", 3),
        ]);
        assert_eq!(r.current[0], shown("Beta", "Star Forge"));
        assert_eq!(r.current[2], None);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn name_reused_by_a_character_without_a_known_server_moves_nothing() {
        let r = resolve(&[
            l(7, "Alpha", "Star Forge", 1),
            l(7, "Beta", "Star Forge", 2),
            l(8, "Alpha", "", 3),
        ]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn name_two_characters_left_moves_nothing() {
        let r = resolve(&[
            l(7, "Alpha", "Star Forge", 1),
            l(8, "Alpha", "Star Forge", 2),
            l(7, "Beta", "Star Forge", 3),
            l(8, "Gamma", "Star Forge", 4),
        ]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn chain_lists_the_latest_old_name_first() {
        let r = resolve(&[
            l(7, "A", "Star Forge", 1),
            l(7, "B", "Star Forge", 2),
            l(7, "B", "Star Forge", 3),
            l(7, "C", "Star Forge", 4),
        ]);
        let old: Vec<&str> = r.renames.iter().map(|r| r.old_name.as_str()).collect();
        assert_eq!(old, ["B", "A"]);
    }

    #[test]
    fn legacy_log_follows_a_unique_owner_only() {
        let r = resolve(&[
            l(0, "Simonsnipes", "Star Forge", 0),
            l(7, "Simonsnipes", "Star Forge", 1),
            l(7, "Dúbs", "Star Forge", 2),
        ]);
        assert_eq!(r.current[0], shown("Dúbs", "Star Forge"));
        let r = resolve(&[
            l(0, "Alpha", "", 0),
            l(7, "Alpha", "Star Forge", 1),
            l(8, "Alpha", "Darth Malgus", 1),
            l(7, "Beta", "Star Forge", 2),
        ]);
        assert_eq!(r.current[0], None);
    }

    #[test]
    fn unknown_never_names_an_id() {
        let r = resolve(&[
            l(7, "Dúbs", "Star Forge", 1),
            l(7, "Unknown", "", 2),
            l(0, "Unknown", "", 3),
        ]);
        assert_eq!(r.current[1], shown("Dúbs", "Star Forge"));
        assert_eq!(r.current[2], None);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn server_missing_on_the_newest_log_keeps_the_last_known() {
        let r = resolve(&[l(7, "Dúbs", "Star Forge", 1), l(7, "Dúbs", "", 2)]);
        assert_eq!(r.current[1], shown("Dúbs", "Star Forge"));
        assert!(r.renames.is_empty());
    }
}
