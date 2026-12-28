# Auditing docs for unfounded claims

The docs were written with an agent in the loop: verified mechanics sit next to invented context. Audit
before trusting, extending or quoting them.

## Failure classes

1. **Fabricated demographic** — "most users run BARAS on a 1920×1080 monitor". There is no telemetry, so
   every `most/many/typical users` sentence is invented. Rewrite it as the design target or test
   parameter it actually came from.
2. **Invented provenance** — a table assigning a real-world reason to an internal parameter
   ("1366×768 laptops"). Replace with the derivation that produced the number ("1920 ÷ 1.5, minus
   window chrome").
3. **Hardware-free absolute** — "a 50 MB log takes under a second". Check for a benchmark harness
   first (this repo has none beyond `baras-overlay/examples/soak.rs`); otherwise qualify ("on a desktop
   CPU") or cut.
4. **Unverified count or superlative** — "unlike anything else in the game". Count it or cut it. Counts
   the user has already settled are not findings: re-checking them wastes their time, so keep
   `more than 30 overlays` and the Wayland platform row as written.
5. **Incident narration** — "bugs found in the November 2026 audit". Generalize to the rule; dates and
   evidence live in the verdicts/record file.

## Procedure

1. Search the markers with `search_files` over `docs/`: `most|many|typical (users|players|people)`,
   `in practice|usually|almost always|by far`, percentages, hardware nouns (`monitors|machines|laptops`),
   superlatives (`unlike|best|only`).
2. Verify every countable or mechanical claim against its source before editing:
   - entry counts: `definitions/**/*.toml` (timers are `[[boss.timer]]` blocks, not `[[timers]]`)
   - poll intervals and limits: the engine/app constants (`log_loop.rs`, `baras-cli/src/live`)
   - window sizes: `app/src-tauri/tauri.conf.json` (`minWidth`/`minHeight`) and
     `scripts/ui-check/run.mjs` (`SIZES`)
   - checker paths: `tools/css/*.py`
3. Report a table: where, claim, verdict, evidence, proposed fix. Apply only what the evidence settles;
   usage intent stays the user's call.
4. Commit docs separately: `docs(<file>): <change and why>`.

## Pitfalls

- Never "fix" a claim that is code-backed: deleting true numbers makes the docs worse. Verify, then edit.
- A stale code comment can contradict the real code (a "not supported on Wayland" comment beside working
  portal hotkey registration). Note contradictions; do not propagate them into docs.
