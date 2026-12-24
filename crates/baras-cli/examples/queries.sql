-- Example queries on one fight of `baras-cli parse`, written for DuckDB (https://duckdb.org).
-- docs/format.md explains every column and the traps these queries step around.
--
--   duckdb < crates/baras-cli/examples/queries.sql
--
-- Point the view at the parquet_file of a fight in summary.json.

CREATE OR REPLACE VIEW fight AS SELECT * FROM read_parquet('out/0016.parquet');


-- ═══════════════════════════════════════════════════════════════════════════
-- 1. Damage per player
-- ═══════════════════════════════════════════════════════════════════════════
-- Same totals as damage, damage_effective and damage_boss in summary.json.

WITH span AS (
    SELECT MAX(combat_time_secs) AS secs FROM fight
)
SELECT
    source_name AS player,
    SUM(dmg_amount) AS damage,
    SUM(dmg_effective) AS damage_effective,
    COALESCE(SUM(dmg_amount) FILTER (WHERE target_is_boss), 0) AS damage_boss,
    ROUND(SUM(dmg_amount) / ANY_VALUE(secs)) AS dps,
    ROUND(100.0 * COUNT(*) FILTER (WHERE is_crit) / COUNT(*), 1) AS crit_pct
FROM fight
CROSS JOIN span
WHERE dmg_amount > 0
  AND source_id <> target_id
  AND source_entity_type = 'Player'
  AND combat_time_secs IS NOT NULL
GROUP BY source_id, source_name
ORDER BY damage DESC;


-- ═══════════════════════════════════════════════════════════════════════════
-- 2. Healing per player, with shields
-- ═══════════════════════════════════════════════════════════════════════════
-- A shield never shows up as a heal: what it absorbed is on the damage row, credited to its caster.
-- healing and healing_effective include it, as in summary.json.

WITH span AS (
    SELECT MAX(combat_time_secs) AS secs FROM fight
),
heals AS (
    SELECT source_id, SUM(heal_amount) AS amount, SUM(heal_effective) AS effective
    FROM fight
    WHERE heal_amount > 0 AND combat_time_secs IS NOT NULL
    GROUP BY source_id
),
credits AS (
    SELECT UNNEST(shield_credits) AS credit
    FROM fight
    WHERE combat_time_secs IS NOT NULL
),
shields AS (
    SELECT credit.source_id AS source_id, SUM(credit.amount) AS amount
    FROM credits
    GROUP BY 1
),
players AS (
    SELECT DISTINCT source_id, source_name FROM fight WHERE source_entity_type = 'Player'
)
SELECT
    p.source_name AS player,
    COALESCE(h.amount, 0) + COALESCE(s.amount, 0) AS healing,
    COALESCE(h.effective, 0) + COALESCE(s.amount, 0) AS healing_effective,
    COALESCE(s.amount, 0) AS shielding,
    ROUND((COALESCE(h.effective, 0) + COALESCE(s.amount, 0)) / secs) AS effective_hps
FROM players p
CROSS JOIN span
LEFT JOIN heals h USING (source_id)
LEFT JOIN shields s USING (source_id)
WHERE h.amount > 0 OR s.amount > 0
ORDER BY healing_effective DESC;


-- ═══════════════════════════════════════════════════════════════════════════
-- 3. Death recap: the last 15 seconds before each player death
-- ═══════════════════════════════════════════════════════════════════════════
-- The killing hit is often logged after the death, so the window runs 3 seconds past it.
-- A fall has the player as its source, no target and its amount in resource_amount.

WITH deaths AS (
    SELECT target_id AS player_id, target_name AS player, combat_time_secs AS died_at, line_number AS death_line
    FROM fight
    WHERE effect_id = 836045448945493
      AND target_entity_type = 'Player'
      AND combat_time_secs IS NOT NULL
),
taken AS (
    SELECT
        CASE WHEN effect_id = 836045448945484 THEN source_id ELSE target_id END AS player_id,
        combat_time_secs,
        line_number,
        CASE effect_id
            WHEN 836045448945501 THEN 'damage'
            WHEN 836045448945500 THEN 'heal'
            WHEN 836045448945484 THEN 'fall'
            ELSE 'death'
        END AS kind,
        CASE WHEN effect_id = 836045448945484 THEN '' ELSE source_name END AS source,
        ability_name AS ability,
        CASE effect_id
            WHEN 836045448945501 THEN dmg_effective
            WHEN 836045448945500 THEN heal_effective
            WHEN 836045448945484 THEN CAST(resource_amount AS INTEGER)
        END AS amount,
        dmg_absorbed AS absorbed,
        CASE WHEN effect_id = 836045448945484 THEN source_hp ELSE target_hp END AS hp,
        CASE WHEN effect_id = 836045448945484 THEN source_max_hp ELSE target_max_hp END AS max_hp
    FROM fight
    WHERE effect_id IN (836045448945501, 836045448945500, 836045448945484, 836045448945493)
      AND combat_time_secs IS NOT NULL
)
SELECT
    d.player,
    ROUND(d.died_at, 1) AS died_at,
    ROUND(t.combat_time_secs - d.died_at, 2) AS secs_from_death,
    t.kind,
    t.source,
    t.ability,
    t.amount,
    t.absorbed,
    t.hp,
    t.max_hp
FROM deaths d
JOIN taken t
  ON t.player_id = d.player_id
 AND t.combat_time_secs BETWEEN d.died_at - 15 AND d.died_at + 3
ORDER BY d.death_line, t.line_number;


-- ═══════════════════════════════════════════════════════════════════════════
-- 4. Ability breakdown for every player
-- ═══════════════════════════════════════════════════════════════════════════
-- Attacks that did not land have amount 0 and an avoidance id in defense_type_id: count them apart from the hits.

SELECT
    source_name AS player,
    ability_name AS ability,
    ability_id,
    SUM(dmg_amount) AS damage,
    COUNT(*) FILTER (WHERE dmg_amount > 0) AS hits,
    COUNT(*) FILTER (WHERE dmg_amount = 0) AS avoided,
    ROUND(100.0 * COUNT(*) FILTER (WHERE is_crit AND dmg_amount > 0)
        / NULLIF(COUNT(*) FILTER (WHERE dmg_amount > 0), 0), 1) AS crit_pct,
    MAX(dmg_amount) AS biggest_hit,
    ROUND(100.0 * SUM(dmg_amount) / NULLIF(SUM(SUM(dmg_amount)) OVER (PARTITION BY source_id), 0), 1) AS share_pct
FROM fight
WHERE effect_id = 836045448945501
  AND source_id <> target_id
  AND source_entity_type = 'Player'
  AND combat_time_secs IS NOT NULL
  AND (
      dmg_amount > 0
      OR defense_type_id IN (
          836045448945502, -- miss
          836045448945503, -- parry
          836045448945505, -- dodge
          836045448945507, -- resist
          836045448945508  -- deflect
      )
  )
GROUP BY source_id, source_name, ability_id, ability_name
ORDER BY player, damage DESC;
