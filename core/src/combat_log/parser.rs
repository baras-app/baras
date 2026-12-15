use super::*;
use crate::context::{empty_istr, intern};
use crate::game_data::{defense_type, effect_id, effect_type_id};
use chrono::{Days, NaiveDateTime, NaiveTime};
use memchr::{memchr, memmem};
use memchr::{memchr_iter, memchr2_iter};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

/// A first line this far from the filename time is across midnight from it:
/// ahead, written before midnight into a file named just after it; behind, a
/// filename clock that is still before midnight (seen an hour behind the lines).
const OTHER_DAY_LEAD_HOURS: i64 = 12;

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

/// Lines carry a time of day only. The date comes from the filename, and the
/// log's first line is the reference for midnight: lines are written in order,
/// so one earlier than the first is on the next day. The filename's time is not
/// that reference, because the game stamps the first lines before it creates
/// the file.
/// `HH:MM:SS.mmm`
/// The log's name for an ability or effect, or the game data's internal name
/// when the log has none (boss mechanics the game shows no name for)
fn named(name: &str, id: i64) -> &str {
    match name.is_empty() {
        true => crate::game_data::internal_name(id).unwrap_or(name),
        false => name,
    }
}

fn parse_time(segment: &str) -> Option<NaiveTime> {
    let b = segment.as_bytes();
    if b.len() != 12 || b[2] != b':' || b[5] != b':' || b[8] != b'.' {
        return None;
    }
    let hour = (b[0] - b'0') * 10 + (b[1] - b'0');
    let minute = (b[3] - b'0') * 10 + (b[4] - b'0');
    let second = (b[6] - b'0') * 10 + (b[7] - b'0');
    let millis = (b[9] - b'0') as u16 * 100 + (b[10] - b'0') as u16 * 10 + (b[11] - b'0') as u16;
    NaiveTime::from_hms_milli_opt(hour as u32, minute as u32, second as u32, millis as u32)
}

pub struct LogParser {
    /// Date and time in the filename
    file_time: NaiveDateTime,
    /// The log's first line, dated
    anchor: OnceLock<NaiveDateTime>,
}

impl LogParser {
    /// The first line parsed is taken as the log's first line: for parsing a
    /// log in order from its start.
    pub fn new(session_date: NaiveDateTime) -> Self {
        Self {
            file_time: session_date,
            anchor: OnceLock::new(),
        }
    }

    /// Anchored on the file's actual first line, for parsing out of order or
    /// from the middle. A file with no line yet falls back to `new`.
    pub fn for_file(path: &Path, session_date: NaiveDateTime) -> Self {
        let parser = Self::new(session_date);
        let mut head = [0u8; 13];
        if let Ok(mut file) = std::fs::File::open(path)
            && file.read_exact(&mut head).is_ok()
            && head[0] == b'['
            && let Some(first) = std::str::from_utf8(&head[1..]).ok().and_then(parse_time)
        {
            let _ = parser.anchor.set(parser.anchor_at(first));
        }
        parser
    }

    fn anchor_at(&self, first: NaiveTime) -> NaiveDateTime {
        let date = self.file_time.date();
        let lead = first.signed_duration_since(self.file_time.time()).num_hours();
        let date = if lead >= OTHER_DAY_LEAD_HOURS {
            date.pred_opt().unwrap_or(date)
        } else if lead <= -OTHER_DAY_LEAD_HOURS {
            date.succ_opt().unwrap_or(date)
        } else {
            date
        };
        date.and_time(first)
    }

    pub fn parse_line(&self, line_number: u64, _line: &str) -> Option<CombatEvent> {
        let b = _line.as_bytes();

        // Top-level `[...]` groups only: names can hold their own brackets (`Asleep [Any]`)
        let mut brackets = [0usize; 5];
        let mut end_brackets = [0usize; 5];
        let mut count = 0;
        let mut depth = 0u8;

        for pos in memchr2_iter(b'[', b']', b) {
            if b[pos] == b'[' {
                if depth == 0 {
                    if count == 5 {
                        return None; // More than 5 groups = invalid
                    }
                    brackets[count] = pos;
                }
                depth += 1;
            } else {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    end_brackets[count] = pos;
                    count += 1;
                }
            }
        }

        // guard against invalid lines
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
        let source_entity = self.parse_entity(source_entity_segment)?;
        let target_entity = self.parse_entity(target_entity_segment)?;
        let action = LogParser::parse_action(action_segment)?;

        let target_entity = if target_entity.entity_type == EntityType::SelfReference {
            source_entity.clone()
        } else {
            target_entity
        };

        let mut effect = LogParser::parse_effect(effect_segment)?;
        // AreaEntered lines end in `(he3000) <v7.0.0b>`: server code, log format
        if effect.type_id == effect_type_id::AREAENTERED
            && let Some(open) = details_segment.find("(he")
            && let Some(len) = details_segment[open..].find(')')
        {
            effect.server = intern(&details_segment[open + 1..open + len]);
        }
        let details = LogParser::parse_details(details_segment, effect.effect_id, effect.type_id)?;

