use super::*;
use crate::game_data::{defense_type, effect_id, effect_type_id};
use crate::game_time::GameTime;
use crate::log::LogDate;
use crate::name::Name;
use baras_types::damage_type::{ELEMENTAL, ENERGY, INTERNAL, KINETIC};
use baras_types::{Class, Discipline, Position};
use chrono::{Days, NaiveTime};
use memchr::{memchr, memmem};
use memchr::{memchr_iter, memchr2_iter};
use std::path::Path;
use std::sync::OnceLock;

mod names;
#[cfg(test)]
mod tests;

pub use names::{HiddenNames, HideNames, named_players, player_ids};

/// The longest seen in 13.5 million lines, German and French ones among them, has 453
pub(crate) const MAX_LINE_BYTES: usize = 4096;
/// The longest seen has 52
const MAX_NAME_BYTES: usize = 256;

macro_rules! parse_i64 {
    ($s:expr) => {
        $s.parse::<i64>().unwrap_or_default()
    };
}
macro_rules! parse_i32 {
    ($s:expr) => {
        $s.parse::<i32>().unwrap_or_default()
    };
}

/// The log's name for an ability or effect, or the game data's internal name when the log has none
fn named(name: &str, id: i64) -> &str {
    match name.is_empty() {
        true => crate::game_data::internal_name(id).unwrap_or(name),
        false => name,
    }
}

fn discipline_from_names(class: &str, discipline: &str) -> Option<Discipline> {
    let class = Class::from_name(class.rsplit(' ').next()?)?;
    let name = discipline.split_once(" (").map_or(discipline, |(name, _)| name);
    Discipline::from_name(name).filter(|d| d.class() == class)
}

/// None for a name too long to be the game's: every one read is kept until the process ends
fn intern_name(name: &str) -> Option<Name> {
    (name.len() <= MAX_NAME_BYTES).then(|| Name::new(name))
}

/// The time of day a raw line starts with
pub fn line_time(line: &[u8]) -> Option<NaiveTime> {
    let line = &line[..line.len().min(MAX_LINE_BYTES)];
    let start = memchr(b'[', line)? + 1;
    let end = start + 12;
    parse_time(line.get(start..end)?).filter(|_| line.get(end) == Some(&b']'))
}

fn parse_time(b: &[u8]) -> Option<NaiveTime> {
    if b.len() != 12 || b[2] != b':' || b[5] != b':' || b[8] != b'.' {
        return None;
    }
    let mut all_digits = true;
    let mut digit = |at: usize| {
        let digit = b[at].wrapping_sub(b'0');
        all_digits &= digit <= 9;
        u32::from(digit)
    };
    let hour = digit(0) * 10 + digit(1);
    let minute = digit(3) * 10 + digit(4);
    let second = digit(6) * 10 + digit(7);
    let millis = digit(9) * 100 + digit(10) * 10 + digit(11);
    if !all_digits {
        return None;
    }
    NaiveTime::from_hms_milli_opt(hour, minute, second, millis)
}

pub struct LogParser {
    date: LogDate,
    /// The log's first line, dated. The midnight reference (a line earlier than it is next day), not the filename time:
    /// the game stamps the first lines before creating the file.
    anchor: OnceLock<GameTime>,
    hidden_names: Option<HiddenNames>,
}

impl LogParser {
    /// The first line parsed is taken as the log's first line: for parsing in order from the start.
    pub fn new(date: impl Into<LogDate>) -> Self {
        Self {
            date: date.into(),
            anchor: OnceLock::new(),
            hidden_names: None,
        }
    }

    /// For parsing out of order or from the middle: `LogDate::started_at` finds the time.
    pub fn resumed(first_line_at: GameTime) -> Self {
        Self {
            date: LogDate::Started(first_line_at),
            anchor: OnceLock::from(first_line_at),
            hidden_names: None,
        }
    }

    pub fn with_hidden_names(self, names: HiddenNames) -> Self {
        Self {
            hidden_names: Some(names),
            ..self
        }
    }

