# Claude Code corpus map (`~/baras/.claude/skills/`)

Per-skill verdicts, agreed with the user. Re-verify statuses before relying on them.

| Skill | What it is | Verdict |
|---|---|---|
| `boss-definition` (SKILL.md ~47KB + lessons.md ~62KB) | Research procedure for boss/operation timers: two sources of truth (datamined game data + combat logs), 1.5s GCD grid, replay quality gates, per-row user approval | RESEARCH — out of scope by user decision (2026-12-28). Keep as on-demand reference; never bulk-port. |
| `flashpoint-timers` | Trimmed fast-path of boss-definition for 4-player content | RESEARCH — out of scope. Drafts on `draft/flashpoint-timers` are ~1,100 commits behind master; status (parked/dormant/delete) still the user's call. |
| `log-numbers` | Analysis guardrails: engine + parquet, never hand-rolled game logic | PORTED → `baras-cli` skill (renamed by user request). Keep the port in sync with the original if either changes. |
| `report-review` | Adversarial QA of boss reports + one-question walkthrough | RESEARCH — out of scope; reference only. |
| `update-changelog` | Release-notes rules (player-facing voice, Discord markdown) | PORTED + extended → `draft-release` skill (renamed by user request; preflight and handoff added). |
| `site-sync` | Website disclosure/feature-page sync | DROPPED — user tried it, not useful in practice. Do not re-propose. |
| `effect-authoring` | Class-effect generator from datamined data | DEAD — parked; branch deleted, generator absent from master, write steps cannot run. Do not re-propose. |

## What was ported vs not

- Ported: log-numbers (baras-cli), update-changelog (draft-release).
- Added new (no Claude equivalent): baras-gates (health routine), baras-triage (weekly report + dispatch list).
- Never port: `docs/superpowers/HANDOFF-*.md`, `.remember/today-*.md` daily logs, report files as inter-agent currency — Claude context-limit workarounds, not project knowledge. This agent has persistent memory and reads files on demand.
- Never trust the agent's self-reported status (`.remember/recent.md`: "unverified in-app", "pending go-ahead") — check `gh run list`, `gh pr list`, `git` state directly.

## Commit-style findings (2026-12-28, evidence for the conventions in SKILL.md)

- Last 40 commits: subjects up to 165 chars (e.g. `feat(effects-ui): talents, gear and disciplines can be part…`); bodies mostly empty (≤55 bytes). The "novel" is crammed into the subject line.
- No commit template / `.gitmessage` in the repo.
- Branch zoo: 46 local branches, ~30 not on any remote (old `engine/*` waves); `draft/flashpoint-timers` 1,098 commits behind; `draft/light-timers` had 46 unpushed commits (per .remember).
- Open PR queue 2026-12-28: #140 (reviewed, 2 must-fix, no verdict posted), #138 draft (GPLv3 permission pending), #107 (since 12-13), #55 (since July).
- CI on master 2026-12-28: Check green, Build green, **Audit failed** (step `advisories: failure`).

## How these verdicts were verified

- Every script the skills reference exists (`scripts/definition_lint.py`, `boss_replay_check.py`, `boss_log_stats.py`, `boss_timeline.py`, `cli_timer_check.py`, `site_check.py`); extractor venv and site repo present; toolchain complete (cargo 1.100, just, dx 0.7.10, cargo-deny, cargo-sweep, wasm32 target).
- Cheap gates pass clean: `just css-check`, `cargo fmt --all --check`; `baras-types` cold-compiles in ~7s.
- Branch/CI/PR reality read via git and gh, never via the other agent's notes.

## Pending user decisions

- `draft/flashpoint-timers` drafts: parked / dormant / delete (research, low urgency).
- Commit/PR conventions: proposed in SKILL.md — waiting for the user's edits before writing them into `CLAUDE.local.md` too (so Claude follows the same rules).
