# Corpus verdicts — Claude Code's local skill corpus

The other agent's corpus is local-only and is not part of this repo. These verdicts stop a later session from re-proposing rejected work; re-verify statuses before relying on one.

| Skill | What it is | Verdict |
|---|---|---|
| `boss-definition` (SKILL.md ~47KB + lessons.md ~62KB) | Research procedure for boss/operation timers: two sources of truth (datamined game data + combat logs), replay quality gates, per-row user approval. Its 1.5s boss-timer grid is wrong: actions sit on a 0.1s server grid, 1.5s is the player ability GCD. | RESEARCH — out of scope by user decision. Keep on-demand; never bulk-port. |
| `flashpoint-timers` | Trimmed fast-path of boss-definition for 4-player content | RESEARCH — out of scope. Drafts on branch `draft/flashpoint-timers` are far behind master; status (parked/dormant/delete) is the user's call. |
| `log-numbers` | Analysis guardrails: engine + parquet, never hand-rolled game logic | PORTED → `baras-cli` skill. Keep the port in sync if either changes. |
| `report-review` | Adversarial QA of boss reports + one-question walkthrough | RESEARCH — out of scope; reference only. |
| `update-changelog` | Release-notes rules (player-facing voice, Discord markdown) | PORTED + extended → `draft-release` skill. |
| `site-sync` | Website disclosure/feature-page sync | DROPPED — the user tried it; not useful in practice. Do not re-propose. |
| `effect-authoring` | Class-effect generator from datamined data | DEAD — parked; branch deleted, generator absent from master, write steps cannot run. Do not re-propose. |

## Never port

- HANDOFF files, daily session logs and inter-agent reports: another agent's context-limit workarounds, not project knowledge. This agent has persistent memory and reads files on demand.
- The agent's self-reported status ("unverified in-app", "pending go-ahead") is not evidence — check `gh` and git directly.

## Commit-style evidence (why the conventions exist)

- Commit subjects reached 165 characters with near-empty bodies; no commit template in the repo.
- Dozens of local branches, most on no remote; parked draft branches far behind master.
- Open PRs aging from days to months; Audit failing on advisories.

## How these verdicts were verified

- Every tool the skills referenced existed at audit time: linters, replay helper, extractor venv, site repo; toolchain complete.
- Cheap gates passed (`just css-check`, `cargo fmt --all --check`); branch/CI/PR state read from git and gh, never from the other agent's notes.

## Pending user decisions

- Flashpoint drafts: parked / dormant / delete (research, low urgency).
- The repo's agent-conventions document is being rebuilt; these skills carry the conventions meanwhile.
