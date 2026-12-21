//! The boss views and the dummy and PvP lists.

use std::borrow::Cow;

use hashbrown::{HashMap, HashSet};

use baras_types::history::{BossNode, DummyRow, PullFilter, PullHistoryOverview, PullRow, PvpMatchRow, TIERS};

use super::filter::pull_matches;
use super::{IndexedLog, PullIndex};
use crate::dsl::AreaType;
use crate::history::catalog::AreaCatalog;
use crate::history::meta::LibraryMeta;
use crate::history::{DUMMY_GROUP, difficulty_parts};

impl PullIndex {
    /// Filter option lists (unfiltered) plus per-boss pull/kill counts under `filter`.
    pub fn overview(&self, filter: &PullFilter, catalog: &AreaCatalog, meta: &LibraryMeta) -> PullHistoryOverview {
        let characters = distinct(self.rows().map(|r| r.character.as_str()));
        let disciplines = distinct(self.rows().filter_map(|r| r.discipline.as_deref()));
        let servers = distinct(self.rows().map(|r| r.server.as_str()).filter(|s| !s.is_empty()));
        let mut versions = distinct(self.rows().map(|r| r.game_version.as_str()).filter(|s| !s.is_empty()));
        versions.reverse();

        // (pulls, kills, area_id, is_operation, is_flashpoint, tier pulls): the id is for definition order below
        let mut counts: HashMap<(&str, &str), (u32, u32, i64, bool, bool, [u32; 3])> = HashMap::new();
        for r in self.filtered(filter, catalog, meta) {
            let e = counts.entry((&r.operation, &r.boss)).or_default();
            e.0 += 1;
            e.1 += u32::from(r.success);
            e.2 = e.2.max(r.area_id);
            e.3 |= r.is_operation;
            e.4 |= r.is_flashpoint;
            let tier = difficulty_parts(&r.difficulty).0;
            if let Some(t) = TIERS.iter().position(|t| *t == tier) {
                e.5[t] += 1;
            }
        }
        // Operation order from the definition; bosses it does not know go last, by name
        let order = |area_id: i64, boss: &str| {
            catalog
                .area(area_id)
                .and_then(|a| a.bosses.iter().position(|b| b.name == boss))
                .unwrap_or(usize::MAX)
        };
        let mut keyed: Vec<(usize, BossNode)> = counts
            .into_iter()
            .map(
                |((operation, boss), (pulls, kills, area_id, is_operation, is_flashpoint, tier_pulls))| {
                    let area = catalog.area(area_id);
                    (
                        order(area_id, boss),
                        BossNode {
                            operation: operation.to_string(),
                            boss: boss.to_string(),
                            pulls,
                            kills,
                            is_operation,
                            is_flashpoint,
                            is_lair: area.is_some_and(|a| a.area_type == AreaType::LairBoss),
                            is_uprising: area.is_some_and(|a| a.area_type == AreaType::Uprising),
                            release: crate::game_data::release_rank(area_id).map(|i| i as u16),
                            operation_name: area.map(|a| a.name.clone()),
                            tier_pulls,
                        },
                    )
                },
            )
            .collect();
        keyed.sort_by(|(oa, a), (ob, b)| (&a.operation, oa, &a.boss).cmp(&(&b.operation, ob, &b.boss)));
        let bosses: Vec<BossNode> = keyed.into_iter().map(|(_, n)| n).collect();
        PullHistoryOverview {
            characters,
            disciplines,
            bosses,
            tags: meta.run_tags(),
            servers,
            versions,
        }
    }

    /// Every pull of one boss under `filter`, newest first, with `path` set
    /// when the log exists.
    pub fn pulls(
        &self,
        operation: &str,
        boss: &str,
        filter: &PullFilter,
        catalog: &AreaCatalog,
        meta: &LibraryMeta,
    ) -> Vec<PullRow> {
        let filter = &*self.resolved(filter);
        let mut out = Vec::new();
        let pull_tags = self.pull_tags(catalog, meta);
        for log in self.logs.values() {
            let mut location = None;
            for r in log
                .rows
                .iter()
                .filter(|r| r.operation == operation && r.boss == boss && pull_matches(r, filter))
            {
                let hidden = meta.is_pull_hidden(&r.filename, r.start_ms);
                if hidden && !filter.show_hidden {
                    continue;
                }
                let tags = tags_of(&pull_tags, r);
                if !filter.tags.is_empty() && !filter.tags.iter().any(|t| tags.contains(t)) {
                    continue;
                }
                // One stat per log
                let mut row = r.clone();
                (row.path, row.archived) = location.get_or_insert_with(|| log.location()).clone();
                row.tags = tags.to_vec();
                row.hidden = hidden;
                out.push(row);
            }
        }
        out.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        out
    }

