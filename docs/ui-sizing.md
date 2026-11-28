# UI sizing

Most users run BARAS on a 1920×1080 monitor, often with Windows display scaling, so the app gets
far fewer pixels than the screen's name suggests. Design and test for these sizes (CSS pixels):

| Window | Where it comes from | Promise |
|---|---|---|
| 1280 × 650 and up | 1080p at 150% scaling, maximized; 1366 × 768 laptops | Full support: every control reachable, no primary label cut, usable room for data |
| 960 × 600 to 1280 × 650 | Half-screen on 1080p at 100% | Graceful: things wrap, stack or scroll; nothing unreachable |
| below 960 × 600 | | Not supported: it is the window minimum (`tauri.conf.json`) |

Readable tables: data cells at least 12px (0.75rem), column headers and secondary labels at least
11px (0.6875rem), nothing smaller except icons. Numbers are never clipped or ellipsized: a table
that does not fit scrolls or drops columns, it does not shrink its text.

## Checks

| Command | What it does |
|---|---|
| `just dev-small` | Runs the app in a 1280 × 650 window. Look at your change here, not only on a large monitor. |
| `just ui-check` | Renders every page at 1536×790, 1400×860, 1280×650 and 960×600 in headless Chromium and fails on lost content. Needs `just dev` running. See `scripts/ui-check/README.md`. |
| `just css-check` | Static lint (`scripts/check_css_sizing.py`). Existing violations are allowlisted; new ones fail, here and in CI. |

A rule the lint flags can be exempted with a comment directly above it: `/* sizing-ok: <reason> */`.

## Rules

Each of these caused real bugs found in the November 2026 audit
(`docs/superpowers/specs/2026-11-28-small-screen-scaling-design.md`).

1. **A row of things that cannot shrink must wrap, scroll or collapse.** No `nowrap` flex row of
   `flex-shrink: 0` children without one of the three. Never ellipsize a primary label to make it fit.
2. **The one item that absorbs leftover height needs a floor.** `flex: 1; min-height: 0` beside
   fixed siblings gets a real `min-height` (about `14em` for a table), and the page scrolls.
3. **Popovers and dialogs stay inside the window.** Use the shared `Popover` component; dialogs
   use `.modal-content`, which caps its height. No hand-placed absolute menus.
4. **Fixed widths get a cap.** `width: min(20rem, 100%)`, not `width: 20rem`. Side panels yield
   (collapse or stack) when their container is narrow.
5. **Breakpoints follow the element, not the window.** Use `@container`, or collapse when the
   content actually overflows. No `@media` width queries, no hand-measured magic numbers.
6. **Overflow scrolls, it does not vanish.** `overflow: hidden` on a layout container turns "does
   not fit" into "cannot be reached". Use `overflow: auto`.
7. **Sizes in `rem`/`em`, never `px` or `vh`/`vw` for text.** `max-height` in bare `vh` ignores
   whatever sits above the element: use `min()` or let the container decide.

## Not yet verified

On Windows at 150% scaling (1280 × 720 logical screen): that the app opens fully on screen on
first run and with a window size saved on a larger monitor (`fit_to_monitor` in
`app/src-tauri/src/lib.rs`), and that the window cannot be dragged below 960 × 600.
