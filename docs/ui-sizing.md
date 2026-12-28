# UI sizing

Design target: a 1080p screen at 150% display scaling, maximized. That leaves a 1280 × 650 CSS-pixel
window, the smallest window the app promises full support at, so design and test here rather than on a
large monitor. Nothing in the app reports user screen sizes: these are test parameters, chosen small
enough to catch layout failures early.

| Window | Derived from | Promise |
|---|---|---|
| 1280 × 650 and up | 1080p at 150% scaling, maximized (1920 ÷ 1.5 by 1080 ÷ 1.5, minus window chrome) | Full support: every control reachable, no primary label cut, usable room for data |
| 960 × 600 to 1280 × 650 | 1080p at 100%, half-screen (1920 ÷ 2) | Graceful: things wrap, stack or scroll; nothing unreachable |
| below 960 × 600 | | Not supported: it is the window minimum (`tauri.conf.json`) |

Readable tables: data cells at least 12px (0.75rem), column headers and secondary labels at least
11px (0.6875rem), nothing smaller except icons. Numbers are never clipped or ellipsized: a table
that does not fit scrolls or drops columns, it does not shrink its text.

## Checks

| Command | What it does |
|---|---|
| `just dev-small` | Runs the app in a 1280 × 650 window. Look at your change here, not only on a large monitor. |
| `just ui-check` | Renders every page at 1536×790, 1400×860, 1280×650 and 960×600 in headless Chromium and fails on lost content. Needs `just dev` running. See `scripts/ui-check/README.md`. |
| `just css-check` | Static lint (`tools/css/check_css_sizing.py`). Existing violations are allowlisted; new ones fail, here and in CI. |

A rule the lint flags can be exempted with a comment directly above it: `/* sizing-ok: <reason> */`.

## Rules

Each of these has caused real bugs.

1. **A row of things that cannot shrink must wrap, scroll or collapse.** No `nowrap` flex row of
   `flex-shrink: 0` children without one of the three. Never ellipsize a primary label to make it fit.
2. **The one item that absorbs leftover height needs a floor.** `flex: 1; min-height: 0` beside
   fixed siblings gets a real `min-height` (about `14em` for a table), and the page scrolls.
3. **Fixed widths get a cap.** `width: min(20rem, 100%)`, not `width: 20rem`. Side panels yield
   (collapse or stack) when their container is narrow.
4. **Breakpoints follow the element, not the window.** Use `@container`, or collapse when the
   content actually overflows. No `@media` width queries, no hand-measured magic numbers.
5. **Overflow scrolls, it does not vanish.** `overflow: hidden` on a layout container turns "does
   not fit" into "cannot be reached". Use `overflow: auto`.
6. **Sizes in `rem`/`em`, never `px` or `vh`/`vw` for text.** `max-height` in bare `vh` ignores
   whatever sits above the element: use `min()` or let the container decide.
