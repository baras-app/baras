---
name: draft-release
description: "Draft BARAS release notes, prepare a requested version bump or check release readiness."
version: 1.3.1
author: Hermes Agent (baras-helper)
license: MIT
---

# Release preparation

## Select the target

For a draft, identify the last published app release with `gh release list` and verify its tag.
Exclude unrelated CLI tags. Compare `git log <release-tag>..HEAD` with the current tree.
Read the version in `app/src-tauri/tauri.conf.json` and check whether its changelog is already published.

Draft in chat unless a file is requested. Preserve existing entries in an unreleased draft.
If the current version shipped, keep its notes intact. A version bump changes more than Markdown.
Run `just new-version` only for a requested bump. It updates the app version, creates the dated
changelog and rebuilds timer history. Creating the dated file in advance blocks the recipe.

## Write for players

Describe what players see or can do in the current app. Check UI labels at HEAD and trace behavior
through the code. Parser, data and storage changes can affect players without changing UI strings.
Combine related commits and skip internal work with no observable impact.

Use the [changelog voice guide](references/changelog-voice.md). Write in the present tense, lead fixes
with the symptom and keep each Discord bullet on one physical line. Preserve the `# v<version>` heading.
Keep any requested author placeholders conspicuous and flag them for replacement before release.

The [checker](../../../tools/changelog_check.py) defines section names, order, wording and
capitalization. When changing the format, check both `SECTIONS` and `PREFIXES`. Run
`just changelog-check` on the release file. Review warnings and verify names against the app.

## Preflight and handoff

Check recent CI, `just deny`, the intended tag range, version and any unfinished notes.
The [release recipe](../../../justfile) requires a clean master synced with origin, a matching header
and a passing changelog check. Report outstanding work and any unverified claims. The maintainer
runs `just release`. After publication, verify the specific tag and release when requested.
