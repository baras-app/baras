//! Bundled effect files must not count an alacrity buff themselves: the engine counts those once,
//! when a bar starts.

use std::path::Path;

use super::DefinitionSet;
use crate::game_data::ALACRITY_BUFFS;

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
