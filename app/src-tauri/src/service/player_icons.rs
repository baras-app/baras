//! A player's class, discipline and icons, as the explorer and overlays show them

use std::collections::HashMap;

use baras_engine::Engine;
use baras_engine::fight::metrics::{COMPANION_ICON, PlayerMetrics};
use baras_engine::fight::summary::FinishedFight;
use baras_overlay::Role;
use baras_types::{Discipline, RaidOverviewRow};

#[derive(Debug, Clone, Default)]
pub(crate) struct PlayerIcons {
    pub discipline: Option<Discipline>,
    pub class_name: Option<String>,
    pub discipline_name: Option<String>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
}

impl PlayerIcons {
    pub fn from_metrics(m: &PlayerMetrics) -> Self {
        Self {
            discipline: m.discipline,
            class_name: m.class_name.clone(),
            discipline_name: m.discipline_name.clone(),
            class_icon: m.class_icon.clone(),
            role_icon: m.role_icon.clone(),
        }
    }

    pub fn from_discipline(d: Discipline) -> Self {
        Self {
            discipline: Some(d),
            class_name: Some(format!("{:?}", d.class())),
            discipline_name: Some(d.name().to_string()),
            class_icon: Some(d.icon_name().to_string()),
            role_icon: Some(d.role().icon_name().to_string()),
        }
    }

    pub fn discipline_icon(&self) -> Option<String> {
        self.discipline.map(|d| d.icon_name().to_string())
    }

    pub fn role(&self) -> Option<Role> {
        self.discipline.map(|d| d.role().into())
    }
}

/// Each player's icons by entity id, for overlay rows
pub(super) fn icons_by_id(metrics: &[PlayerMetrics]) -> HashMap<i64, PlayerIcons> {
    metrics
        .iter()
        .map(|m| (m.entity_id, PlayerIcons::from_metrics(m)))
        .collect()
}

/// The discipline each player had in this encounter, by name
pub(super) fn icons_by_name(summary: &FinishedFight) -> HashMap<String, PlayerIcons> {
    summary
        .players
        .iter()
        .filter(|pm| pm.class_icon.is_some() && pm.role_icon.is_some())
        .map(|pm| (pm.name.clone(), PlayerIcons::from_metrics(pm)))
        .collect()
}

/// Each player's current discipline from the session registry, by name
pub(super) fn live_icons_by_name(engine: &Engine) -> HashMap<String, PlayerIcons> {
    engine
        .known_players()
        .into_iter()
        .filter_map(|p| Some((p.name.to_string(), PlayerIcons::from_discipline(p.discipline?))))
        .collect()
}

pub(super) fn enrich_overview(rows: &mut [RaidOverviewRow], icons: &HashMap<String, PlayerIcons>) {
    for row in rows {
        if let Some(p) = icons.get(&row.name) {
            row.class_name = Some(p.class_name.clone().unwrap_or_default());
            row.discipline_name = Some(p.discipline_name.clone().unwrap_or_default());
            row.discipline_id = p.discipline.map(Discipline::guid);
            row.class_icon = p.class_icon.clone();
            row.role_icon = p.role_icon.clone();
        } else if row.entity_type == "Companion" {
            row.class_icon = Some(COMPANION_ICON.to_string());
        }
    }
}
