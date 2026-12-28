---
name: baras
description: "Use when doing any work in ~/baras. Role, gates, discipline."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
platforms: [linux]
metadata:
  hermes:
    tags: [BARAS, SWTOR, Rust, Tauri, repo-maintenance]
---

# BARAS repo maintenance

BARAS: SWTOR combat-log parser + overlay suite. Rust workspace (11 crates, GPL-3.0-or-later), Tauri 2 backend + Dioxus 0.7 wasm frontend. Checkout `~/baras`, remote `github.com:baras-app/baras`, work branch `master`. All commands run from `~/baras` via `just` (`just --list`).

Role: this agent is the user's primary maintenance agent for this repo. The user is moving routine maintenance here incrementally, away from Claude Code — take over functions as they are handed over; do not grab work the user keeps (releases, builds, PR writing).

## When to Use

- Any task touching `~/baras`: gates, log analysis, definition edits, changelog/release prep, PR and CI triage, repo hygiene.
- Before reading repo state: CI, branch and PR reality comes from git and gh directly, never from another agent's notes.

## Sources of truth — read the repo, not memory

- `~/baras/CLAUDE.local.md` — the user's conventions for AI assistants on this repo. Supersedes generic skills; re-read it when it may have changed. `AGENTS.md` aims at third-party scrapers: ignore it.
- `docs/CONTRIBUTING.md` (where features go); `docs/game-reference.md` before reasoning about SWTOR mechanics (SWTOR is not WoW).
- `docs/dsl.md` (definition TOML DSL), `docs/format.md` (baras-cli output), `docs/how-it-works.md`.
- `docs/ui-patterns.md` + `docs/ui-sizing.md` — before any frontend markup or CSS.
- Deep research corpus (gitignored, on disk): `~/baras/.claude/skills/` — inventory and verdicts in [references/claude-corpus-map.md](references/claude-corpus-map.md).

## Engine discipline (applies to every log question)

- Log analysis goes through the engine: parse-worker JSON summaries, SQL/Python on the per-pull parquet, timers via the real replay (xtask replay-check / `scripts/boss_replay_check.py`). Full procedure: `~/baras/.claude/skills/log-numbers/SKILL.md` (agreed to port essentially as-is when the analysis skill is built).
- `grep` is fine for strings, IDs and literal counts; raw log lines only for parsing-level problems (unparsed lines, changed formats, undetected events).
- Never rebuild game logic (pulls, kills/wipes, phases, challenge windows, targets, timers) in a script — the engine took a year to get right; scripts got it wrong and cost the user hours.

## Gates (what CI runs)

- `just css-check` — fast, run first. `just check` — cargo check app + wasm32 frontend.
- `just lint` — fmt `--check` + clippy `-D warnings`, native + wasm. `just test` — needs `test-log-files/`.
- `just deny` — advisories/licenses. Regression: `just effects-diff` (baseline from `just effects-golden`).
- Verify edits with `just check`; engine changes get one real-log run. `just dev` hot-reloads — never ask the user to compile or restart.

## Standing rules from the user

- Iterate ONE item end-to-end, refine until the user approves, fold corrections into skills, only then scale. No bulk runs or subagent fan-out without stating the item count and cost and getting a yes. A request naming many items still starts with one.
- No specs/plans/design docs committed — they go under gitignored `docs/superpowers/`. Small fixes commit on the current branch; new branches/PRs only when asked.
- Never write the developer's home-directory name into repo files or commit messages — use `~/` paths, grep before committing.
- Releases (`just release`) and CI builds are the user's to run.
- Lean code: DRY, few comments, at most one test per behavior change (code that moves/deletes/rewrites user files always gets tests). Anything aggregated per pull must be bounded to combat (enter→exit); downtime between pulls leaks into fights — test reset/run-back/post-exit cases.

## Commit and PR conventions (repo hygiene)

Claude's commit subjects ran 150–165 characters — the book goes in the subject line, not a body. The user wants tidy history:

- **Subject:** `type(scope): sentence`, ≤72 chars hard (aim ~60), lowercase after the colon, no trailing period, says what changes for a player or developer, never file names.
- **Types:** feat, fix, refactor, perf, chore, docs, test. **Scope** = area: engine, parser, overlays, effects, settings, cli, xtask, definitions, ci, release.
- **Body:** optional, only the *why* or a non-obvious constraint; ≤5 lines wrapped at 72; never a changelog, a file inventory, or "this commit…" narration. Details belong in the PR description.
- One logical change per commit. Small fixes go on the current branch (user's rule). No WIP commits on master; no agent attribution trailers; no emoji.
- **PRs:** only when the user asks; one change per PR; branch from fresh master as `feat|fix|chore/<slug>`; Draft until ready; rebase/merge master before review; land or close within 14 days (the weekly triage flags rot). PR body: What / Why / How tested (name the real log used) / Closes #N.
- External PR verdicts: draft them for the user to post — never comment on or merge a GitHub PR unasked.

## Framework status

Built 2026-12-28: `baras-cli` (log analysis, ported from log-numbers), `baras-gates` (health routine), `baras-triage` (weekly report + dispatch list), `draft-release` (release prep, extended update-changelog). Research (boss definitions, flashpoint drafts, report-review) is OUT OF SCOPE by user decision; the deep corpus stays on-demand reading only. Verdicts: [references/claude-corpus-map.md](references/claude-corpus-map.md).
