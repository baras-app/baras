//! Gathers one finished boss pull into a shareable summary card.

use std::collections::HashMap;

use baras_overlay::Role;
use baras_overlay::summary_card::{
    BossResult, CardPlayer, ChallengeCard, ChallengePlayer, Outcome, RunCard, RunCardBoss, RunCardPlayer, SummaryCard,
};

use super::ServiceHandle;
use crate::state::MutexExt;

/// Card date from a stored start time (`%Y-%m-%dT%H:%M:%S`, already local).
pub(super) fn card_date(iso: &str) -> Option<String> {
    chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|t| t.format("%b %-d, %Y").to_string())
}

/// Each player's rating logged at the pull's start, by name
fn item_ratings(players: &[baras_core::PlayerMetrics]) -> HashMap<String, u16> {
    players
        .iter()
        .filter_map(|p| Some((p.name.clone(), p.item_rating?)))
        .collect()
}

impl ServiceHandle {
    /// One run from Raid Summaries, boss by boss.
    pub async fn run_card(&self, filename: String, start_ms: i64) -> Result<RunCard, String> {
        let detail = self.operation_run(filename, start_ms).await.ok_or("Run not found")?;
        let (european, show_rating) = {
            let config = self.shared.config.read().await;
            (config.european_number_format, config.display.show_item_rating)
        };
        let run = detail.run;
        // The first pull's own upload, else the whole log's
        let parsely_link = self
            .shared
            .library_meta
            .locked()
            .parsely_link_for(&run.filename, run.start_ms)
            .map(str::to_string);
        let date = card_date(&run.started);
        let subtitle = [Some(run.difficulty.clone()), date]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let plural = |n: u32, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let footer = format!(
            "{} · {} · Boss Combat {}",
            plural(run.pulls, "pull", "pulls"),
            plural(run.deaths, "death", "deaths"),
            baras_types::formatting::format_duration(run.pull_secs),
        );
        // Anyone who was in a boss pull, with every discipline they played
        let players: Vec<RunCardPlayer> = detail
            .players
            .into_iter()
            .filter(|p| p.pulls > 0)
            .map(|p| RunCardPlayer {
                name: p.name,
                specs: p.specs.into_iter().map(|s| (s.role_icon, s.discipline_icon)).collect(),
                item_rating: p.item_rating.filter(|_| show_rating),
            })
            .collect();
        let rated: Vec<u32> = players.iter().filter_map(|p| p.item_rating).map(u32::from).collect();
        let avg_item_rating =
            (!rated.is_empty()).then(|| (rated.iter().sum::<u32>() as f32 / rated.len() as f32).round() as u16);
        let bosses = detail
            .bosses
            .into_iter()
            .map(|b| RunCardBoss {
                result: if b.killed {
                    BossResult::Kill(b.kill_secs)
                } else if b.skipped {
                    BossResult::Skipped
                } else {
                    BossResult::Wipe(b.best_hp_pct)
                },
                name: b.name,
                pulls: b.pulls,
                deaths: b.deaths,
            })
            .collect();
        Ok(RunCard {
            operation: run.operation,
            subtitle,
            cleared: run.cleared,
            kills: run.kills,
            bosses_total: run.bosses_total,
            elapsed_secs: run.timer.elapsed_secs,
            bosses,
            players,
            avg_item_rating,
            footer,
            european,
            parsely_link,
        })
    }

    /// The whole fight, whatever time range the Overview has selected.
    /// `percentiles: false` leaves every rating off, for sharing without ranking people.
    pub async fn summary_card(&self, encounter_idx: u32, percentiles: bool) -> Result<SummaryCard, String> {
        // Copy what the card needs so the session lock isn't held over the queries
        let (boss, subtitle, kill, duration_secs, alive, parsely_link, item_ratings) = {
            let session_guard = self.shared.session.read().await;
            let session = session_guard.as_ref().ok_or("No active session")?.read().await;
            let summary = session
                .session_cache
                .as_ref()
                .and_then(|c| {
                    c.encounter_history
                        .summaries()
                        .iter()
                        .find(|s| s.encounter_id == encounter_idx as u64)
                })
                .ok_or("Encounter not found")?;
            let boss = summary.boss_name.clone().ok_or("Not a boss encounter")?;
            if summary.partial {
                return Err("Encounter still in progress".to_string());
            }
            let date = summary.start_time.as_deref().and_then(card_date);
            let subtitle = [Some(summary.area_name.clone()), summary.difficulty.clone(), date]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let alive: Vec<(String, f32)> = summary
                .progress
                .iter()
                .flat_map(|p| &p.bosses)
                .filter(|b| !b.dead)
                .map(|b| (b.name.clone(), b.lowest_pct))
                .collect();
            (
                boss,
                subtitle,
                summary.success,
                summary.duration_seconds,
                alive,
                summary.parsely_link.clone(),
                item_ratings(&summary.player_metrics),
            )
        };

        let (european, rated, show_rating) = {
            let config = self.shared.config.read().await;
            (
                config.european_number_format,
                percentiles && kill && config.parsely_percentiles && !config.hide_percentiles,
                config.display.show_item_rating,
            )
        };
        let rows = self
            .query_raid_overview(Some(encounter_idx), None, Some(duration_secs as f32))
            .await?;
        let (ratings, ttk_pct) = if rated {
            (
                self.parsely_percentiles(encounter_idx, false).await.unwrap_or_default(),
                self.parsely_ttk_rating(encounter_idx).await.map_or(0, |r| r.pct),
            )
        } else {
            Default::default()
        };

        let players = rows
            .into_iter()
            .filter(|row| row.entity_type == "Player")
            .map(|row| {
                let pct = ratings.players.get(&row.name).copied().unwrap_or_default();
                CardPlayer {
                    discipline: row.discipline_name.unwrap_or_default(),
                    icon: row.class_icon,
                    item_rating: item_ratings.get(&row.name).copied().filter(|_| show_rating),
                    role: match row.role_icon.as_deref() {
                        Some("icon_tank.png") => Role::Tank,
                        Some("icon_heal.png") => Role::Healer,
                        _ => Role::Damage,
                    },
                    dps: row.dps,
                    boss_dps: row.boss_dps,
                    ehps: row.ehps,
                    dtps: row.dtps,
                    dps_pct: pct.dps,
                    boss_dps_pct: pct.boss_dps,
                    ehps_pct: pct.ehps,
                    dtps_pct: pct.dtps,
                    name: row.name,
                }
            })
            .collect();

        Ok(SummaryCard {
            boss,
            subtitle,
            outcome: if kill { Outcome::Kill } else { Outcome::Wipe(alive) },
            duration_secs,
            ttk_pct,
            players,
            european,
            parsely_link,
        })
    }

