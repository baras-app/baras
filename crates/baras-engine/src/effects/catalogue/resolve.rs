//! Which talents count as taken: manual pick > log evidence > game default.
//! A row without evidence is never read as "not taken": it falls back to the default.

use baras_types::catalogue::{PickSource, TalentKind};

use super::{CatalogueState, Talent, TalentTree};

pub struct ResolvedTalent<'a> {
    pub talent: &'a Talent,
    pub taken: bool,
    pub origin: PickSource,
}

/// Every talent, in tree order
pub fn resolve_tree<'a>(tree: &'a TalentTree, state: &CatalogueState) -> Vec<ResolvedTalent<'a>> {
    let resolve = |talent: &'a Talent| {
        let (d, level) = (tree.discipline, talent.level);
        let in_row = |id: &&str| tree.row(level).any(|t| t.id == **id);
        let (taken, origin) = if talent.kind != TalentKind::Choice {
            (true, PickSource::Granted)
        } else if let Some(id) = state.pick(d, level).filter(in_row) {
            (id == talent.id, PickSource::Manual)
        } else if let Some(id) = state.evidence(d, level).map(|e| e.talent.as_str()).filter(in_row) {
            (id == talent.id, PickSource::Log)
        } else {
            (talent.default, PickSource::Default)
        };
        ResolvedTalent { talent, taken, origin }
    };
    tree.talents.iter().map(resolve).collect()
}