        let event = CombatEvent {
            line_number,
            timestamp,
            source_entity,
            target_entity,
            action,
            effect,
            details,
        };

        Some(event)
    }

    fn parse_timestamp(&self, segment: &str) -> Option<NaiveDateTime> {
        let time = parse_time(segment)?;
        let anchor = *self.anchor.get_or_init(|| self.anchor_at(time));
        let date = anchor.date().and_time(time);
        if time < anchor.time() {
            date.checked_add_days(Days::new(1))
        } else {
            Some(date)
        }
    }

    fn parse_entity(&self, segment: &str) -> Option<Entity> {
        let bytes = segment.as_bytes();
        let self_target_pos = memchr(b'=', bytes);

        // handle [=]
        if self_target_pos.is_some() {
            return Some(Entity {
                entity_type: EntityType::SelfReference,
                ..Default::default()
            });
        }
        //handle []
        if segment.is_empty() {
            return Some(Entity { ..Default::default() });
        }

        // Find first two pipes (only need positions 0 and 1)
        let mut pipe_iter = memchr_iter(b'|', bytes);
        let pipe0 = pipe_iter.next()?;
        let pipe1 = pipe_iter.next()?;

        let name_segment = segment.get(..pipe0).unwrap_or("");
        let position = LogParser::parse_position(segment.get(pipe0 + 1..pipe1).unwrap_or(""));
        let health_segment = segment.get(pipe1..).unwrap_or("");

        let (name, class_id, log_id, entity_type) = LogParser::parse_entity_name_id(name_segment)?;
        let health = LogParser::parse_entity_health(health_segment)?;

        Some(Entity {
            name: intern(name),
            class_id,
            log_id,
            entity_type,
            health,
            position,
        })
    }

    /// Parse `(x,y,z,facing)` from the entity segment.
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

    /// Parse a signed decimal with up to two fractional digits as f32.
    /// Coordinates are always logged with two decimals, so manual digit
    /// accumulation avoids float parsing on the hot path.
    fn parse_fixed_f32(b: &[u8]) -> Option<f32> {
        if b.is_empty() {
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

    fn parse_entity_name_id(segment: &str) -> Option<(&str, i64, i64, EntityType)> {
        let bytes = segment.as_bytes();

        let brace = memchr(b'{', bytes);
        let end_brace = memchr(b'}', bytes);
        let hashtag = memchr(b'#', bytes);
        let slash = memchr(b'/', bytes);

        // Parse Player and Player Companion
        if hashtag.is_some() {
            let player_name = segment.get(1..hashtag?).unwrap_or("");

            if slash.is_none() {
                let player_id = parse_i64!(segment.get(hashtag? + 1..).unwrap_or(""));

                return Some((player_name, 0, player_id, EntityType::Player));
            } else {
                let companion_name = segment.get(slash? + 1..brace?.saturating_sub(1)).unwrap_or("");
                let companion_char_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));
                let companion_log_id = parse_i64!(segment.get(end_brace? + 2..).unwrap_or(""));

                return Some((
                    companion_name,
                    companion_char_id,
                    companion_log_id,
                    EntityType::Companion,
                ));
            }
        }

        // if no '#' detected parse NPC
        let npc_name = segment.get(..brace?).unwrap_or("").trim();
        let npc_char_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));
        let npc_log_id = parse_i64!(segment.get(end_brace? + 2..).unwrap_or(""));

        Some((npc_name, npc_char_id, npc_log_id, EntityType::Npc))
    }

    fn parse_action(segment: &str) -> Option<Action> {
        let bytes = segment.as_bytes();

        let brace = memchr(b'{', bytes);
        let end_brace = memchr(b'}', bytes);

        if segment.is_empty() {
            return Some(Action { ..Default::default() });
        }

        let action_name = segment.get(..brace?).unwrap_or("").trim();
        let action_id = parse_i64!(segment.get(brace? + 1..end_brace?).unwrap_or(""));

        Some(Action {
            name: intern(named(action_name, action_id)),
            action_id,
        })
    }

    fn parse_effect(segment: &str) -> Option<Effect> {
        let bytes = segment.as_bytes();
        let slash = memchr(b'/', bytes);

        // Collect up to 3 brace positions without heap allocation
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

        let type_name = intern(segment.get(..braces[0]).unwrap_or("").trim());
        let type_id = parse_i64!(segment.get(braces[0] + 1..end_braces[0]).unwrap_or(""));
        let effect_name = segment
            .get(end_braces[0] + 2..braces[1].saturating_sub(1))
            .unwrap_or("")
            .trim();
        let effect_id = parse_i64!(segment.get(braces[1] + 1..end_braces[1]).unwrap_or(""));
        let effect_name = intern(named(effect_name, effect_id));

        let (difficulty_name, difficulty_id) = if type_id == effect_type_id::AREAENTERED && brace_count == 3 {
            (
                intern(segment.get(end_braces[1] + 1..braces[2]).unwrap_or("").trim()),
                parse_i64!(segment.get(braces[2] + 1..end_braces[2]).unwrap_or("")),
            )
        } else {
            (intern(""), 0)
        };

        let (discipline_name, discipline_id) = if type_id == effect_type_id::DISCIPLINECHANGED {
            (
                intern(segment.get(slash? + 1..braces[2]).unwrap_or("").trim()),
                parse_i64!(segment.get(braces[2] + 1..end_braces[2]).unwrap_or("")),
            )
        } else {
            (intern(""), 0)
        };

        Some(Effect {
            type_name,
            type_id,
            effect_name,
            effect_id,
            difficulty_name,
            difficulty_id,
            discipline_name,
            discipline_id,
            server: empty_istr(),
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
                } else {
                    Some(Details { ..Default::default() })
                }
            }
        }
    }

    fn parse_dmg_details(segment: &str) -> Option<Details> {
        let bytes = segment.as_bytes();

        // Find main delimiters
        let paren = memchr(b'(', bytes)?;
        let paren_end = LogParser::rfind_matching_paren(bytes, paren)?;
        let angle = memchr(b'<', bytes);
        let angle_end = memchr(b'>', bytes);

        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let inner_bytes = inner.as_bytes();

        // Parse threat from <value>
        let threat = angle
            .zip(angle_end)
            .and_then(|(s, e)| segment.get(s + 1..e)?.parse::<f32>().ok())
            .unwrap_or_default();

        // Handle edge case: (0 -) - nullified damage from reflect
        if inner.trim() == "0 -" {
            return Some(Details {
                dmg_amount: 0,
                defense_type_id: defense_type::REFLECTED,
                is_reflect: true,
                threat,
                ..Default::default()
            });
        }

        // Check for crit marker
        let is_crit = memchr(b'*', inner_bytes).is_some();

        // Check for reflected marker

        // Check for avoidance (-miss, -dodge, -parry, -immune, -resist, -deflect, -shield, -)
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

        // Parse amount (first number)
        let amount_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let dmg_amount = parse_i32!(inner.get(..amount_end).unwrap_or(""));

        // Parse effective damage after ~
        let tilde = memchr(b'~', inner_bytes);
        let dmg_effective = tilde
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
            .unwrap_or(dmg_amount);
        // Find damage type and ID (first { } pair in inner, but not "reflected" or "absorbed")
        let brace = memchr(b'{', inner_bytes);
        let brace_end = memchr(b'}', inner_bytes);

        let (dmg_type, dmg_type_id) = if let (Some(bs), Some(be)) = (brace, brace_end) {
            // Find type name before the brace - scan backwards for a word
            let type_start = inner
                .get(..bs)
                .unwrap_or("")
                .trim_end()
                .rfind(|c: char| c.is_whitespace())
                .map(|p| p + 1)
                .unwrap_or(0);
            let dmg_type = inner.get(type_start..bs).unwrap_or("").trim();
            let dmg_type_id = parse_i64!(inner.get(bs + 1..be).unwrap_or(""));
            if dmg_type.contains('-') {
                (intern(""), 0)
            } else {
                (intern(dmg_type), dmg_type_id)
            }
        } else {
            (intern(""), 0)
        };

        // Parse absorbed amount from nested (X absorbed {id})
        let dmg_absorbed = if let Some(absorbed_pos) = memchr::memmem::find(inner_bytes, b"{836045448945511}") {
            let before_absorbed = inner.get(..absorbed_pos).unwrap_or("");
            if let Some(nested_paren) = before_absorbed.rfind('(') {
                let num_section = before_absorbed.get(nested_paren + 1..).unwrap_or("").trim_start();
                // Extract only the leading digits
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
            dmg_amount,
            is_crit,
            is_reflect,
            dmg_effective,
            dmg_type,
            dmg_type_id,
            defense_type_id,
            dmg_absorbed,
            threat,
            ..Default::default()
        })
    }
    /// Find matching closing paren, handling nested parens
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

        // Find main delimiters
        let paren = memchr(b'(', bytes)?;
        let paren_end = memchr(b')', bytes)?;
        let angle = memchr(b'<', bytes);
        let angle_end = memchr(b'>', bytes);

        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let inner_bytes = inner.as_bytes();

        // Parse threat from <value> - only present if effective heal occurred
        let threat = angle
            .zip(angle_end)
            .and_then(|(s, e)| segment.get(s + 1..e)?.parse::<f32>().ok())
            .unwrap_or_default();

        // Check for crit marker
        let is_crit = memchr(b'*', inner_bytes).is_some();

        // Parse heal amount (first number)
        let amount_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let heal_amount = parse_i32!(inner.get(..amount_end).unwrap_or(""));

        // Parse effective heal after ~, default to heal_amount if not present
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

        // Parse count: number before "charges"
        let inner = segment.get(paren + 1..paren_end).unwrap_or("");
        let count_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
        let charges = parse_i32!(inner.get(..count_end).unwrap_or(""));

        // Parse ability ID
        let ability_id = parse_i64!(segment.get(brace + 1..brace_end).unwrap_or(""));

        Some(Details {
            charges,
            ability_id,
            ..Default::default()
        })
    }
}
