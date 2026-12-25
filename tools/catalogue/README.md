# BARAS effect catalogue

The catalogue ships with the app and works offline. Nothing is downloaded unless a source is set.

| Path | What |
|---|---|
| `definitions/catalogue/effects`, `talents` | Generated facts: triggers, durations, tooltips, talent trees |
| `definitions/catalogue/VERSION` | Dotted version of that data |
| `definitions/catalogue-presentation.toml` | Colors, overlays and other exceptions per entry |
| `crates/baras-engine/src/effects/catalogue/facts.rs` | Turns facts into effect definitions, with the defaults per category |
| `crates/baras-engine/src/effects/catalogue/moves.rs` | Moves effects people already track over to entries, and back |
| `{config}/definitions/catalogue.toml` | The user's talent picks, log evidence and moves |

## Update the data

Run the SWTOR extractor first, then:

```sh
just catalogue-gen --check                        # what would change
just catalogue-gen --data-version 2026.12.07.2    # write it
```

Hand-made entries that already ship are kept. `--curated <folder>` replaces them with new drafts.
`facts.py` mirrors the defaults in `facts.rs`: change both together.

`just catalogue-evidence <log folder>` compares the generated data with combat logs. Its `--out`
file goes into `catalogue-gen --evidence`.

## Defaults for a new entry

- Overlay by category: buffs, procs and defensives on Effects A, debuffs on you on Effects B, HoTs on
  raid frames, DoTs and debuffs on the DoT tracker, cooldowns on Cooldowns.
- Cooldowns show Ready for 10 seconds; DoTs and debuffs are not tracked outside combat, like most built-ins.
- Entries ship off. Users override any setting from "Set up" in the Catalogue tab.

## Turn on downloads later

Set `API` in `app/src-tauri/src/service/catalogue_store.rs` to the HTTPS folder that holds
`index.json`, or set `BARAS_CATALOGUE_URL` to try one (HTTP works on a loopback address). The app then
checks it at start and shows "Refresh catalogue". A download is used only when it is complete, its
hashes match and its version is newer than the shipped one, so an app update is never shadowed by
an old cache. Tooltips missing from a download come from the shipped data.
