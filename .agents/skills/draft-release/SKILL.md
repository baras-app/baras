---
name: draft-release
description: "Use for release prep: version bump, changelog, preflight."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
platforms: [linux]
metadata:
  hermes:
    tags: [baras, release, changelog, versioning]
---

# Draft a release

Scope: preflight → version bump → changelog draft → handoff. The user runs `just release`; this skill makes that a formality.

## When to Use

- The user asks to draft or prepare a release, update the changelog, or bump the version.
- Before `just release` runs (preflight).
- After the user confirms a release went out (verify tag + release).

## 1. Preflight (report, don't fix silently)

```bash
git fetch --tags -q
git status -sb                            # want: clean tree, master...origin/master synced
gh run list --branch master --limit 5     # want: latest Check green
just deny                                 # want: Audit clean; advisories -> flag, don't fix silently
jq -r .version app/src-tauri/tauri.conf.json
git tag --sort=-creatordate | head -3
```

Blocking: dirty tree, master ≠ origin/master, missing/invalid changelog header, red Check on master.
Flag but don't block: audit advisories, open PRs worth including, stale draft branches.

## 2. Version bump (when the user asks for a release)

`just new-version` — bumps `app/src-tauri/tauri.conf.json` to today's date (YYYY.M.D), creates `changelogs/v<version>.md`,
rebuilds `definitions/encounters/timer_history.json`. It refuses if the version is already today's or the file exists.
The notes go in the new file; its first line must stay `# v<version>` — `just release` checks that.

## 3. The changelog (the user-facing part)

Gather: `git log <last tag>..HEAD --no-merges --format='%s'`; read the diff where a subject doesn't say what a player would see.
Keep existing entries; add only what's missing.

**What goes in:** new features; changed behavior, defaults; fixed bugs a user could hit; anything that changes how an existing setup looks or behaves, said plainly.
**Leave out:** refactors, tests, CI, dev tooling, build changes, invisible data refreshes, fixes to things that have no yet been released.

**How to write it:**

- Players read this, not developers. Say what they can now do or see, in the app's own words for tabs, buttons, settings.
- Leave a placeholder template in the introduction for the developer to write the first paragraph of the changelog.
- If there is a major feature, add a placeholder template in its subsection for the developer to describe it's impact to the users.
- Fold many commits into the line a user needs; one feature, one section; space proportional to player impact; name the effort, not the panel list.
- No implementation details: no file/function/crate names, internal ids, or how a bug worked internally.
- No marketing or assistant voice: seamless, robust, enhanced, streamlined, comprehensive, powerful, leverage, delve, elevate, unlock, effortless, "we're excited", "now you can easily". No emoji, no exclamation marks, no bold for emphasis, no closing summary.
- One sentence max per small change; if it can't fit in one sentence it's a feature and gets its own section.
- Discord markdown (the release bot posts the file as-is): **no hard wraps** (each bullet/paragraph = one physical line), no tables, only headings, `-` bullets, bold, italics, inline code, links.
- Layout: `# v<version>`, 1–2 sentences on headline changes, `##` sections by area (Overlays, Analysis, Effects, Encounter editor, …), `## Bugfix` last.

## 4. Handoff + review points

Write the draft to the working tree (don't commit it), then list what the user should check:

- entries where the user-facing effect was a guess from the commit/diff
- changes to existing setups or defaults (wording confirmation)
- deliberate omissions and why
- big efforts folded into one heading (framing + space)
- anything in the release that looks unfinished or untested

The user reviews, then runs `just release` (requires master, clean, synced, valid changelog header).
Offer `just ci-platform` first so the macOS lint job runs before the release (user dispatches it).
After the user confirms the release went out: `gh release list --limit 3` and `git ls-remote --tags origin | tail`
to confirm the tag and release exist. The release bot posts the changelog to Discord as-is.
