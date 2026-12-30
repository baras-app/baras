---
name: draft-release
description: "Use for release prep: version bump, changelog, preflight."
version: 1.2.0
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
The notes go in the new file; its first line must stay `# v<version>` — `just release` checks that. The version is the date the bump runs, so a changelog drafted before it carries a provisional date; say so in the handoff.

When the user asks for the notes in the repo rather than the chat, run the bump first and write the notes into the file it creates. Hand-creating `changelogs/v<version>.md` leaves `tauri.conf.json` on the old version, so the release would run the previous version's notes while the bump refuses to run at all.

## 3. The changelog (the user-facing part)

Gather: `git log <last tag>..HEAD --format='%s'`, and read the diff where a subject does not say what a player would see.
Keep existing entries; add only what's missing.

**Reading a commit for what a player sees.** `git show <sha> --stat --format='%s%n%b'` shows how far it reaches and often carries the why in the body; then `git show <sha> --format='' | grep -E '^\+.*"[^"]{4,}"'` pulls the UI strings it adds. The added strings and the component they land in are the visible change: a subject about parsing, storage or types has nothing a player will ever see, however large the diff.

**Take names from the app, not memory.** Find the label with `search_files` in `app/src` before writing a tab, button or section name into the notes — the tab is Analysis, not Data Explorer. An invented name reads wrong to the user looking at the real control.

**The final tree wins over the commit that introduced something.** A later commit in the same window can replace what an earlier one shipped (a badge becomes a dot, a button loses its label), so name the element as it stands at HEAD — `search_files` for the label in `app/src`, or `git show HEAD:<path>` — not from the diff that added it first. Re-run `git log <last tag>..HEAD` and `git status -sb` immediately before writing: the user commits while a draft is in progress, and anything that landed mid-draft still belongs in the notes and in the preflight statement.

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

Write the draft outside the repo, in the agent scratch directory, and show the full text in the chat for review. Never create `changelogs/v<version>.md` ahead of the bump: `just new-version` refuses when that file exists and `just release` needs a clean work tree, so a draft in the repo blocks both. After `just new-version` runs, paste the notes into the new file or offer to write them there.

`just release` validates only the header line, so any placeholder still in the file is posted to Discord word for word: keep each one an unmistakable italic instruction, and make replacing them the first thing the handoff asks for.

Then list what the user should check:

- entries where the user-facing change was inferred from the commit or code rather than seen in the app
- placeholder lines left in the introduction and in a major feature for the user's own words
- changes to existing setups or defaults (wording confirmation)
- deliberate omissions and why
- big efforts folded into one heading (framing + space)
- anything in the release that looks unfinished or untested

The user reviews, then runs `just release` (requires master, clean, synced, valid changelog header).
Offer `just ci-platform` first so the macOS lint job runs before the release (user dispatches it).
After the user confirms the release went out: `gh release list --limit 3` and `git ls-remote --tags origin | tail`
to confirm the tag and release exist. The release bot posts the changelog to Discord as-is.

Close the handoff with the git work still owed before `just release` can run: the bump and the notes committed and pushed, and nothing else dirty — an unrelated uncommitted edit, even to a skill file, blocks it, and so does master being ahead of origin.
