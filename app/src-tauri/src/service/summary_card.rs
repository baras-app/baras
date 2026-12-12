//! Gathers one finished boss pull into a shareable summary card.

use baras_overlay::Role;
use baras_overlay::summary_card::{CardPlayer, Outcome, SummaryCard};

use super::ServiceHandle;

impl ServiceHandle {
    /// The whole fight, whatever time range the Overview has selected.
    /// `percentiles: false` leaves every rating off, for sharing without ranking people.
    pub async fn summary_card(&self, encounter_idx: u32, percentiles: bool) -> Result<SummaryCard, String> {
        // Copy what the card needs so the session lock isn't held over the queries
        let (boss, subtitle, kill, duration_secs, alive, parsely_link) = {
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
            let date = summary
                .start_time
                .as_deref()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                .map(|t| t.with_timezone(&chrono::Local).format("%b %-d, %Y").to_string());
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
            )
        };

        let (european, rated) = {
            let config = self.shared.config.read().await;
            (
                config.european_number_format,
                percentiles && kill && config.parsely_percentiles && !config.hide_percentiles,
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
}
