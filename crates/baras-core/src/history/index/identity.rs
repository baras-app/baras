//! Every log under the name and server its character goes by now

use baras_engine::facts::{LoggedAs, Rename, resolve_characters};

use super::{IndexedLog, PullIndex};
use crate::history::time::game_time;

impl PullIndex {
    /// Every log under the newest name and server of its player id; runs over every log each refresh, since a
    /// new log can rename the ones already loaded.
    pub(super) fn stamp_identities(&mut self) -> Vec<Rename> {
        let mut logs: Vec<(&String, &mut IndexedLog)> = self.logs.iter_mut().collect();
        logs.sort_by_key(|(name, _)| *name);
        let mut logs: Vec<&mut IndexedLog> = logs.into_iter().map(|(_, l)| l).collect();
        let resolution = {
            let logged: Vec<LoggedAs> = logs
                .iter()
                .map(|l| LoggedAs {
                    player_id: l.player_id,
                    name: &l.logged_name,
                    server: &l.logged_server,
                    started: (l.started_ms != 0).then(|| game_time(l.started_ms)),
                })
                .collect();
            resolve_characters(&logged)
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

    pub fn renames(&self) -> &[Rename] {
        &self.renames
    }

    /// For stores holding a bare name; a name some character still goes by, on any server, is left out.
    pub fn name_changes(&self) -> Vec<(String, String)> {
        self.renames
            .iter()
            .filter(|r| r.old_name != r.new_name && !self.logs.values().any(|l| l.character == r.old_name))
            .map(|r| (r.old_name.clone(), r.new_name.clone()))
            .collect()
    }
}
