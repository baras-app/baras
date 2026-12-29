---
name: baras-gates
description: "Use before/after changes or when CI is red: run repo gates."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
platforms: [linux]
metadata:
  hermes:
    tags: [baras, ci, gates, lint, test, cargo-deny]
---

# Repo gates — what CI runs, and the order to run it

Fast feedback first. For a red run, the failing step names the job:
`gh run view <id> --json jobs -q '.jobs[] | .name + ": " + .conclusion'`.
CI workflows: **Check** (lint + test), **Build** (release/bundle), **Audit** (schedule: cargo-deny).

## When to Use

- Before handing back a change: at minimum `just css-check` plus a compile check.
- A CI run is red and needs triage.
- Before a release, or after touching effect definitions (`just effects-diff`).
- After a dependency change (`just deny`, plus the full gate set).

## The routine (cheap → expensive)

- `just css-check` — stylesheet namespace/sizing/pattern checks + their own tests, ~1s. Run first, always.
- `cargo fmt --all --check` — formatting (also inside `just lint`).
- `just check` — `cargo check` on the Tauri backend **and** the wasm32 frontend. A cold workspace is many minutes;
  for a one-crate change the quick sanity is `cargo check -q -p <crate>` (baras-types: ~7s cold).
- `just lint` — the PR gate: fmt check, then clippy `--workspace --exclude app-ui --all-targets -- -D warnings`, then `cd app && cargo clippy --target wasm32-unknown-unknown -- -D warnings`.
- `just test` — `cargo test --locked --workspace --exclude app-ui`. Fixture tests need `test-log-files/` (gitignored local logs).
- `just deny` — cargo-deny: advisories, licenses, sources, duplicate versions. This is the **Audit** workflow.
- `just effects-diff` — replays every test log and diffs effect-tracker timelines against the golden baseline; run after touching effect definitions.
  If no baseline exists, `just effects-golden` writes one — only do that when the current state is the intended one, and say so.
- `just soak 200` — overlay create/drop cycles, prints memory growth (teardown leaks); for overlay/rendering changes.
- `cargo llvm-cov --locked --workspace --exclude app-ui --summary-only` — line coverage (needs `cargo-llvm-cov`
  and the `llvm-tools-preview` component). Keep `--workspace`: `-p baras-analysis` runs 2 tests instead of 61,
  because the query tests sit behind a feature only the workspace build turns on.
- `just sweep` — delete target/ artifacts untouched for 14 days (disk hygiene).

## User-run — ask, don't dispatch

- `just dev` / `just dev-small` / `just dev-live` — the live app; the user runs and watches.
- `just ui-check` — headless Chromium against the **running** dev app (needs `just dev` up).
- `just ci-platform` / `just ci-build` — dispatch project CI; the user starts builds.
- `just release` — the user's alone.

## Interpreting failures

- **deny advisories** (the Audit workflow): read the `cargo deny check advisories` output for crate + advisory ID. Options: bump the dep (then gates again), or a scoped ignore with a comment in `deny.toml` — only with the user's sign-off. Never add a blanket ignore.
- **wasm-only clippy**: remember the frontend check is `cd app && cargo clippy --target wasm32-unknown-unknown -- -D warnings`.
- **test failures that mention logs**: confirm `test-log-files/` exists before blaming code.
- **local green, CI red**: usually `-D warnings` flagging something `cargo check` tolerated, or the macOS/Windows platform job. Name which.

## Discipline

- Don't ask the user to compile or restart — `just dev` hot-reloads. Verify your own edits with `just check`; engine changes get one real-log run.
- Report gates exactly as run: command, exit status, failing output tail. Never claim a gate passed without running it in this session.
