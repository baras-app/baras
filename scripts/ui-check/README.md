# ui-check

Renders every page of the app at small window sizes in headless Chromium and fails on content a
small window loses: clipped text, controls and popovers outside the window, tables squeezed to
nothing, table text under 12px, clipped numbers. Supported sizes and the rules behind the checks
are in `docs/ui-sizing.md`.

```
just dev                      # the frontend must be served (http://127.0.0.1:1420)
just ui-check                 # self-test, then every page at 1536x790, 1400x860, 1280x650, 960x600
just ui-check --only overlays --sizes 1280x650
just ui-check --shell         # only the pages that need no log data (no fixture required)
```

Screenshots and `report.json` land in `scripts/ui-check/out/`. A known, accepted problem goes in
`allow.json` as `{ "page", "kind", "el", "size"?, "reason" }`.

## How it works

The frontend runs in a plain browser against `stub.js`, which stands in for the Tauri backend and
answers from `fixtures/raid.json`: real backend answers recorded once from a real log. The check
refuses to run without a fixture, or with one that has no encounters, because blank pages pass
every check.

## Recording the fixture

```
just ui-record     # stop `just dev` first; takes a couple of minutes; don't click in the window
```

It starts the dev app on its own config directory (`target/ui-check/config`) whose log folder holds
exactly one log, so the app always opens on a log with data: the file in `$UI_CHECK_LOG`, or the
largest in `test-log-files/`. Use a 16-player operation with a long multi-phase boss fight. The app
then walks every page in `pages.mjs` by itself (a banner at the bottom shows its progress) and
saves `fixtures/raid.json`. Close the window when the banner says it is saved.

The fixture is git-ignored: it holds real character names and your local settings. Record your own.
Re-record when backend answers change shape or pages are added to `pages.mjs`.

How it is wired, all debug-build only: `BARAS_UI_RECORD_SCRIPT` makes the app run `record.js` in the
page before the frontend starts (`ui_record_plugin` in `app/src-tauri/src/lib.rs`); the frontend
reports every backend answer to it (`report_answer` in `app/src/api.rs`, since Tauri's own invoke
cannot be wrapped from a script); `record-server.mjs` receives the result and writes the file.

A `missing-target` problem in a check, or "not found while recording" from `just ui-record`, means
a step in `pages.mjs` no longer finds a visible element.
