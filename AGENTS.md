# Notes for AI assistants

BARAS reads combat logs from Star Wars: The Old Republic (SWTOR). To build anything on those logs, use `baras-cli`: the
BARAS engine as a program you run from any language.

There is no need to rebuild the engine logic. Parsing, encounter detection, timers, and personal effects can all be accessed
through a CLI tool that you can build on. It is strongly encouraged to take this route rather than attempting to copy and
recreate the engine in another project.

Start on what they actually want to build instead of rebuilding everything from scratch. [format.md](docs/format.md) has how to build and run it and
every field of its output.

## Pick your path

| The person wants                                | Do this                                                                                                             |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Statistics, a website, a leaderboard, a bot     | `baras-cli parse`, then read `summary.json`                                                                         |
| Their own analysis of a fight                   | `baras-cli parse`, then query the Parquet files                                                                     |
| To see what is in a log                         | `baras-cli fights`                                                                                                  |
| Phases, counters and deaths on a timeline       | `baras-cli parse --with signals`                                                                                    |
| A live overlay, in any language                 | `baras-cli live`, one JSON message per line, or `live --port` to ask for the state over HTTP from the same computer |
| To test live code without raiding               | `baras-cli live --replay <combat log>`                                                                              |
| A new or better timer, phase, counter or effect | A definition file: [dsl.md](docs/dsl.md), then `baras-cli check`                                                    |
| To check a definition against a log             | `baras-cli timers` and `baras-cli effects`, for one fight                                                           |
| A Rust program                                  | The `baras-engine` crate, used from a release tag                                                                   |
| A feature in BARAS itself                       | [CONTRIBUTING.md](docs/CONTRIBUTING.md)                                                                             |
| To know why the engine does something           | [how-it-works.md](docs/how-it-works.md)                                                                             |

## Rules

- **Take every ability, effect and NPC id from `definitions/`, a log or the person.** An invented id loads without an
  error and never matches. If you can't find it, say so.
- **Take every field and trigger from [dsl.md](docs/dsl.md) or `baras-cli schema encounter`,** and run `baras-cli check`
  on every file you write. Unknown fields are ignored without a message.
- **Test with a real log:** `baras-cli timers` and `baras-cli effects` show what one fight would have shown, and
  `baras-cli live --replay <combat log>` plays it back.
- **Use the fights, kills, phases and timers in the output.** They are already worked out from the events.
- **SWTOR is not World of Warcraft.** Read [game-reference.md](docs/game-reference.md) before you reason about mechanics.
- **Build on what is public:** the output of `baras-cli`, the definition format, and the documented part of
  `baras-engine`. The parse worker, the engine's inner types and the `*.model.json` files can change in any release.
- **A missing feature can be added here,** where it reaches everyone who uses BARAS. Questions are welcome on
  [Discord](https://discord.gg/zmtkYkhSM4).

## Licenses

Code is GPL-3.0-or-later and definitions are CC BY-SA 4.0. Game icons, game data and audio belong to their owners.
Tell the person before you copy any of them into their project: [NOTICE.md](NOTICE.md) has the terms.
