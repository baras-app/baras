//! One character across renames and server transfers: the player id in the
//! log survives both, the name and server do not.

use hashbrown::{HashMap, HashSet};

use crate::game_time::GameTime;

/// One log as it named its player. Of logs with the same start the later one in the input counts as newer
#[derive(Debug, Clone, Copy)]
pub struct LoggedAs<'a> {
    /// 0 when not recorded
    pub player_id: i64,
    pub name: &'a str,
    /// Empty when not known
    pub server: &'a str,
    /// None counts as the oldest
    pub started: Option<GameTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub old_name: String,
    pub old_server: String,
    pub new_name: String,
    pub new_server: String,
}

#[derive(Debug, Clone, Default)]
pub struct Characters {
    /// Per log: the name and server its character goes by now, None when it is as logged
    pub current: Vec<Option<(String, String)>>,
    /// Newest first
    pub renames: Vec<Rename>,
}

fn is_named(name: &str) -> bool {
    !name.is_empty() && name != "Unknown"
}

pub fn resolve_characters(logs: &[LoggedAs]) -> Characters {
    let mut order: Vec<&LoggedAs> = logs.iter().filter(|l| l.player_id != 0).collect();
    order.sort_by_key(|l| l.started);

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
    Characters { current, renames }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(id: i64, name: &'static str, server: &'static str, t: i64) -> LoggedAs<'static> {
        LoggedAs {
            player_id: id,
            name,
            server,
            started: Some(GameTime::default().plus_secs(t)),
        }
    }

    fn shown(name: &str, server: &str) -> Option<(String, String)> {
        Some((name.into(), server.into()))
    }

    #[test]
    fn rename_follows_the_id() {
        let r = resolve_characters(&[l(7, "Simonsnipes", "Star Forge", 1), l(7, "Dúbs", "Star Forge", 2)]);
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
        let r = resolve_characters(&[
            l(7, "Dtps Issue", "Star Forge", 1),
            l(7, "Dtps Issue", "Darth Malgus", 2),
        ]);
        assert_eq!(r.current[0], shown("Dtps Issue", "Darth Malgus"));
        assert_eq!(r.renames[0].new_server, "Darth Malgus");
    }

    #[test]
    fn same_name_on_two_servers_stays_two() {
        let r = resolve_characters(&[
            l(7, "Dtps Issue", "Star Forge", 1),
            l(8, "Dtps Issue", "Darth Malgus", 2),
        ]);
        assert_eq!(r.current, vec![None, None]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn reused_name_moves_nothing() {
        let r = resolve_characters(&[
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
        let r = resolve_characters(&[
            l(7, "Alpha", "Star Forge", 1),
            l(7, "Beta", "Star Forge", 2),
            l(8, "Alpha", "", 3),
        ]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn name_two_characters_left_moves_nothing() {
        let r = resolve_characters(&[
            l(7, "Alpha", "Star Forge", 1),
            l(8, "Alpha", "Star Forge", 2),
            l(7, "Beta", "Star Forge", 3),
            l(8, "Gamma", "Star Forge", 4),
        ]);
        assert!(r.renames.is_empty());
    }

    #[test]
    fn chain_lists_the_latest_old_name_first() {
        let r = resolve_characters(&[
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
        let r = resolve_characters(&[
            l(0, "Simonsnipes", "Star Forge", 0),
            l(7, "Simonsnipes", "Star Forge", 1),
            l(7, "Dúbs", "Star Forge", 2),
        ]);
        assert_eq!(r.current[0], shown("Dúbs", "Star Forge"));
        let r = resolve_characters(&[
            l(0, "Alpha", "", 0),
            l(7, "Alpha", "Star Forge", 1),
            l(8, "Alpha", "Darth Malgus", 1),
            l(7, "Beta", "Star Forge", 2),
        ]);
        assert_eq!(r.current[0], None);
    }

    #[test]
    fn unknown_never_names_an_id() {
        let r = resolve_characters(&[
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
        let r = resolve_characters(&[l(7, "Dúbs", "Star Forge", 1), l(7, "Dúbs", "", 2)]);
        assert_eq!(r.current[1], shown("Dúbs", "Star Forge"));
        assert!(r.renames.is_empty());
    }
}
