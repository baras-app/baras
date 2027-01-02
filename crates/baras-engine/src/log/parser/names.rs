use hashbrown::{HashMap, HashSet};
use memchr::{memchr, memmem, memrchr};

use crate::game_data::{effect_id, effect_type_id};
use crate::name::Name;

const PLAYER: &[u8] = b"[@";
/// `[HH:MM:SS.mmm] `
const SOURCE_START: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideNames {
    Everyone,
    /// All but the player who logged; everyone when the log does not say who that is
    Others,
}

/// Replaces players with "Player 1", "Player 2", … by first appearance, name and character id alike. Built from the
/// whole log before parsing, so lines can then be parsed in any order.
#[derive(Debug, Clone)]
pub struct HiddenNames {
    /// None keeps the player as is
    aliases: HashMap<i64, Option<Alias>>,
    /// For a player the scan did not see
    unseen: Alias,
}

#[derive(Debug, Clone, Copy)]
struct Alias {
    name: Name,
    id: i64,
}

struct PlayerRef {
    /// Of the name
    start: usize,
    id: Option<i64>,
    /// Past the id
    end: usize,
}

impl HiddenNames {
    pub fn scan(log: &[u8], hide: HideNames) -> Self {
        let kept = match hide {
            HideNames::Everyone => HashSet::new(),
            HideNames::Others => local_players(log),
        };
        let mut aliases = HashMap::new();
        let mut count = 0;
        for id in player_ids(log) {
            aliases.entry(id).or_insert_with(|| {
                (!kept.contains(&id)).then(|| {
                    count += 1;
                    Alias {
                        name: Name::new(&format!("Player {count}")),
                        id: count,
                    }
                })
            });
        }
        Self {
            aliases,
            unseen: Alias {
                name: Name::new("Player"),
                id: 0,
            },
        }
    }

    pub(super) fn alias_of(&self, id: i64) -> Option<(Name, i64)> {
        self.alias(Some(id)).map(|alias| (alias.name, alias.id))
    }

    fn alias(&self, id: Option<i64>) -> Option<Alias> {
        id.and_then(|id| self.aliases.get(&id).copied())
            .unwrap_or(Some(self.unseen))
    }

    /// The same replacement in raw log lines
    pub fn rewrite(&self, lines: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(lines.len());
        let mut copied = 0;
        for player in players(lines) {
            let Some(alias) = self.alias(player.id) else {
                continue;
            };
            out.extend_from_slice(&lines[copied..player.start]);
            out.extend_from_slice(format!("{}#{}", alias.name.as_str(), alias.id).as_bytes());
            copied = player.end;
        }
        out.extend_from_slice(&lines[copied..]);
        out
    }
}

/// Every mention of a player in raw log lines, companion owners included
pub fn player_ids(lines: &[u8]) -> impl Iterator<Item = i64> {
    players(lines).filter_map(|player| player.id)
}

/// The mentions of players that `HiddenNames::rewrite` would still change
pub fn named_players(lines: &[u8]) -> impl Iterator<Item = &[u8]> {
    players(lines).filter_map(|player| {
        let mention = &lines[player.start..player.end];
        let is_hidden = player.id.is_some_and(|id| match id {
            0 => mention == b"Player#0",
            _ => mention == format!("Player {id}#{id}").as_bytes(),
        });
        (!is_hidden).then_some(mention)
    })
}

/// A `[@` inside a name is part of it, so every byte is read once
fn players(lines: &[u8]) -> impl Iterator<Item = PlayerRef> {
    let mut read_to = 0;
    memmem::find_iter(lines, PLAYER).filter_map(move |at| {
        if at < read_to {
            return None;
        }
        let player = player_at(lines, at + PLAYER.len());
        read_to = player.end;
        Some(player)
    })
}

fn player_at(bytes: &[u8], start: usize) -> PlayerRef {
    let name_end = bytes[start..]
        .iter()
        .position(|b| matches!(b, b'#' | b'|' | b'/' | b']' | b'\n'))
        .map_or(bytes.len(), |len| start + len);
    if bytes.get(name_end) != Some(&b'#') {
        return PlayerRef {
            start,
            id: None,
            end: name_end,
        };
    }
    let digits = name_end + 1;
    let end = bytes[digits..]
        .iter()
        .position(|b| !b.is_ascii_digit())
        .map_or(bytes.len(), |len| digits + len);
    let id = std::str::from_utf8(&bytes[digits..end])
        .ok()
        .and_then(|id| id.parse().ok());
    PlayerRef { start, id, end }
}

