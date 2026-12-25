//! Which of Parsely's tables rate a fight. The definitions name them: a slug for the boss, a key for each challenge

use std::collections::HashMap;
use std::sync::Arc;

use baras_engine::Engine;
use baras_engine::dsl::LoadedBoss;
use baras_engine::encounter::PhaseType;
use baras_engine::encounter::summary::{ChallengeSummary, FinishedFight};
use baras_engine::game_data::{Difficulty, Tier, is_live_patch};

use super::RatingsCache;
use crate::state::MutexExt;

/// Operations dummy parses share one table whatever area the dummy stands in
pub(super) const DUMMY_TABLE: &str = "operations-dummy";

/// What a boss's definition says, by boss id
pub(super) type AreaTables = HashMap<String, BossTables>;

pub(super) struct BossTables {
    slug: Option<String>,
    difficulties: Vec<String>,
    /// By challenge id
    challenges: HashMap<String, String>,
}

impl BossTables {
    fn of(boss: &LoadedBoss) -> Self {
        Self {
            slug: boss.parsely_slug.clone(),
            difficulties: boss.difficulties.clone(),
            challenges: boss
                .challenges
                .iter()
                .filter_map(|c| Some((c.id.clone(), c.parsely.clone()?)))
                .collect(),
        }
    }
}

pub(in crate::service) struct FightTables {
    pub boss: Option<String>,
    pub challenges: Vec<RatedChallenge>,
}

pub(in crate::service) struct RatedChallenge {
    pub challenge: ChallengeSummary,
    pub single: String,
    /// Per-occurrence challenges only
    pub total: Option<String>,
}

impl RatedChallenge {
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.single).chain(&self.total)
    }
}

impl FightTables {
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.boss
            .iter()
            .chain(self.challenges.iter().flat_map(RatedChallenge::paths))
    }
}

/// `{slug}/{mode}/{size}`
pub(in crate::service) fn boss_table(slug: &str, difficulty: Difficulty) -> String {
    let mode = match difficulty.tier() {
        Tier::Story => "sm",
        Tier::Veteran => "hm",
        Tier::Master => "mm",
    };
    format!("{slug}/{mode}/{}", difficulty.group_size())
}

/// Parsely rates against the current patch only
pub(super) fn is_live(fight: &FinishedFight) -> bool {
    is_live_patch(&fight.started_at.iso())
}

pub(super) fn rated_challenge(challenge: &ChallengeSummary, key: &str) -> RatedChallenge {
    RatedChallenge {
        challenge: challenge.clone(),
        single: format!("challenge/{key}"),
        total: (!challenge.occurrences.is_empty()).then(|| format!("challenge/{key}-total")),
    }
}

impl RatingsCache {
    pub(in crate::service) fn tables_of(&self, engine: &Engine, fight: &FinishedFight) -> FightTables {
        let area = self.area_tables(engine, fight.area_id);
        let boss = fight.boss_id.as_ref().and_then(|id| area.get(id));
        let difficulty = fight.difficulty_id.and_then(Difficulty::from_difficulty_id);
        let slug = boss.and_then(|b| b.slug.as_deref());
        let boss_path = slug.zip(difficulty).map(|(slug, d)| boss_table(slug, d));
        let is_dummy = fight.kind == PhaseType::DummyParse && fight.dummy_hp.is_some();
        // Parsely rates a challenge on the boss's top tier only
        let top_tier = boss.filter(|b| difficulty.is_some_and(|d| d.is_top_tier_of(&b.difficulties)));
        FightTables {
            boss: boss_path
                .or_else(|| is_dummy.then(|| DUMMY_TABLE.to_string()))
                .filter(|_| is_live(fight)),
            challenges: fight
                .challenges
                .iter()
                .filter_map(|c| Some(rated_challenge(c, top_tier?.challenges.get(&c.id)?)))
                .collect(),
        }
    }

    fn area_tables(&self, engine: &Engine, area_id: i64) -> Arc<AreaTables> {
        let mut areas = self.areas.locked();
        let tables = areas.entry(area_id).or_insert_with(|| {
            let of = |bosses: &[LoadedBoss]| -> AreaTables {
                bosses.iter().map(|b| (b.id.clone(), BossTables::of(b))).collect()
            };
            let tables = match engine.area_bosses(area_id) {
                Some(bosses) => of(bosses),
                None => engine
                    .load_area_definitions(area_id)
                    .map(|area| of(&area.bosses))
                    .unwrap_or_default(),
            };
            Arc::new(tables)
        });
        Arc::clone(tables)
    }

    /// The definitions changed
    pub(crate) fn forget_areas(&self) {
        self.areas.locked().clear();
    }
}