    /// Anchored on the file's first line with a time, for parsing out of order or from the middle.
    pub fn for_file(path: &Path, date: impl Into<LogDate>) -> Self {
        let date = date.into();
        let first_line_at = crate::log::map(path).ok().and_then(|log| date.started_at(&log));
        first_line_at.map_or_else(|| Self::new(date), Self::resumed)
    }

    /// The first line with a time counts, even when the rest of it cannot be read
    pub(crate) fn anchor_on(&self, line: &[u8]) {
        if self.anchor.get().is_none()
            && let Some(first) = line_time(line)
        {
            let _ = self.anchor.set(self.date.first_line_at(first));
        }
    }

    pub fn parse_line(&self, line_number: u64, _line: &str) -> Option<CombatEvent> {
        let b = _line.as_bytes();
        if b.len() > MAX_LINE_BYTES {
            return None;
        }

        // Top-level `[...]` groups only: names can hold their own brackets (`Asleep [Any]`)
        let mut brackets = [0usize; 5];
        let mut end_brackets = [0usize; 5];
        let mut count = 0;
        let mut depth = 0u8;

        for pos in memchr2_iter(b'[', b']', b) {
            if b[pos] == b'[' {
                if depth == 0 {
                    if count == 5 {
                        return None;
                    }
                    brackets[count] = pos;
                }
                depth = depth.checked_add(1)?;
            } else {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    end_brackets[count] = pos;
                    count += 1;
                }
            }
        }

        if count != 5 || depth != 0 {
            return None;
        }

        let time_segment = _line.get(brackets[0] + 1..end_brackets[0]).unwrap_or("");
        let source_entity_segment = _line.get(brackets[1] + 1..end_brackets[1]).unwrap_or("");
        let target_entity_segment = _line.get(brackets[2] + 1..end_brackets[2]).unwrap_or("");
        let action_segment = _line.get(brackets[3] + 1..end_brackets[3]).unwrap_or("");
        let effect_segment = _line.get(brackets[4] + 1..end_brackets[4]).unwrap_or("");
        let details_segment = _line.get(end_brackets[4] + 1..).unwrap_or("");

        let timestamp = self.parse_timestamp(time_segment)?;
        let source = self.parse_entity(source_entity_segment)?;
        let target = self.parse_entity(target_entity_segment)?;
        let action = LogParser::parse_ability(action_segment)?;

        let target = if target.kind == EntityKind::SelfReference {
            source.clone()
        } else {
            target
        };

        let mut effect = LogParser::parse_effect(effect_segment)?;
        // AreaEntered lines end in `(he3000) <v7.0.0b>`: server code, log format
        if effect.type_id == effect_type_id::AREAENTERED
            && let Some(open) = details_segment.find("(he")
            && let Some(len) = details_segment[open..].find(')')
        {
            effect.server = intern_name(&details_segment[open + 1..open + len])?;
        }
        let details = LogParser::parse_details(details_segment, effect.id, effect.type_id)?;

        let event = CombatEvent {
            line_number,
            timestamp,
            source,
            target,
            ability: action,
            effect,
            details,
        };