/// The game writes these two only for the player who logs. A file can hold several logins.
fn local_players(log: &[u8]) -> HashSet<i64> {
    let mut found = HashSet::new();
    for id in [effect_type_id::AREAENTERED, effect_id::ENTERCOMBAT] {
        let mut read_to = 0;
        for at in memmem::find_iter(log, format!("{{{id}}}").as_bytes()) {
            // One line can hold the id many times
            if at < read_to {
                continue;
            }
            let start = memrchr(b'\n', &log[..at]).map_or(0, |newline| newline + 1);
            let end = memchr(b'\n', &log[at..]).map_or(log.len(), |len| at + len);
            read_to = end;
            let line = &log[start..end];
            if line.get(SOURCE_START..).is_some_and(|rest| rest.starts_with(PLAYER))
                && let Some(player) = player_at(line, SOURCE_START + PLAYER.len()).id
            {
                found.insert(player);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{EntityKind, LogParser};

    const LOG: &str = "\
[20:00:00.000] [@Vexa Tor#690129185314118|(1.00,2.00,3.00,4.00)|(100/100)] [] [] [AreaEntered {836045448953664}: Dxun {833571547775792}] (he3000) <v7.0.0b>
[20:00:01.000] [@Oru#689501114780828/Raina Temple {493328533553152}:87481369009487|(1.00,2.00,3.00,4.00)|(90/90)] [@Vexa Tor#690129185314118|(1.00,2.00,3.00,4.00)|(100/100)] [] [Event {836045448945472}: TargetSet {836045448953668}]
[20:00:02.000] [@Kael Dun#690062569980503|(1.00,2.00,3.00,4.00)|(80/80)] [=] [] [Spend {836045448945473}: Force {836045448938502}] (44.0)
[20:00:03.000] [Sparky {3273941900591104}:5320000112163|(1.00,2.00,3.00,4.00)|(70/70)] [@Oru#689501114780828|(1.00,2.00,3.00,4.00)|(60/60)] [] [Event {836045448945472}: TargetSet {836045448953668}]
";

    use crate::game_time::GameTime;

    fn entities(log: &str, hidden: Option<HiddenNames>) -> Vec<(EntityKind, String, i64)> {
        let started = GameTime::from_iso("2026-01-26T20:00:00").unwrap();
        let mut parser = LogParser::new(started);
        if let Some(hidden) = hidden {
            parser = parser.with_hidden_names(hidden);
        }
        log.lines()
            .flat_map(|line| {
                let event = parser.parse_line(1, line).unwrap();
                [event.source, event.target]
            })
            .map(|e| (e.kind, e.name.as_str().to_string(), e.id))
            .collect()
    }

    #[test]
    fn players_are_numbered_by_first_appearance() {
        let player = |n: i64| (EntityKind::Player, format!("Player {n}"), n);
        let raina = (EntityKind::Companion, "Raina Temple".to_string(), 87481369009487);
        let sparky = (EntityKind::Npc, "Sparky".to_string(), 5320000112163);
        let nobody = (EntityKind::Empty, String::new(), 0);
        let vexa = (EntityKind::Player, "Vexa Tor".to_string(), 690129185314118);

        let everyone = HiddenNames::scan(LOG.as_bytes(), HideNames::Everyone);
        let expected = [
            player(1),
            nobody.clone(),
            raina.clone(),
            player(1),
            player(3),
            player(3),
            sparky.clone(),
            player(2),
        ];
        let cut = String::from_utf8(everyone.rewrite(LOG.as_bytes())).unwrap();
        assert_eq!(entities(LOG, Some(everyone)), expected);
        assert_eq!(entities(&cut, None), expected);
        assert_eq!(named_players(LOG.as_bytes()).count(), 5);
        assert_eq!(named_players(cut.as_bytes()).count(), 0);
        for private in [
            "Vexa",
            "Oru",
            "Kael",
            "690129185314118",
            "689501114780828",
            "690062569980503",
        ] {
            assert!(!cut.contains(private), "{private}");
        }

        let others = HiddenNames::scan(LOG.as_bytes(), HideNames::Others);
        assert_eq!(
            entities(LOG, Some(others)),
            [
                vexa.clone(),
                nobody,
                raina,
                vexa,
                player(2),
                player(2),
                sparky,
                player(1)
            ]
        );
    }

    #[test]
    fn a_player_inside_a_name_is_hidden_with_it() {
        let line = b"[@Vexa [@Oru#5|] [@Vexa#5|]";
        let hidden = HiddenNames::scan(line, HideNames::Everyone);
        assert_eq!(hidden.rewrite(line), b"[@Player 1#1|] [@Player 1#1|]");
        let named = named_players(b"[@Player 1#2|] [@Player#0|] [@Vexa|] [@Player 3");
        assert_eq!(named.collect::<Vec<_>>(), [&b"Player 1#2"[..], b"Vexa", b"Player 3"]);
    }
}
