# UI patterns

Every stylesheet in `app/assets/` is global and every theme in `app/assets/themes/` restyles the
same tokens, so new UI is built from what exists. Read this and `docs/ui-sizing.md` before any
frontend change. `just css-check` enforces the parts a script can see.

## Reuse order

Take the first that fits, and say in the change which one you used:

1. **A Rust component** from the catalog below.
2. **A base class or utility** from `styles.css`, as is or with an existing variant and size.
3. **A screen that already looks like the one you are building.** Copy its markup and classes;
   style only what differs, in a feature class.
4. **A new feature class**, prefixed for the feature and scoped under its container.
5. **A new shared pattern** (a new component or a new member of a base family): ask first.

Before writing markup, grep `app/src/components/` and the catalog for the thing you need
(a toggle, a pill row, a count badge, an empty state, a card). Two components that look alike
are a bug: extend the existing one with a prop instead.

## Catalog

### Rust components (`app/src/components/`)

| Need | Use |
|---|---|
| Labelled form field, checkbox, text, number, pick list, note | `form_fields.rs`: `Field`, `CheckField`, `TextField`, `NumberField`, `PickField`, `NoteField`, `Help`, `SubSection`, `Deprecated` |
| On/off pill, on/off switch | `TogglePill` (`form_fields.rs`), `ToggleSwitch` |
| Slider, number with unit | `Slider`, `NumberInput` (`slider.rs`) |
| Card with a header strip in an editor | `FormCard` (`editor_common.rs`) |
| Row actions, origin badge and filter | `ItemActions`, `OriginBadge`, `OriginFilter` (`editor_common.rs`) |
| Sortable list header, counts, hide-disabled | `ListHead`, `ListCount`, `HideDisabled`, `NoteMark` (`def_list.rs`) |
| Side editor drawer, resize, discard prompt | `EditorDrawer`, `ResizeHandle`, `DiscardPrompt`, `EmptyDrawer` (`editor_drawer.rs`) |
| Multi-select dropdown | `MultiSelect` |
| Dropdown list from a button | `NavMenu` |
| Right-click menu | `IdContextMenu` (`id_menu.rs`) |
| Tooltips in a list people scan with the mouse | `data-hint` on the element, `data-hints` on the list (`hover_hint.rs`); `title` everywhere else |
| Dialog, yes/no prompt | `Modal` (`sheet` for the wide changelog look, `sticky` to ignore backdrop clicks), `ConfirmDialog` (`modal.rs`); never hand-written `modal-overlay` markup |
| Feedback after an action | `use_toast()` (`toast.rs`), never a hand-placed fixed div |
| Icons for abilities, classes, disciplines, roles | `AbilityIcon`, `class_icons.rs` |
| Sound, hotkey, entity, discipline pickers | `SoundPicker`, `HotkeyInput`, `EntityPicker`, `DisciplineSelector` |

### Base classes (`styles.css`)

| Need | Classes |
|---|---|
| Buttons | `.btn` + one variant (`btn-primary`, `btn-success`, `btn-danger`, `btn-warning`, `btn-ghost`) + one size (`btn-sm`, `btn-xs`); `.active` for a pressed state |
| Inputs and form layout | `.input`, `.input-sm`, `.input-inline`, `.form-row`, `.form-field`, `.select-trigger` |
| Containers | `.panel`; editor cards `.form-card` > `.form-card-header` + `.form-card-content` |
| Segmented toggle | `.filter-pills` > `.seg` (+ `.active`), `.seg-fill` for equal widths |
| Settings rows | `.settings-section`, `.setting-row`, `.settings-check` |
| Help and notices | `.hint`, `.hint-subtle`, `.hint-warning` |
| Empty pages | `.empty-state`, `.empty-state-icon`, `.empty-state-guidance` |
| Small labels | `.tag`, `.tag-success`, `.tag-alert`, `.tag-muted` |
| Dialogs | Rendered by `Modal`: `.modal-overlay` > `.modal-content` (or `.changelog-modal` for sheets) > header + body + footer; style a dialog through its `class` prop |
| Layout and text utilities | `UTILITY CLASSES` section: `flex`, `flex-col`, `flex-wrap`, `flex-1`, `gap-*`, `items-center`, `text-sm`, `text-xs`, `text-muted`, `text-mono`, `truncate`, `w-*` |

Before reusing a class on purpose, read its rules: some carry sizes or margins you may not want.

## Rules

1. **Colors come from theme tokens.** No hex, `rgb()` or `hsl()` literals outside
   `app/assets/themes/`. Text: `--text-*`; surfaces: `--bg-*`; status: `--color-success|error|warning`
   and their `-bg`, `-border`, `-bg-hover`; metrics: `--metric-*`; chart series: `--series-*`.
   Tints use the channel tokens: `rgba(var(--fg-rgb), 0.06)`, `rgba(var(--accent-rgb), 0.2)`,
   or `color-mix(in srgb, var(--token) 20%, transparent)`. A color no token covers is a new token
   in `themes/dark.css` (and the light themes when it must differ), not a literal.
2. **Every UI must work in every theme.** Never assume a dark background: no white or black text or
   borders by hand. Light-scheme fixes go in `themes/light.css` under `[data-scheme="light"]`.
3. **Spacing, radius, motion and layers come from `:root` in `styles.css`.** `--space-*`,
   `--radius-*`, `--transition-fast|normal|slow` over `--transition-props` (never `transition: all`),
   `--z-header` / `--z-overlay` for app layers. Text sizes follow `docs/ui-sizing.md`.
4. **The base families are frozen.** No new `btn-*`, `input-*`, `modal-*`, `hint-*`, `tag-*`,
   `text-*`, `flex-*`, `gap-*`, `w-*`, `form-card-*`, `empty-state-*` class. A feature button is
   `.btn .btn-sm` plus a feature class for what differs (`.btn.btn-sm.upload-action`).
5. **Feature classes are prefixed and scoped.** Grep a new name across `app/assets/*.css` and
   `app/src` before using it. Short generic names (`*-row`, `*-list`, `*-table`, `col-*`) go under
   the feature's container selector. Never restyle a base class unscoped from a feature stylesheet.
6. **Styles live with their feature.** Data Explorer in `data-explorer.css`, History in
   `history.css`, Replay in `replay.css`, Characters in `characters.css`; everything else in its
   own `styles.css` section with a `/* ─── Name ─── */` header. Extend the feature's section, not
   the end of the file.
7. **No static inline styles.** `style:` only for values known at runtime (a width from data, a
   phase color). Anything else is a class.
8. **Numbers use the numbers font.** Numeric cells and values use `font-family: var(--font-mono)`
   (tables mark them `td.num` and style that under the table's own class) and are never ellipsized.
9. **Match the surroundings.** A new card, table or toolbar on a page copies the padding, header
   style and density of its neighbours; table rows scale with `--row-k`.

## Checks

| Command | What it fails on |
|---|---|
| `just css-check` | Class claimed by two features (`check_css_classes.py`); sizing (`check_css_sizing.py`); raw colors and new base-family classes (`check_css_patterns.py`) |
| `just ui-check` | Lost content at the supported window sizes (needs `just dev`) |

Existing violations are allowlisted in `tools/css/css_*_allowlist.txt`; new ones fail here and in
CI. A deliberate exception gets a comment directly above the rule: `/* pattern-ok: <reason> */`.
Adding a base-family member after a maintainer approves it: rerun the checker with `--update`.
