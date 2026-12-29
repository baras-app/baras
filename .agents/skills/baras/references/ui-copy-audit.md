# User-facing copy audit

What a player reads in the app: tooltips (`title:`), field help (`help:`), `placeholder:`, hints, notices,
empty states, dialog copy, the tip cards in `app/src/tips.rs`, overlay descriptions. Never `docs/`,
`changelogs/` or code comments — those are separate sweeps, and mixing them inflates the board.

## 1. Collect

Dioxus rsx keeps copy in string literals, so extract them mechanically. Walk `app/src/**/*.rs`, skip lines
whose stripped form starts with `//`, and keep literals that are ≥ ~45 chars, ≥ 4 words and mostly letters
(alpha ratio ≳ 0.7). That leaves a few hundred lines; the rest is labels, CSS classes and format strings.
Two surfaces need separate handling:

- `title:` / `help:` values tied to a field, where the same wording often appears twice (the field and the
  `?` icon of the widget it describes).
- `app/src/tips.rs`: one `Tip` literal per tip (`id`, `text`, optional `Target`). A tip's `Target.anchor`
  matches a `data-tip` attribute somewhere in the UI, so search `app/src` for the id before proposing to
  drop one.

## 2. Judge

Smell classes worth a row: a help string that explains three or four things at once; the same explanation
repeated in the field below it; rhetorical-question openers; chatbot politeness ("Please …", "Got it!");
passive voice with no actor; a trailing "not X, but Y" aside; tripled lists where one item does the work.

Verify the facts a tooltip states before proposing wording — this is where real bugs hide. Times, units and
stat names must match `references/corpus-map.md` and the constant the text describes; a plausible-sounding
unit in a tip can be mechanically wrong even when the code is right.

Count before quoting: a row that says "the same stat is worded three ways" must come from a literal
full-tree search for every variant. An under-counted row makes the user's verdict under-scope the work.

## 3. Board

One row per string, `where` carrying `file:line` so verdicts apply without searching again. Deletion is a
legitimate proposal — label it as such in `proposed` rather than leaving the column empty.

## 4. Apply

- Read every `current` from the file by line number; never retype it. A paraphrase in that column is
  unusable the moment the user accepts it.
- A deletion verdict removes the element, not just its text: a whole `Tip` literal (then check the id's
  `data-tip` anchor and any count assumptions), a `help`/`title` prop (keep the field), a label's attribute.
- Verdicts arrive as free text and carry occasional typos. Fix only unambiguous spelling ("infront" → "in
  front"), keep the author's wording and punctuation choices, and report every such fix.
- Widen only where the same sentence obviously needs it, and report the widening: a phrase unified in seven
  places when the row named three, or a second branch of the same tooltip that still held the old wording.
- For a multi-line insert or delete, read the surrounding block first and read it again after patching. A
  fuzzy patch boundary can land on the neighbouring item and swap its constructor or attribute; nothing but
  the compiler catches that.
- Copy edits change line widths: `cargo fmt --all`, then `just check`, `just lint`, `just test` (`baras-gates`).
