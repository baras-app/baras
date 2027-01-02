---
name: baras-gates
description: "Select BARAS verification commands for a change or investigate failed checks."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
---

# Verification

Choose checks that exercise the change. See the [justfile](../../../justfile) and
[CI workflows](../../../.github/workflows/) for exact coverage.

| Change | Checks |
| --- | --- |
| Markdown | Check changed links, examples and `git diff --check`. |
| Rust | Check affected packages. `just check` covers the app and WASM frontend. |
| Workspace | `just lint` checks formatting and Clippy. `just test` runs native workspace tests. |
| UI | `just css-check` is included in check and lint. For layout, run `just ui-check` against a running dev app. |
| Definitions and engine | Use [validation and replay](../baras-cli/SKILL.md). Some tests need local log fixtures. |
| Effect regressions | `just effects-diff` replays the local corpus against a saved baseline. |
| Overlay lifecycle | `just soak` exercises repeated creation and teardown. |
| Dependencies | `just deny` checks the dependency policy. |

A missing baseline limits regression comparisons. `just effects-golden` replaces the baseline and
belongs in a deliberate refresh from a known state. Report significant failures and skipped checks.
