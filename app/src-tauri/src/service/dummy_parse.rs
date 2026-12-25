use baras_types::{DummyParse, TimeRange};

use super::ServiceHandle;

impl ServiceHandle {
    /// Percentiles for a whole-fight kill only; `range` narrows every stat to that window.
    pub async fn dummy_parse(
        &self,
        fight_id: u32,
        source_name: String,
        range: Option<TimeRange>,
    ) -> Result<DummyParse, String> {
        // Copy what the lookup needs so the session lock isn't held over a query or fetch
        let (mut parse, discipline, rating_path) = self
            .shared
            .read_session(|session| -> Result<_, String> {
                let summary = session.finished_fight(fight_id.into()).ok_or("Encounter not found")?;
                let player = summary
                    .players
                    .iter()
                    .find(|p| p.name == source_name)
                    .ok_or("Player not in encounter")?;
                let killed = summary.success && !summary.partial;
                Ok((
                    DummyParse {
                        dps: player.dps,
                        apm: player.apm,
                        duration_secs: summary.duration_ms as f32 / 1000.0,
                        killed,
                        ..Default::default()
                    },
                    player.discipline,
                    (killed && range.is_none())
                        .then(|| self.shared.parsely_ratings.tables_of(session, summary).boss)
                        .flatten(),
                ))
            })
            .await
            .ok_or("No active session")??;

        {
            let ctx = self.register_encounter(Some(fight_id)).await?;
            let query = ctx.query();
            (parse.crit_pct, parse.crit_damage_pct) = query
                .query_crit_shares(&source_name, range.as_ref())
                .await
                .map_err(|e| e.to_string())?;
            parse.gcd = query
                .query_gcd_analysis(&source_name, range.as_ref())
                .await
                .map_err(|e| e.to_string())?;
        }

        if let Some(tr) = range {
            let duration = tr.end - tr.start;
            let rows = self
                .query_raid_overview(Some(fight_id), Some(tr), Some(duration))
                .await?;
            let row = rows.iter().find(|r| r.name == source_name);
            parse.dps = row.map_or(0, |r| r.dps.round() as i64);
            parse.apm = row.map_or(0.0, |r| r.apm as f32);
            parse.duration_secs = duration;
        }

        if let Some((path, discipline)) = rating_path.zip(discipline) {
            parse.percentiles = self.dummy_percentiles(&path, discipline, &parse).await;
        }
        Ok(parse)
    }

    /// `percentiles: false` leaves every rating off.
    pub async fn dummy_card(
        &self,
        fight_id: u32,
        source_name: String,
        percentiles: bool,
    ) -> Result<baras_overlay::summary_card::DummyCard, String> {
        let (icon, item_rating, subtitle, parsely_link) = {
            let session_guard = self.shared.session.read().await;
            let session = session_guard.as_ref().ok_or("No active session")?.read().await;
            let summary = session.finished_fight(fight_id.into()).ok_or("Encounter not found")?;
            let player = summary
                .players
                .iter()
                .find(|p| p.name == source_name)
                .ok_or("Player not in encounter")?;
            let european = self.shared.config.read().await.european_number_format;
            let dummy = summary
                .dummy_hp
                .filter(|hp| *hp > 0)
                .map(|hp| format!("{} Dummy", baras_types::formatting::format_compact(hp, european)));
            let date = Some(super::summary_card::card_date(summary.started_at));
            let subtitle = [player.discipline_name.clone(), dummy, date]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let item_rating = player.item_rating;
            (
                player.class_icon.clone(),
                item_rating,
                subtitle,
                self.shared.parsely_link(&session, summary),
            )
        };
        let (european, rated, show_rating) = {
            let config = self.shared.config.read().await;
            (
                config.european_number_format,
                percentiles && config.parsely_percentiles,
                config.display.show_item_rating,
            )
        };
        let parse = self.dummy_parse(fight_id, source_name.clone(), None).await?;
        let pct = parse.percentiles.filter(|_| rated).unwrap_or_default();
        Ok(baras_overlay::summary_card::DummyCard {
            player: source_name,
            icon,
            item_rating: item_rating.filter(|_| show_rating),
            subtitle,
            killed: parse.killed,
            duration_secs: parse.duration_secs as i64,
            dps: parse.dps,
            apm: parse.apm,
            crit_pct: parse.crit_pct,
            crit_damage_pct: parse.crit_damage_pct,
            ttk_pct: pct.ttk,
            dps_pct: pct.dps,
            apm_pct: pct.apm,
            crit_pct_rating: pct.crit,
            crit_damage_rating: pct.crit_damage,
            european,
            parsely_link,
        })
    }
}
