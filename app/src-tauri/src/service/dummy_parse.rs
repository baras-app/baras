//! Training dummy parse summary for the Data Explorer.

use baras_types::DummyParse;

use super::ServiceHandle;

impl ServiceHandle {
    /// One player's numbers on a finished dummy parse, its GCD delays and,
    /// for a kill, its Parsely percentiles.
    pub async fn dummy_parse(&self, encounter_idx: u32, source_name: String) -> Result<DummyParse, String> {
        // Copy what the lookup needs so the session lock isn't held over a query or fetch
        let (mut parse, discipline, rating_path) = {
            let session_guard = self.shared.session.read().await;
            let session = session_guard.as_ref().ok_or("No active session")?.read().await;
            let summaries = session
                .session_cache
                .as_ref()
                .ok_or("No session cache")?
                .encounter_history
                .summaries();
            let summary = summaries
                .iter()
                .find(|s| s.encounter_id == encounter_idx as u64)
                .ok_or("Encounter not found")?;
            let player = summary
                .player_metrics
                .iter()
                .find(|p| p.name == source_name)
                .ok_or("Player not in encounter")?;
            let killed = summary.success && !summary.partial;
            (
                DummyParse {
                    dps: player.dps,
                    apm: player.apm,
                    duration_secs: summary.duration_ms as f32 / 1000.0,
                    killed,
                    ..Default::default()
                },
                player.discipline,
                summary.parsely_rating.clone().filter(|_| killed),
            )
        };

        {
            let ctx = self.register_encounter(Some(encounter_idx)).await?;
            let query = ctx.query();
            (parse.crit_pct, parse.crit_damage_pct) = query.query_crit_shares(&source_name).await?;
            parse.gcd = query.query_gcd_analysis(&source_name).await?;
        }

        if let Some((path, discipline)) = rating_path.zip(discipline) {
            parse.percentiles = self.dummy_percentiles(&path, discipline, &parse).await;
        }
        Ok(parse)
    }

    /// The parse as a shareable card. `percentiles: false` leaves every rating off.
    pub async fn dummy_card(
        &self,
        encounter_idx: u32,
        source_name: String,
        percentiles: bool,
    ) -> Result<baras_overlay::summary_card::DummyCard, String> {
        let (icon, item_rating, subtitle, parsely_link) = {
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
            let player = summary
                .player_metrics
                .iter()
                .find(|p| p.name == source_name)
                .ok_or("Player not in encounter")?;
            let european = self.shared.config.read().await.european_number_format;
            let dummy = summary
                .dummy_hp
                .filter(|hp| *hp > 0)
                .map(|hp| format!("{} Dummy", baras_types::formatting::format_compact(hp, european)));
            let date = summary.start_time.as_deref().and_then(super::summary_card::card_date);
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
                summary.parsely_link.clone(),
            )
        };
        let (european, rated, show_rating) = {
            let config = self.shared.config.read().await;
            (
                config.european_number_format,
                percentiles && config.parsely_percentiles && !config.hide_percentiles,
                config.display.show_item_rating,
            )
        };
        let parse = self.dummy_parse(encounter_idx, source_name.clone()).await?;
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
