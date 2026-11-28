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

Re-record when backend answers change shape or pages are added to `pages.mjs`.

1. Stop `just dev`, then run `just ui-record`. It starts the dev app on its own config directory
   (`target/ui-check/config`) whose log folder holds exactly one log, so the app always opens on a
   log with data: the file in `$UI_CHECK_LOG`, or the largest in `test-log-files/`. Use a
   16-player operation with a long multi-phase boss fight.
2. Open the web inspector (right-click, Inspect Element), paste `record.js` into the console.
3. Visit every page in `pages.mjs`: select a boss encounter and open each Analysis view; each
   Statistics page; a timer in the Timers editor; Characters and a character's edit dialog; the
   alacrity menu; Overlays; Logs; Settings.
4. Run `__uiRecordDump()` in the console and save the download as `scripts/ui-check/fixtures/raid.json`.
5. Replace real character names and file paths in the file before committing it.
6. `just dev`, then `just ui-check`. A `missing-target` problem means a step in `pages.mjs` no
   longer finds its element, or the page was not visited while recording.