        Some(event)
    }

    fn parse_timestamp(&self, segment: &str) -> Option<GameTime> {
        let time = parse_time(segment.as_bytes())?;
        let anchor = self.anchor.get_or_init(|| self.date.first_line_at(time)).naive();
        let date = anchor.date().and_time(time);
        if time < anchor.time() {
            date.checked_add_days(Days::new(1)).map(GameTime::from_log)
        } else {
            Some(GameTime::from_log(date))
        }
    }

    fn parse_entity(&self, segment: &str) -> Option<Entity> {
        let bytes = segment.as_bytes();
        let self_target_pos = memchr(b'=', bytes);

        if self_target_pos.is_some() {
            return Some(Entity {
                kind: EntityKind::SelfReference,
                ..Default::default()
            });
        }
        if segment.is_empty() {
            return Some(Entity { ..Default::default() });
        }

        let mut pipe_iter = memchr_iter(b'|', bytes);
        let pipe0 = pipe_iter.next()?;
        let pipe1 = pipe_iter.next()?;

        let name_segment = segment.get(..pipe0).unwrap_or("");
        let position = LogParser::parse_position(segment.get(pipe0 + 1..pipe1).unwrap_or(""));
        let health_segment = segment.get(pipe1..).unwrap_or("");

        let (name, class_id, log_id, entity_type) = LogParser::parse_entity_name_id(name_segment)?;
        if name.len() > MAX_NAME_BYTES {
            return None;
        }
        let health = LogParser::parse_entity_health(health_segment)?;
        let (name, log_id) = match &self.hidden_names {
            Some(hidden) if entity_type == EntityKind::Player => {
                hidden.alias_of(log_id).unwrap_or_else(|| (Name::new(name), log_id))
            }
            _ => (Name::new(name), log_id),
        };

        Some(Entity {
            name,
            npc_id: class_id,
            id: log_id,
            kind: entity_type,
            health,
            position,
        })
    }

    fn parse_position(segment: &str) -> Option<Position> {
        let bytes = segment.as_bytes();
        if bytes.len() < 2 || bytes[0] != b'(' || bytes[bytes.len() - 1] != b')' {
            return None;
        }

        let mut vals = [0.0f32; 4];
        let mut idx = 0;
        for part in segment[1..segment.len() - 1].split(',') {
            if idx >= 4 {
                return None;
            }
            vals[idx] = LogParser::parse_fixed_f32(part.as_bytes())?;
            idx += 1;
        }
        if idx != 4 {
            return None;
        }

        Some(Position {
            x: vals[0],
            y: vals[1],
            z: vals[2],
            facing: vals[3],
        })
    }

    /// Coordinates are always logged with two decimals, so manual digit accumulation avoids float parsing on the hot
    /// path.
    fn parse_fixed_f32(b: &[u8]) -> Option<f32> {
        // An i64 holds any 18 digits
        if b.is_empty() || b.len() > 18 {
            return None;
        }
        let neg = b[0] == b'-';
        let mut i = usize::from(neg);
        let mut scaled: i64 = 0;
        let mut seen_digit = false;
        while i < b.len() && b[i].is_ascii_digit() {
            scaled = scaled * 10 + (b[i] - b'0') as i64;
            seen_digit = true;
            i += 1;
        }
        let mut frac_digits = 0u32;
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                if frac_digits < 2 {
                    scaled = scaled * 10 + (b[i] - b'0') as i64;
                    frac_digits += 1;
                }
                i += 1;
            }
        }
        if !seen_digit || i != b.len() {
            return None;
        }
        let value = scaled as f32 / [1.0, 10.0, 100.0][frac_digits as usize];
        Some(if neg { -value } else { value })
    }

    fn parse_entity_health(segment: &str) -> Option<(i32, i32)> {
        let bytes = segment.as_bytes();
        let paren = memchr(b'(', bytes);
        let slash = memchr(b'/', bytes);
        let paren_end = memchr(b')', bytes);

        let current_health = parse_i32!(segment.get(paren? + 1..slash?).unwrap_or(""));
        let health_end_pos = parse_i32!(segment.get(slash? + 1..paren_end?).unwrap_or(""));

        Some((current_health, health_end_pos))
    }

    fn parse_entity_name_id(segment: &str) -> Option<(&str, i64, i64, EntityKind)> {
        let bytes = segment.as_bytes();

        let brace = memchr(b'{', bytes);
        let end_brace = memchr(b'}', bytes);
        let hashtag = memchr(b'#', bytes);
        let slash = memchr(b'/', bytes);

        if hashtag.is_some() {
            let player_name = segment.get(1..hashtag?).unwrap_or("");

            if slash.is_none() {
                let player_id = parse_i64!(segment.get(hashtag? + 1..).unwrap_or(""));

                return Some((player_name, 0, player_id, EntityKind::Player));
            } else {
                let companion_name = segment.get(slash? + 1..brace?.saturating_sub(1)).unwrap_or("");
                let companion_char_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));
                let companion_log_id = parse_i64!(segment.get(end_brace? + 2..).unwrap_or(""));

                return Some((
                    companion_name,
                    companion_char_id,
                    companion_log_id,
                    EntityKind::Companion,
                ));
            }
        }

        let npc_name = segment.get(..brace?).unwrap_or("").trim();
        let npc_char_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));
        let npc_log_id = parse_i64!(segment.get(end_brace? + 2..).unwrap_or(""));

        Some((npc_name, npc_char_id, npc_log_id, EntityKind::Npc))
    }

    fn parse_ability(segment: &str) -> Option<Ability> {
        let bytes = segment.as_bytes();

        let brace = memchr(b'{', bytes);
        let end_brace = memchr(b'}', bytes);

        if segment.is_empty() {
            return Some(Ability { ..Default::default() });
        }

        let ability_name = segment.get(..brace?).unwrap_or("").trim();
        let ability_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));

        Some(Ability {
            name: intern_name(named(ability_name, ability_id))?,
            id: ability_id,
        })
    }

    fn parse_effect(segment: &str) -> Option<Effect> {
        let bytes = segment.as_bytes();
        let slash = memchr(b'/', bytes);

        let mut braces = [0usize; 3];
        let mut end_braces = [0usize; 3];
        let mut brace_count = 0;
        let mut end_brace_count = 0;

        for pos in memchr_iter(b'{', bytes) {
            if brace_count < 3 {
                braces[brace_count] = pos;
                brace_count += 1;
            }
        }
        for pos in memchr_iter(b'}', bytes) {
            if end_brace_count < 3 {
                end_braces[end_brace_count] = pos;
                end_brace_count += 1;
            }
        }

        if brace_count < 2 || end_brace_count < 2 {
            if brace_count == 0 && segment.trim() == "Average durability" {
                return Some(Effect {
                    type_id: effect_type_id::AVERAGE_DURABILITY,
                    ..Default::default()
                });
            }
            return Some(Effect { ..Default::default() });
        }

        let type_name = intern_name(segment.get(..braces[0]).unwrap_or("").trim())?;
        let type_id = parse_i64!(segment.get(braces[0] + 1..end_braces[0]).unwrap_or(""));
        let effect_name = segment
            .get(end_braces[0] + 2..braces[1].saturating_sub(1))
            .unwrap_or("")
            .trim();
        let effect_id = parse_i64!(segment.get(braces[1] + 1..end_braces[1]).unwrap_or(""));
        let effect_name = intern_name(named(effect_name, effect_id))?;

        let (difficulty_name, difficulty_id) = if type_id == effect_type_id::AREAENTERED && brace_count == 3 {
            (
                intern_name(segment.get(end_braces[1] + 1..braces[2]).unwrap_or("").trim())?,
                parse_i64!(segment.get(braces[2] + 1..end_braces[2]).unwrap_or("")),
            )
        } else {
            (Name::new(""), 0)
        };

        let (discipline_name, discipline_id) = if type_id == effect_type_id::DISCIPLINECHANGED {
            let name = segment.get(slash? + 1..braces[2]).unwrap_or("").trim();
            let id = parse_i64!(segment.get(braces[2] + 1..end_braces[2]).unwrap_or(""));
            let by_name = if id == 0 {
                discipline_from_names(effect_name.as_str(), name)
            } else {
                None
            };
            match by_name {
                Some(known) => (intern_name(known.name())?, known.guid()),
                None => (intern_name(name)?, id),
            }
        } else {
            (Name::new(""), 0)
        };

        Some(Effect {
            type_name,
            type_id,
            name: effect_name,
            id: effect_id,
            difficulty_name,
            difficulty_id,
            discipline_name,
            discipline_id,
            server: Name::default(),
        })
    }

    fn parse_details(segment: &str, effect_id: i64, effect_type_id: i64) -> Option<Details> {
        match effect_id {
            effect_id::DAMAGE => LogParser::parse_dmg_details(segment),
            effect_id::HEAL => LogParser::parse_heal_details(segment),
            effect_id::TAUNT | effect_id::MODIFYTHREAT => {
                let bytes = segment.as_bytes();
                let angle = memchr(b'<', bytes);
                let angle_end = memchr(b'>', bytes);
                let threat = angle
                    .zip(angle_end)
                    .and_then(|(s, e)| segment.get(s + 1..e)?.parse::<f32>().ok())
                    .unwrap_or_default();
                Some(Details {
                    threat,
                    ..Default::default()
                })
            }
            _ => {
                if (effect_type_id == effect_type_id::APPLYEFFECT || effect_type_id == effect_type_id::MODIFYCHARGES)
                    && memchr(b'(', segment.as_bytes()).is_some()
                {
                    LogParser::parse_charges(segment)
                } else if effect_type_id == effect_type_id::SPEND
                    || effect_type_id == effect_type_id::RESTORE
                    || effect_type_id == effect_type_id::DISCIPLINECHANGED
                    || effect_type_id == effect_type_id::AVERAGE_DURABILITY
                    || effect_id == effect_id::FALLING_DAMAGE
                {
                    // Spend, Restore and FallingDamage lines carry the amount as "(10.0)";
                    // 8.0 DisciplineChanged its item rating "(343)", durability its fraction
                    let bytes = segment.as_bytes();
                    let resource_amount = memchr(b'(', bytes)
                        .zip(memchr(b')', bytes))
                        .and_then(|(s, e)| segment.get(s + 1..e)?.trim().parse::<f32>().ok())
                        .unwrap_or_default();
                    Some(Details {
                        resource_amount,
                        ..Default::default()
                    })
                } else if effect_type_id == effect_type_id::PHASE_EVENT {
                    Some(Details {
                        raid: LogParser::parse_raid_marker(segment).map(Box::new),
                        ..Default::default()
                    })
                } else {
                    Some(Details { ..Default::default() })
                }
            }
        }
    }

    /// `(-6890861360968059140, 4900) <players: 3, difficulty: 2, nightmare: true>`
    fn parse_raid_marker(segment: &str) -> Option<RaidMarker> {
        let (ids, rest) = segment.trim().strip_prefix('(')?.split_once(')')?;
        let (encounter_id, pull_id) = ids.split_once(',')?;
        let mut fields = rest.trim().strip_prefix('<')?.strip_suffix('>')?.split(',');
        let mut field = |name: &str| {
            fields
                .next()?
                .trim()
                .strip_prefix(name)?
                .strip_prefix(':')
                .map(str::trim)
        };
        Some(RaidMarker {
            encounter_id: encounter_id.trim().parse().ok()?,
            pull_id: pull_id.trim().parse().ok()?,
            players: field("players")?.parse().ok()?,
            difficulty: field("difficulty")?.parse().ok()?,
            nightmare: field("nightmare")?.parse().ok()?,
        })
    }

    fn parse_dmg_details(segment: &str) -> Option<Details> {
        let bytes = segment.as_bytes();

        let paren = memchr(b'(', bytes)?;
        let paren_end = LogParser::rfind_matching_paren(bytes, paren)?;
        let angle = memchr(b'<', bytes);
        let angle_end = memchr(b'>', bytes);

        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let inner_bytes = inner.as_bytes();

        let threat = angle
            .zip(angle_end)
            .and_then(|(s, e)| segment.get(s + 1..e)?.parse::<f32>().ok())
            .unwrap_or_default();

        // `(0 -)`: nullified damage from reflect
        if inner.trim() == "0 -" {
            return Some(Details {
                damage: 0,
                defense_type_id: defense_type::REFLECTED,
                is_reflect: true,
                threat,
                ..Default::default()
            });
        }

        let is_crit = memchr(b'*', inner_bytes).is_some();

        let dash = memchr(b'-', inner_bytes);
        let defense_type_id = if let Some(dash_pos) = dash {
            let after_dash = inner.get(dash_pos + 1..).unwrap_or("");
            let after_bytes = after_dash.as_bytes();
            if let (Some(b), Some(be)) = (memchr(b'{', after_bytes), memchr(b'}', after_bytes)) {
                parse_i64!(after_dash.get(b + 1..be).unwrap_or(""))
            } else {
                0
            }
        } else {
            0
        };

        // match this pattern only shows up in lines containing "reflect"
        let is_reflect = memmem::find(inner_bytes, b"}(").is_some();

        let amount_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let damage = parse_i32!(inner.get(..amount_end).unwrap_or(""));

        let tilde = memchr(b'~', inner_bytes);
        let damage_effective = tilde
            .map(|pos| {
                let start = pos + 1;
                let end = inner
                    .get(start..)
                    .unwrap_or("")
                    .find(|c: char| !c.is_ascii_digit())
                    .map(|e| start + e)
                    .unwrap_or(inner.len());
                parse_i32!(inner.get(start..end).unwrap_or(""))
            })
            .unwrap_or(damage);
        let brace = memchr(b'{', inner_bytes);
        let brace_end = memchr(b'}', inner_bytes);

        let (damage_type, damage_type_id) = if let (Some(bs), Some(be)) = (brace, brace_end) {
            let type_start = inner
                .get(..bs)
                .unwrap_or("")
                .trim_end()
                .rfind(|c: char| c.is_whitespace())
                .map(|p| p + 1)
                .unwrap_or(0);
            let damage_type = inner.get(type_start..bs).unwrap_or("").trim();
            let damage_type_id = parse_i64!(inner.get(bs + 1..be).unwrap_or(""));
            // The first brace is a defense or absorbed marker when the type is left blank
            if matches!(damage_type_id, KINETIC | ENERGY | ELEMENTAL | INTERNAL) {
                (intern_name(damage_type)?, damage_type_id)
            } else {
                (Name::new(""), 0)
            }
        } else {
            (Name::new(""), 0)
        };

        let damage_absorbed = if let Some(absorbed_pos) = memchr::memmem::find(inner_bytes, b"{836045448945511}") {
            let before_absorbed = inner.get(..absorbed_pos).unwrap_or("");
            if let Some(nested_paren) = before_absorbed.rfind('(') {
                let num_section = before_absorbed.get(nested_paren + 1..).unwrap_or("").trim_start();
                let num_end = num_section
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(num_section.len());
                Some(parse_i32!(num_section.get(..num_end).unwrap_or("")))
            } else {
                Some(0)
            }
        } else {
            None
        }
        .unwrap_or(0);
        Some(Details {
            damage,
            is_crit,
            is_reflect,
            damage_effective,
            damage_type,
            damage_type_id,
            defense_type_id,
            damage_absorbed,
            threat,
            ..Default::default()
        })
    }
    fn rfind_matching_paren(bytes: &[u8], start: usize) -> Option<usize> {
        let mut depth = 0;
        for (i, &b) in bytes[start..].iter().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(start + i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn parse_heal_details(segment: &str) -> Option<Details> {
        let bytes = segment.as_bytes();

        let paren = memchr(b'(', bytes)?;
        let paren_end = memchr(b')', bytes)?;
        let angle = memchr(b'<', bytes);
        let angle_end = memchr(b'>', bytes);

        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let inner_bytes = inner.as_bytes();

        // Threat only present if effective heal occurred
        let threat = angle
            .zip(angle_end)
            .and_then(|(s, e)| segment.get(s + 1..e)?.parse::<f32>().ok())
            .unwrap_or_default();

        let is_crit = memchr(b'*', inner_bytes).is_some();

        let amount_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let heal_amount = parse_i32!(inner.get(..amount_end).unwrap_or(""));

        let tilde = memchr(b'~', inner_bytes);
        let heal_effective = tilde
            .map(|pos| {
                let start = pos + 1;
                let end = inner
                    .get(start..)
                    .unwrap_or("")
                    .find(|c: char| !c.is_ascii_digit())
                    .map(|e| start + e)
                    .unwrap_or(inner.len());
                parse_i32!(inner.get(start..end).unwrap_or(""))
            })
            .unwrap_or(heal_amount);

        Some(Details {
            heal_amount,
            heal_effective,
            is_crit,
            threat,
            ..Default::default()
        })
    }

    fn parse_charges(segment: &str) -> Option<Details> {
        let bytes = segment.as_bytes();

        let paren = memchr(b'(', bytes)?;
        let paren_end = memchr(b')', bytes)?;
        let brace = memchr(b'{', bytes)?;
        let brace_end = memchr(b'}', bytes)?;

        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let count_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let charges = parse_i32!(inner.get(..count_end).unwrap_or(""));

        let ability_id = parse_i64!(segment.get(brace + 1..brace_end).unwrap_or(""));

        Some(Details {
            charges,
            ability_id,
            ..Default::default()
        })
    }
}
