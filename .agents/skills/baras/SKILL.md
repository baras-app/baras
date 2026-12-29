---
name: baras
description: "Use when doing any work in ~/baras. Role, gates, discipline."
version: 1.1.0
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

- `docs/CONTRIBUTING.md` (where features go); `docs/game-reference.md` before reasoning about SWTOR mechanics (SWTOR is not WoW).
- `docs/dsl.md` (definition TOML DSL), `docs/format.md` (baras-cli output), `docs/how-it-works.md`.
- `docs/ui-patterns.md` + `docs/ui-sizing.md` — before any frontend markup or CSS.
- `AGENTS.md` is a notice for third-party tools: ignore it.
- Research corpus verdicts: [references/corpus-map.md](references/corpus-map.md).

## Where these skills live, and how to write here

- `~/baras/.agents/skills/<name>/` is the only copy. The baras-helper profile loads it through
  `skills.external_dirs`, so edit the repo copy and commit skill changes like code. Never create a
  profile copy: a duplicate shadows the repo version and drifts from it.
- `scripts/` is private by choice, not by accident: the user does not want other projects cloning the
  maintainer/agent workflow. Publish only general-purpose parts — gates and data tools, which belong in
  `tools/` — and ask before committing anything else from `scripts/`. The same reasoning covers
  `.claude/` and `docs/superpowers/`.
- These skills stay public on purpose: routine maintenance procedure, with no view into features or
  research. Do not propose hiding them again.
- Skills ship with the repo, so every path in them must exist in a clone. No references to gitignored
  files or local-only corpora: describe them or drop them.
- Prose states the rule and its why. No origin stories, dates, incident narratives, build history or
  status logs. A record of evidence goes in the verdicts file; a rule never carries its anecdote.
- Claims about users, hardware, performance or counts are evidence or they are cut. The app has no
  telemetry, so "most users…" is always invented; a test parameter is written as a design target. See
  [references/doc-claims-audit.md](references/doc-claims-audit.md).

## Engine discipline (applies to every log question)

- Log analysis goes through the engine: parse-worker JSON summaries, SQL/Python on the per-pull parquet, timers via the real replay (`xtask replay-check`). Full procedure: the `baras-cli` skill.
- `search_files` (or `grep` in a shell pipeline) is fine for strings, IDs and literal counts; raw log lines only for parsing-level problems (unparsed lines, changed formats, undetected events).
- Never rebuild game logic (pulls, kills/wipes, phases, challenge windows, targets, timers) in a script — the engine's results are authoritative and any bugs detected should be fixed in the engine.

## Gates (what CI runs)

- `just css-check` — fast, run first. `just check` — cargo check app + wasm32 frontend.
- `just lint` — fmt `--check` + clippy `-D warnings`, native + wasm. `just test` — needs `test-log-files/`.
- `just deny` — advisories/licenses. Regression: `just effects-diff` (baseline from `just effects-golden`).
- Verify edits with `just check`; engine changes get one real-log run. `just dev` hot-reloads — never ask the user to compile or restart.

## Repo hygiene sweeps

- Dead tooling in `scripts/` and the `justfile`: [references/dead-tooling-sweep.md](references/dead-tooling-sweep.md).
- Unfounded claims in `docs/`: [references/doc-claims-audit.md](references/doc-claims-audit.md).
- User-facing copy — tooltips, field help, tips, notices (AI smell, wrong units, consistency splits):
  [references/ui-copy-audit.md](references/ui-copy-audit.md).
- A sweep or audit with more than a few findings ends in a decision board the user clicks through, never a
  list of proposals to answer line by line: `review-board` when the user is in Hermes Desktop (the installed
  plugin, cards inside the reply), `decision-board` otherwise (an HTML card in the preview frame). Real
  strings only, one batch per screen.

## Maintenance commands the justfile does not carry

The justfile is the short list a person types. Rare, agent-run maintenance is invoked directly from the
repo root — do not add recipes back for these:

- `python3 tools/gen_themes.py` — regenerate `app/assets/themes/` from the palettes in that file.
- `python3 -I tools/parsely_sync.py [--fetch|--slugs|--boss-damage|--write]` — reconcile bundled
  definitions with the committed Parsely snapshot under assets/game-data; `--fetch` needs
  network, `--write` edits definitions.
- `cargo build -q --release -p xtask && python3 scripts/bake_boss_map_pages.py --xtask target/release/xtask --index ~/baras-maps/pages.v2.toml --encounters definitions/encounters/operations --logs test-log-files/operations` — bake the map pages each boss is fought on into the operation definitions.

## Standing rules from the user

- **Never speak for the user to other people, in any form.** No GitHub comments, issue replies, PR reviews, merges, Discord or forum posts, emails. Filing an issue is allowed only on their explicit verdict (a board submit counts); everything outward-facing that carries their voice is drafted for them to post.
- **Never reveal user details.** Nothing public carries their identity: no handle, real name, email, home path, private chat content, logs or screenshots, and no naming who reported what. Community feedback enters an issue as the report alone, marked "reported on Discord" and stripped of the reporter.
- Iterate ONE item end-to-end, refine until the user approves, fold corrections into skills, only then scale. No bulk runs or subagent fan-out without stating the item count and cost and getting a yes. A request naming many items still starts with one.
- No specs/plans/design docs committed. Small fixes commit on the current branch; new branches/PRs only when asked.
- The public repo carries no personal data: no home-directory or username paths (write `~/`), no real player or guild names, private logs or screenshots, in files or commit messages. Check with `search_files` before committing.
- Releases (`just release`) and CI builds are the user's to run.
- Lean code: DRY, few comments, at most one test per behavior change (code that moves/deletes/rewrites user files always gets tests). Anything aggregated per pull must be bounded to combat (enter→exit); downtime between pulls leaks into fights — test reset/run-back/post-exit cases.

## Commit and PR conventions (repo hygiene)

History stays readable: subject = what changed, body = why (optional), PR = detail.

- **Subject:** `type(scope): sentence`, ≤72 chars hard (aim ~60), lowercase after the colon, no trailing period, says what changes for a player or developer, never file names.
- **Types:** feat, fix, refactor, perf, chore, docs, test. **Scope** = area: engine, parser, overlays, effects, settings, cli, xtask, definitions, ci, release.
- **Body:** optional, only the _why_ or a non-obvious constraint; ≤5 lines wrapped at 72; never a changelog, a file inventory, or "this commit…" narration. Details belong in the PR description.
- One logical change per commit. Small fixes go on the current branch (user's rule). No WIP commits on master; no agent attribution trailers; no emoji.
- **PRs:** only when the user asks; one change per PR; branch from fresh master as `feat|fix|chore|refactor/<slug>`; Draft until ready; rebase/merge master before review; land or close within 14 days (the weekly triage flags rot). PR body: What / Why / How tested (name the real log used) / Closes #N.
- External PR verdicts: draft them for the user to post — never comment on or merge a GitHub PR unasked. Same for issues: file on request, never reply to one, and never mention the reporter.
- Commits in this repo go out as `apdubs <49247254+apdubs@users.noreply.github.com>` (repo-local git config), never the personal identity.

## Skill inventory

- `baras-cli` — log analysis through the engine.
- `baras-gates` — the CI health routine.
- `baras-triage` — repo-state report and dispatch list.
- `draft-release` — version, changelog and release preflight.
