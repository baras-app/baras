---
name: baras-triage
description: "Use for weekly repo triage: CI, PRs, audit, branches."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
platforms: [linux]
metadata:
  hermes:
    tags: [baras, triage, ci, github, maintenance]
---

# Weekly triage — one report, one dispatch list

Read-only sweep of the repo's health, delivered as a report the user acts on by dispatching workflows.
Scheduled Mondays 09:00 (~/baras); also run on request. Facts only from git / gh / just — never from another agent's notes.

## When to Use

- The weekly scheduled run (Mondays 09:00).
- The user asks for repo state: "what needs attention", "check the PRs/CI/branches", "is anything broken".
- Before deciding what to work on in a session.

## Collect

Work in `~/baras`. Each step's raw output is the evidence; summarize after.

1. **Freshness.** `git fetch --tags -q`; `git status -sb` (unpushed commits, dirty tree); local master vs origin/master.
2. **CI.** `gh run list --branch master --limit 10`. For each failure: `gh run view <id> --json jobs -q '.jobs[] | .name + ": " + .conclusion'`. Note open-PR checks too.
3. **Audit.** `just deny` — classify as advisories / licenses / sources / duplicates; name the crate + advisory ID.
4. **PRs.** `gh pr list --state open --json number,title,author,createdAt,updatedAt,isDraft,reviewDecision,headRefName`.
   Flag: external PRs with no review, aging (updatedAt > 14 days), stalled drafts, merge candidates.
5. **Issues.** `gh issue list --state open --json number,title,labels,createdAt,updatedAt`. Flag: new this week,
   untouched > 30 days, and bugs **with a log attached** — those can be reproduced with the `baras-cli` skill (offer it).
6. **Branches.** `git branch -vv` vs `git branch -r`. Flag: local branches on no remote with real commits
   (`git log master..<b> --oneline | wc -l`), merged branches still around, branches ≥ 100 commits behind master
   (drift like `draft/flashpoint-timers` at ~1,100). List the top offenders with counts.
7. **Release state.** `jq -r .version app/src-tauri/tauri.conf.json`; newest `changelogs/*.md` vs newest tag
   (`git tag --sort=-creatordate | head -3`); flag a version with no changelog or changelog/tag mismatch.
8. **Disk/deps (optional).** `du -sh target` if it exists; when the user wants dependency drift, `cargo update --dry-run 2>&1 | tail -5`.

## Report format (≤60 lines, saved + delivered in chat)

Save to `~/baras/docs/superpowers/reports/triage-YYYY-MM-DD.md` (gitignored) and paste the body in chat:

```
# Triage YYYY-MM-DD
## Needs attention (red)   — CI red, audit failing, PR blocked, version mismatch
## Worth a look (yellow)   — aging PRs, stale branches, untouched issues, new issues
## Quiet (green)           — one line per area with the number
## Dispatch list           — numbered: exact command, owner, why, cost
```

Dispatch entries: **User** (`just release`, `just ci-platform`, publish a PR verdict, decide on a PR/issue)
or **Me** (`just sweep`, delete confirmed-merged branches, draft a PR review, reproduce an issue with baras-cli).
Never dispatch a public action (push, release, CI run, PR comment, issue reply) without the user's word.

## Rules

- Numbers from tools, never estimates. If a command fails, report the failure instead of guessing.
- Read-only: no commits, no branch deletion, no workflow dispatch during triage. The dispatch list is the output.
- Before flagging CI "red": confirm the branch is master and the failed job isn't a platform job the user knowingly skipped.
- One repo is the scope; do not wander into the site repo or other projects unless asked.
