//! Bundled effect files must parse (the app's loader drops an unparsable file silently) and
//! must not share effect ids across files (the loader keeps the first one).

use std::collections::HashMap;
use std::path::Path;

use super::{DefinitionConfig, DefinitionSet};
use crate::game_data::ALACRITY_BUFFS;

#[test]
fn bundled_effect_files_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects");
    let mut seen: HashMap<String, String> = HashMap::new();
    for entry in std::fs::read_dir(&dir).expect("definitions/effects exists") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        let config: DefinitionConfig = toml::from_str(&text).unwrap_or_else(|e| panic!("{name} does not parse: {e}"));
        for def in config.effects {
            if let Some(other) = seen.insert(def.id.clone(), name.clone())
                && other != name
            {
                panic!("effect id {} is in both {other} and {name}", def.id);
            }
        }
    }
}

/// The engine counts these already, once, when a bar starts
#[test]
fn no_bundled_effect_counts_an_alacrity_buff_itself() {
    // Critical Stims takes 66% off Backstab while the stim is up, beside its alacrity
    const REAL_REDUCTIONS: [&str; 1] = ["backstab_cd"];
    let mut set = DefinitionSet::new();
    set.add_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/effects"));
    let is_alacrity = |s: &&baras_types::EffectSelector| matches!(s, baras_types::EffectSelector::Id(id) if ALACRITY_BUFFS.contains_key(&(*id as i64)));
    for def in set.iter().filter(|def| !REAL_REDUCTIONS.contains(&def.id.as_str())) {
        for modifier in def.modifiers.iter().filter(|m| m.adjust_duration_secs != 0.0) {
            let asked = modifier.conditions.iter().flat_map(|c| c.effect_selectors());
            assert_eq!(asked.filter(is_alacrity).count(), 0, "{}", def.id);
        }
    }
}
