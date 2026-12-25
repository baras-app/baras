//! Which talents count as taken: manual pick > log evidence > game default.
//! A row without evidence is never read as "not taken": it falls back to the default.

use serde::{Deserialize, Serialize};

use super::{CatalogueState, TalentKind, TalentTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickOrigin {
    Manual,
    Log,
    Default,
    /// Not a choice: every character of the discipline has it
    Granted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedTalent {
    pub id: String,
    pub taken: bool,
    pub origin: PickOrigin,
}

pub fn resolve_tree(tree: &TalentTree, state: &CatalogueState) -> Vec<ResolvedTalent> {
    let d = tree.discipline;
    let mut out: Vec<ResolvedTalent> = tree
        .talents
        .iter()
        .filter(|t| t.kind != TalentKind::Choice)
        .map(|t| ResolvedTalent {
            id: t.id.clone(),
            taken: true,
            origin: PickOrigin::Granted,
        })
        .collect();
    for level in tree.choice_levels() {
        let in_row = |id: &str| tree.row(level).any(|t| t.id == id);
        let (picked, origin) = if let Some(id) = state.pick(d, level).filter(|id| in_row(id)) {
            (Some(id.to_string()), PickOrigin::Manual)
        } else if let Some(ev) = state.evidence(d, level).filter(|ev| in_row(&ev.talent)) {
            (Some(ev.talent.clone()), PickOrigin::Log)
        } else {
            (
                tree.row(level).find(|t| t.default).map(|t| t.id.clone()),
                PickOrigin::Default,
            )
        };
        out.extend(tree.row(level).map(|t| ResolvedTalent {
            id: t.id.clone(),
            taken: picked.as_deref() == Some(t.id.as_str()),
            origin,
        }));
    }
    out
}