    /// The log owner's name, for the personal card.
    pub async fn local_player_name(&self) -> Result<String, String> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?.read().await;
        session
            .session_cache
            .as_ref()
            .filter(|cache| cache.player_initialized)
            .map(|cache| baras_core::context::resolve(cache.player.name).to_string())
            .ok_or_else(|| "Local player unknown".to_string())
    }

    /// One challenge of a pull: its total, or one window of a per-occurrence challenge.
    pub async fn challenge_card(
        &self,
        encounter_idx: u32,
        challenge: usize,
        occurrence: Option<usize>,
    ) -> Result<ChallengeCard, String> {
        let (mut card, duration_secs, challenge_name, item_ratings) = {
            let session_guard = self.shared.session.read().await;
            let session = session_guard.as_ref().ok_or("No active session")?.read().await;
            let summary = session
                .session_cache
                .as_ref()
                .and_then(|c| {
                    c.encounter_history
                        .summaries()
                        .iter()
                        .find(|s| s.encounter_id == encounter_idx as u64)
                })
                .ok_or("Encounter not found")?;
            let c = summary.challenges.get(challenge).ok_or("Challenge not found")?;
            let windows = c.occurrences.len();
            let (name, total, per_second, window_secs, by_player) = match occurrence {
                Some(i) => {
                    let o = c.occurrences.get(i).ok_or("Challenge window not found")?;
                    let name = format!("{} ({} of {windows})", c.name, i + 1);
                    (name, o.total_value, o.per_second, o.duration_secs, &o.by_player)
                }
                None => (
                    c.name.clone(),
                    c.total_value,
                    c.per_second,
                    c.duration_secs,
                    &c.by_player,
                ),
            };
            let time = baras_types::formatting::format_duration(summary.duration_seconds);
            let date = summary.start_time.as_deref().and_then(card_date);
            let ended = if summary.success {
                format!("Kill {time}")
            } else {
                format!("Wipe {time}")
            };
            let join = |parts: [Option<String>; 2]| {
                parts
                    .into_iter()
                    .flatten()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            let columns = c.columns.as_str();
            let card = ChallengeCard {
                name,
                context: join([
                    summary.boss_name.clone().or_else(|| Some(summary.display_name.clone())),
                    summary.difficulty.clone(),
                ]),
                footer: join([date, Some(ended)]),
                parsely_link: summary.parsely_link.clone(),
                total,
                per_second,
                duration_secs: window_secs,
                show_total: matches!(columns, "TotalPercent" | "TotalPerSecond" | "TotalOnly"),
                show_per_second: matches!(columns, "PerSecondPercent" | "TotalPerSecond" | "PerSecondOnly"),
                show_percent: matches!(columns, "TotalPercent" | "PerSecondPercent" | "PercentOnly"),
                color: c.color.map(|[r, g, b, _]| [r, g, b]),
                players: by_player
                    .iter()
                    .map(|p| ChallengePlayer {
                        name: p.name.clone(),
                        icon: None,
                        item_rating: None,
                        value: p.value,
                        per_second: p.per_second,
                        percent: p.percent,
                        pct: 0,
                    })
                    .collect(),
                european: false,
            };
            let ratings = item_ratings(&summary.player_metrics);
            (card, summary.duration_seconds, c.name.clone(), ratings)
        };

        let show_rating = {
            let config = self.shared.config.read().await;
            card.european = config.european_number_format;
            config.display.show_item_rating
        };
        // Parsely percentiles of this window, or of the total
        let ratings = self
            .parsely_percentiles(encounter_idx, false)
            .await
            .and_then(|r| r.challenges.get(&challenge_name).cloned())
            .and_then(|r| match occurrence {
                Some(i) => r.windows.into_iter().nth(i),
                None => Some(r.total),
            })
            .unwrap_or_default();
        for player in &mut card.players {
            player.pct = ratings.get(&player.name).map_or(0, |r| r.pct);
            player.item_rating = item_ratings.get(&player.name).copied().filter(|_| show_rating);
        }
        // Icons come from the same per-player discipline lookup the Overview uses
        let rows = self
            .query_raid_overview(Some(encounter_idx), None, Some(duration_secs as f32))
            .await
            .unwrap_or_default();
        for player in &mut card.players {
            player.icon = rows
                .iter()
                .find(|r| r.name == player.name)
                .and_then(|r| r.class_icon.clone());
        }
        Ok(card)
    }
}
