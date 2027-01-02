---
name: baras-cli
description: "Use for combat-log analysis: engine + parquet, not scripts."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
platforms: [linux]
metadata:
  hermes:
    tags: [baras, swtor, combat-log, parquet, analysis]
---

# baras-cli — parsed data from the baras engine as a single source of truth

The engine already computes pulls, kills and wipes, phases, counters, challenge windows and timers that match exactly with the logic in the running app. A script that re-derives logic already modeled in the engine is wasteful and error-prone. The engine is the single source of truth.
Use its JSON summaries for game logic and its per-pull parquet for event slicing.

## When to Use

- A question needs numbers or facts from a combat log: pulls, kills/wipes, phases, challenge windows, per-player or per-target damage/healing, durations, timer behavior, Parsely comparisons.
- Evaluation of encounter timers or effects processed over a pull
- Before writing anything that reads raw log lines.
- A bug report or issue includes a log and needs reproducing.

## What is allowed where

| Task                                                                                    | Tool                                                                   |
| --------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Find a string or ID, which logs hold a boss, literal counts                             | `search_files` on the logs                                             |
| Parsing-level problem: unparsed line, changed log format, undetected event              | raw lines — the only reason to touch them                              |
| Timers: what a bar did, when it fired, scoring                                          | the real replay (`xtask replay-check`)                                 |
| Game logic: pulls, kills/wipes, phases, counters, challenge windows, per-player numbers | the engine — parse-worker JSON summaries                               |
| Structured event slicing: per-target splits, ability breakdowns, in-pull timelines      | SQL/Python on the worker's parquet                                     |

**Never write a script that parses raw lines and rebuilds combat windows, deaths, phases, targets, mitigation or timers.** If the engine + parquet can't answer, see the last section.

## 1. Parse a log

Easy path (debug build, working-tree definitions, writes summaries + parquet under `target/cli/`):

```bash
just cli-parse test-log-files/<log>          # → target/cli/<name>/
```

Direct (release worker; what bulk/soak runs should use):

```bash
cargo build --release -p baras-parse-worker
S=$BH_AGENT_WORKSPACE/scratch/parse-$(date +%s); mkdir -p $S/cfg
BARAS_CONFIG_DIR=$S/cfg ./target/release/baras-parse-worker <log> s1 $S/out definitions/encounters > $S/out.json
```

- Empty `BARAS_CONFIG_DIR` keeps the user's `~/.config/baras` custom definitions out; drop it only when the user's own config is the question.
- `--summary-only` skips the parquet when only summaries are needed (faster).
- Fresh scratch subdir per run under `$BH_AGENT_WORKSPACE/scratch/` — never `rm` the user's files.
- TOML edits need no rebuild; Rust changes do.

## 2. Summaries: the engine's answer

`out.json` → `.encounters[]`, one `FinishedFight` per pull (`crates/baras-engine/src/fight/summary.rs`): `fight_id`, `name`, `success`, `difficulty`, `duration_ms`,
`players` (damage, healing, DPS, HPS, APM), `challenges` (`ChallengeSummary`: `duration_secs`, `total_value`, `per_second`, `by_player`, `occurrences`, `parsely`), `npc_names`.

```bash
jq -c '.encounters[] | select(.challenges|length>0) | {id:.fight_id, n:.name, kill:.success,
  ch:[.challenges[] | {name, d:.duration_secs, parsely, p:[.by_player[] | {name,value,per_second}]}]}' $S/out.json
```

## 3. Parquet: structured events, split per pull

`$S/out/NNNN.parquet` is one pull; NNNN = zero-padded summary `fight_id`. Every event is attributed: `fight_id`, `combat_time_secs`,
`phase_id`/`phase_name`, `boss_name`, `difficulty`, source/target `*_id`, `*_name`, `*_npc_id`, `*_entity_type`, `*_hp`,
`ability_*`, `effect_*`, `damage`, `damage_effective`, `damage_absorbed`, `heal_amount`, `heal_effective`, `is_crit`,
`defense_type_id`, `threat`, shield columns. Schema: `FastEncounterWriter` in `crates/baras-parse-worker/src/main.rs`.

DuckDB via the CLI if present (`duckdb -c "select …"`), else through uv (nothing to install):

```bash
uv run -q --with duckdb python -c "
import duckdb
print(duckdb.sql(\"\"\"select target_name, sum(damage_effective) dmg from '$S/out/0016.parquet'
  where source_name = 'Player' and phase_id = 'burn' group by all order by dmg desc\"\"\"))"
```

Polars/pandas on the parquet are fine too. Caveats:

- `phase_id` is the encounter phase, **not** a challenge window. Challenge windows/values come from the summary.
- Zero-amount rows exist (effect applications); filter `damage_effective > 0` when counting hits.

## 4. Timers: the real replay

Timers run through the app's own replay (`crates/baras-engine/src/timer_replay.rs`), same code as the Replay tab's Timers box.
Never simulate timers, phases or counters in a script.

- Replay tab in `just dev`: the user opens the pull when a visual check helps (user-run).
- `xtask replay-check` (`cargo build -p xtask`, then `target/debug/xtask replay-check`): one pull, prints every TIMER / ALERT / STATE row; args in its header comment.
- Score bars against casts by wrapping the replay output; wrappers are fine as long as they only read engine output.

## 5. Comparing with Parsely

- When the user supplies Parsely's table, compare **totals** first: they match to the unit when the window and targets match. Then compare duration (`total / per_second`).
- Parsely's `challengeDefinitions[].targets` is not a damage filter; an NPC Parsely doesn't list doesn't count for us either.
- Explain a mismatch from summary + parquet splits, never by re-deriving the window from log lines.

## 6. When the engine and the parquet can't answer

Say what's missing (e.g. "the summary has no per-target split for challenges"). Offer the smallest Rust addition: a summary field, a parquet column, a query module.
Report only numbers the engine or parquet produced; mark anything else **unverified** — never estimate a fight number.
