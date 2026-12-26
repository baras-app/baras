//! English names shown beside ability and effect IDs. Never saved: a name in a definition breaks German and French logs

use std::collections::HashMap;

use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::api;

/// None = has no name
static NAMES: GlobalSignal<HashMap<u64, Option<String>>> = Signal::global(HashMap::new);
static WANTED: GlobalSignal<Vec<u64>> = Signal::global(Vec::new);

/// Loads what `with_name` shows for these selectors. Names among them are skipped
pub fn use_id_names(shown: impl Iterator<Item = String>) {
    let ids: Vec<u64> = shown.filter_map(|s| s.parse().ok()).collect();
    use_effect(use_reactive!(|ids| {
        let missing: Vec<u64> = ids.into_iter().filter(|id| !NAMES.peek().contains_key(id)).collect();
        if missing.is_empty() {
            return;
        }
        WANTED.write().extend(missing);
        // An editor opens many lists at once: the first task asks for all of them
        spawn_forever(async {
            let ids = std::mem::take(&mut *WANTED.write());
            if ids.is_empty() {
                return;
            }
            let found = api::get_ability_names(&ids).await;
            let mut names = NAMES.write();
            names.extend(ids.into_iter().map(|id| (id, None)));
            names.extend(found.into_iter().map(|(id, name)| (id, Some(name))));
        });
    }));
}

pub fn with_name(shown: String) -> String {
    let name = shown
        .parse()
        .ok()
        .and_then(|id: u64| NAMES.read().get(&id).cloned().flatten());
    match name {
        Some(name) => format!("{name} ({shown})"),
        None => shown,
    }
}
