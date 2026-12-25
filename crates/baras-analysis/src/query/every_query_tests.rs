use baras_engine::Engine;
use baras_engine::log::Log;

use super::*;
use crate::storage::FightRecorder;

const LOG: &str = "\
[20:00:00.000] [@Ann#1|(1.00,2.00,3.00,4.00)|(100/100)] [] [] [Event {836045448945472}: EnterCombat {836045448945489}]
[20:00:01.000] [@Ann#1|(1.00,2.00,3.00,4.00)|(100/100)] [Droid {2}:3|(1.00,2.00,3.00,4.00)|(90/100)] [Shot {4}] [Event {836045448945472}: AbilityActivate {836045448945479}]
[20:00:01.000] [@Ann#1|(1.00,2.00,3.00,4.00)|(100/100)] [Droid {2}:3|(1.00,2.00,3.00,4.00)|(90/100)] [Shot {4}] [ApplyEffect {836045448945477}: Damage {836045448945501}] (10 energy {836045448940874}) <10>
[20:00:02.000] [Droid {2}:3|(1.00,2.00,3.00,4.00)|(90/100)] [@Ann#1|(1.00,2.00,3.00,4.00)|(80/100)] [Zap {5}] [ApplyEffect {836045448945477}: Damage {836045448945501}] (20 energy {836045448940874})
[20:00:03.000] [@Ann#1|(1.00,2.00,3.00,4.00)|(90/100)] [=] [Kolto {6}] [ApplyEffect {836045448945477}: Heal {836045448945500}] (10) <5>
[20:00:04.000] [@Ann#1|(1.00,2.00,3.00,4.00)|(90/100)] [=] [Kolto {6}] [ApplyEffect {836045448945477}: Kolto {7}]
[20:00:05.000] [Droid {2}:3|(1.00,2.00,3.00,4.00)|(90/100)] [@Ann#1|(1.00,2.00,3.00,4.00)|(0/100)] [] [Event {836045448945472}: Death {836045448945493}]
";

/// SQL is text to the compiler: a column that is not there only shows when the query runs, which `FightQuery::sql`
/// answers with a panic in tests
#[tokio::test]
async fn every_query_runs() {
    let mut engine = Engine::new();
    let mut recorder = FightRecorder::new(0, None);
    let log = Log::from_bytes(LOG).on_date("2026-12-24".parse().unwrap());
    for event in log.events().unwrap() {
        let step = engine.push(event.unwrap());
        recorder.record(&engine, &step);
    }
    let context = QueryContext::new();
    let guard = context.register_live_rows(recorder.live()).await.unwrap();
    let q = guard.query();
    let part = TimeRange::new(0.0, 10.0);
    let (ann, group) = (Some("Ann"), ["Player", "Companion"]);

    q.timeline().await.unwrap();
    q.replay().await.unwrap();
    q.threat_report().await.unwrap();
    q.query_source_names().await.unwrap();
    q.query_target_names().await.unwrap();
    q.query_player_casts("Ann", &part).await.unwrap();
    q.query_compare_casts(&part).await.unwrap();
    q.query_player_deaths(true).await.unwrap();
    q.query_death_recap("Ann", 5.0, RecapFight::default()).await.unwrap();
    q.query_killing_blows(&[("Ann", 5.0)], RecapFight::default())
        .await
        .unwrap();

    for range in [None, Some(&part)] {
        let players = q.query_raid_overview(range, None, true).await.unwrap();
        let damage = players.iter().find(|row| row.name == "Ann").map(|row| row.damage_total);
        assert_eq!(damage, Some(10.0));
        q.query_npc_health(range).await.unwrap();
        q.raid_debuffs(range).await.unwrap();
        q.query_crit_shares("Ann", range).await.unwrap();
        q.query_gcd_analysis("Ann", range).await.unwrap();
        q.query_ability_usage("Ann", range).await.unwrap();
        q.query_player_abilities("Ann", range).await.unwrap();
        q.query_rotation("Ann", 4, range).await.unwrap();
        q.defensive_windows("Ann", range, 5.0).await.unwrap();
        q.effect_uptime_by_target("Ann", range, 5.0).await.unwrap();
        q.query_effect_windows(7, ann, range, 5.0, ann).await.unwrap();
        q.query_combat_log_count(ann, ann, Some("shot"), range, None)
            .await
            .unwrap();
        for name in [None, ann] {
            q.query_effect_uptime(name, range, 5.0, ann).await.unwrap();
            q.entity_time_series(1000, name, range).await.unwrap();
            q.query_damage_taken_summary(name, None, &group, range, None)
                .await
                .unwrap();
            for metric in [
                GroupMetric::Damage,
                GroupMetric::BossDamage,
                GroupMetric::Healing,
                GroupMetric::HealingTaken,
                GroupMetric::DamageTaken,
                GroupMetric::Threat,
            ] {
                q.group_over_time(1000, metric, range, name).await.unwrap();
            }
        }
        for sort in [
            CombatLogSortColumn::Time,
            CombatLogSortColumn::Source,
            CombatLogSortColumn::Target,
            CombatLogSortColumn::Type,
            CombatLogSortColumn::Ability,
            CombatLogSortColumn::Effect,
            CombatLogSortColumn::Value,
            CombatLogSortColumn::Absorbed,
            CombatLogSortColumn::Overheal,
            CombatLogSortColumn::Threat,
        ] {
            let (filters, order) = (CombatLogFilters::default(), SortDirection::Asc);
            q.query_combat_log(0, 10, ann, None, None, range, Some(&filters), sort, order)
                .await
                .unwrap();
            q.query_combat_log_find("shot", None, ann, None, range, None, sort, order)
                .await
                .unwrap();
        }
        for tab in [
            DataTab::Damage,
            DataTab::Healing,
            DataTab::DamageTaken,
            DataTab::HealingTaken,
            DataTab::Charts,
        ] {
            q.breakdown_by_entity(tab, range).await.unwrap();
            for bits in 0..16 {
                let mode = BreakdownMode {
                    by_ability: bits & 1 != 0,
                    by_target_type: bits & 2 != 0,
                    by_target_instance: bits & 4 != 0,
                    by_entity: bits & 8 != 0,
                };
                for name in [None, ann] {
                    q.query_breakdown(tab, name, None, range, Some(&group), Some(&mode), None)
                        .await
                        .unwrap();
                }
            }
        }
    }
}
