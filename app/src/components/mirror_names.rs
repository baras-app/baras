use std::borrow::Cow;
use std::collections::HashMap;

use dioxus::prelude::*;

use crate::api;
use crate::types::{AbilityNaming, MirrorAbility};
use baras_types::base_ability_id;

pub static ABILITY_NAMING: GlobalSignal<AbilityNaming> = Signal::global(AbilityNaming::default);
static MIRROR_MAP: GlobalSignal<HashMap<i64, MirrorAbility>> = Signal::global(HashMap::new);
static LOAD_STARTED: GlobalSignal<bool> = Signal::global(|| false);

/// Safe to call from any component body
pub fn ensure_loaded() {
    if *LOAD_STARTED.peek() {
        return;
    }
    *LOAD_STARTED.write() = true;
    spawn(async move {
        let map = api::get_mirror_abilities()
            .await
            .into_iter()
            .map(|m| (m.id, m))
            .collect();
        *MIRROR_MAP.write() = map;
    });
}

/// An unlisted ID is taken as a variant of the ability it belongs to
fn swap_for(id: i64) -> Option<MirrorAbility> {
    let want_imperial = match *ABILITY_NAMING.read() {
        AbilityNaming::AsLogged => return None,
        AbilityNaming::Republic => false,
        AbilityNaming::Imperial => true,
    };
    let map = MIRROR_MAP.read();
    map.get(&id)
        .or_else(|| map.get(&base_ability_id(id)))
        .filter(|m| m.is_imperial != want_imperial)
        .cloned()
}

/// The Imperial base ability for both halves of a mirror pair, so a Sage's and a Sorcerer's presses line up
pub fn pair_id(id: i64) -> i64 {
    let map = MIRROR_MAP.read();
    let base = if map.contains_key(&id) { id } else { base_ability_id(id) };
    map.get(&base)
        .map_or(id, |m| if m.is_imperial { base } else { m.mirror_id })
}

/// The ability or effect as that faction has it
pub fn on_side(id: u64, is_republic: bool) -> u64 {
    MIRROR_MAP
        .read()
        .get(&(id as i64))
        .filter(|m| m.is_imperial == is_republic)
        .map_or(id, |m| m.mirror_id as u64)
}

pub fn display_id(id: i64) -> i64 {
    swap_for(id).map_or(id, |m| m.mirror_id)
}

pub fn display_name(id: i64, name: &str) -> Cow<'_, str> {
    swap_for(id).map_or(Cow::Borrowed(name), |m| Cow::Owned(m.mirror_name))
}
