---
name: baras-triage
description: "Review BARAS repository health, pull requests, issues or CI on request."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
---

# Repository health

Use the parts relevant to the request. A review produces findings and recommendations.
Keep branch changes, external replies, workflow dispatch and cleanup separate.

- Check `git status -sb`, `git branch -vv` and divergence from the target branch. Identify stale
  local refs if working offline. Verify unmerged work before suggesting branch cleanup.
- For CI, inspect `gh run list --branch master` and `gh run view <id>`. Distinguish skipped jobs,
  superseded runs and failing required checks. Use `just deny` for a local dependency audit.
- Use `gh pr list`, `gh pr checks <number>` and `gh issue list` for review status and blockers.
  Keep private attachments and reporter information out of public material.
- Compare the configured app version, changelog and published release when relevant.

Lead with actionable findings, evidence and any limits on freshness or coverage.