    /// Run tags per pull, keyed by `(filename, start_ms)`
    fn pull_tags(&self, catalog: &AreaCatalog, meta: &LibraryMeta) -> HashMap<(&str, i64), Vec<String>> {
        let mut out = HashMap::new();
        if meta.run_tags().is_empty() {
            return out;
        }
        for run in self
            .built_runs(catalog, meta)
            .into_iter()
            .filter(|r| !r.summary.tags.is_empty())
        {
            for r in run.rows {
                out.insert((r.filename.as_str(), r.start_ms), run.summary.tags.clone());
            }
        }
        out
    }

    /// Every row passing `filter`, across logs. Run tags are only resolved
    /// when the filter asks for one.
    fn filtered(&self, filter: &PullFilter, catalog: &AreaCatalog, meta: &LibraryMeta) -> Vec<&PullRow> {
        let filter = &*self.resolved(filter);
        let mut out = Vec::new();
        let pull_tags = (!filter.tags.is_empty()).then(|| self.pull_tags(catalog, meta));
        for log in self.logs.values() {
            for r in log
                .rows
                .iter()
                .filter(|r| r.operation != DUMMY_GROUP && pull_matches(r, filter))
            {
                // Hidden pulls stay out of the boss counts too
                if !filter.show_hidden && meta.is_pull_hidden(&r.filename, r.start_ms) {
                    continue;
                }
                if let Some(pull_tags) = &pull_tags
                    && !filter.tags.iter().any(|t| tags_of(pull_tags, r).contains(t))
                {
                    continue;
                }
                out.push(r);
            }
        }
        out
    }

    /// `filter` with an unpicked patch narrowed to the live one, where it asks for that
    pub(super) fn resolved<'a>(&self, filter: &'a PullFilter) -> Cow<'a, PullFilter> {
        if !filter.live_patch || !filter.game_versions.is_empty() {
            return Cow::Borrowed(filter);
        }
        Cow::Owned(PullFilter {
            game_versions: baras_types::history::live_patches(self.rows().map(|r| r.game_version.as_str())),
            ..filter.clone()
        })
    }

    /// Boss pulls across logs; dummy parses have their own view
    pub(super) fn rows(&self) -> impl Iterator<Item = &PullRow> {
        self.logs
            .values()
            .flat_map(|l| l.rows.iter())
            .filter(|r| r.operation != DUMMY_GROUP)
    }

    /// Every training dummy kill, newest first, with `path` set when the
    /// log exists.
    pub fn dummy_parses(&self) -> Vec<DummyRow> {
        self.with_paths(|l| &l.dummy)
    }

    /// Every PvP match and arena round, newest first, with `path` set when
    /// the log exists.
    pub fn pvp_matches(&self) -> Vec<PvpMatchRow> {
        self.with_paths(|l| &l.pvp)
    }

    /// One row type across every log, newest first
    fn with_paths<T: LogRow>(&self, rows: impl Fn(&IndexedLog) -> &[T]) -> Vec<T> {
        let mut out = Vec::new();
        for log in self.logs.values() {
            let rows = rows(log);
            if rows.is_empty() {
                continue;
            }
            let path = log.existing_path();
            out.extend(rows.iter().cloned().map(|mut r| {
                r.set_path(path.clone());
                r
            }));
        }
        out.sort_by(|a, b| b.timestamp().cmp(a.timestamp()));
        out
    }
}

/// A per-log row the index hands out with the log's path filled in
trait LogRow: Clone {
    fn set_path(&mut self, path: Option<String>);
    fn timestamp(&self) -> &str;
}

impl LogRow for DummyRow {
    fn set_path(&mut self, path: Option<String>) {
        self.path = path;
    }
    fn timestamp(&self) -> &str {
        &self.timestamp
    }
}

impl LogRow for PvpMatchRow {
    fn set_path(&mut self, path: Option<String>) {
        self.path = path;
    }
    fn timestamp(&self) -> &str {
        &self.timestamp
    }
}

fn tags_of<'a>(pull_tags: &'a HashMap<(&'a str, i64), Vec<String>>, r: &'a PullRow) -> &'a [String] {
    pull_tags
        .get(&(r.filename.as_str(), r.start_ms))
        .map_or(&[], Vec::as_slice)
}

fn distinct<'a>(it: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = it.collect::<HashSet<_>>().into_iter().map(str::to_string).collect();
    v.sort();
    v
}
