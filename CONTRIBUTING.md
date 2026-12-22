# Contributing to BARAS

SWTOR is a small community, and BARAS is open source so that it can belong to all of it. If something is missing,
wrong or annoying, you can change it here, and everyone who raids with BARAS gets the benefit.

You don't need to write Rust to help. Corrected timers and good bug reports are as useful as code.

## Thinking about building your own parser?

Reading the log is the quick part, and you can have damage numbers on screen in a weekend. Then come the timers.

- **Every boss is its own project.** Difficulties, group sizes, phases, resets and mechanics that only some players
  log all need handling. BARAS ships more than 1,300 boss timers, each a small decision about how a fight works.
- **They never stay finished.** Patches move them, and players find the cases you missed. That work lasts as long as
  the tool does.
- **An AI will copy this repository without understanding it.** The system is complex, and much of it exists because
  something went wrong in a real raid: a kill counted as a wipe, a phase that never started, a log cut off by a
  crash. A copy carries over the code but not the reasons for it, so the first time you change something, you start
  debugging the same kinds of bugs we spent a year working through.
- **A rewrite in a slower language gains nothing.** The Rust engine reads a 50 MB raid log in under a second, and any
  language can use its output.
- **Separate copies drift apart.** Two tools with two sets of timers means two sets of mistakes, and a fix made in
  one never reaches the people using the other.

**It's also more fun to build the thing you actually want.** You probably came here with an idea: a better death recap,
a new overlay, a whole new look. Start from scratch, and first you rebuild a parser, then a timer system, then hunt
down every edge case in the game's logs, all before you get to your idea. Start here, and you can work on it tonight.

## Ways to help

| You want to                        | Start here                                                                                          |
| ---------------------------------- | --------------------------------------------------------------------------------------------------- |
| Fix or add a timer                 | The Encounter Builder in the app, or the TOML files in `definitions/encounters/`                    |
| Fix or add a buff, DoT or cooldown | The effects editor in the app, or `definitions/effects/`                                            |
| Report a bug                       | [Open an issue](https://github.com/baras-app/baras/issues), with the combat log if you can share it |
| Add a feature or an overlay        | [Where things go](#where-things-go)                                                                 |
| Build your own interface           | [Bring your own UI](#bring-your-own-ui)                                                             |

For anything bigger than a small fix, say hello on [Discord](https://discord.gg/zmtkYkhSM4) first. Someone may already
be working on it, and it is easier to agree on the shape of a feature before it is written.

## Getting set up

Install these first:

- [Rust](https://rustup.rs/) (stable), then `rustup target add wasm32-unknown-unknown`
- [Dioxus CLI](https://dioxuslabs.com/): `cargo install dioxus-cli` (use the latest release; older ones can fail to build)
- [Tauri CLI](https://v2.tauri.app/): `cargo install tauri-cli`
- [just](https://github.com/casey/just), which runs the commands below

On Debian or Ubuntu you also need these libraries:

```
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libjavascriptcoregtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  libxdo-dev \
  libasound2-dev \
  libpipewire-0.3-dev
```

Then:

| Command                     | What it does                                                                                     |
| --------------------------- | ------------------------------------------------------------------------------------------------ |
| `just dev`                  | Runs the app with live reload, using its own settings folder so your installed copy is untouched |
| `just dev-seed`             | Copies your installed settings, definitions and characters into that folder                      |
| `just check`                | Quick compile check                                                                              |
| `just lint` and `just test` | The main checks CI runs on a pull request                                                        |
| `just bundle`               | Builds an installer for the system you are on, in `target/release/bundle/`                       |

Your own builds are unsigned, so Windows and macOS may warn you the first time you open one.

## Bring your own UI

The engine is separate from the app. There are two ways to build on it.

**From any language: the parse worker.** It is a command line program that reads a combat log and writes the results:

```
cargo build --release -p baras-parse-worker
target/release/baras-parse-worker <combat_log.txt> <session_name> <output_folder> definitions/encounters
```

- A JSON summary goes to stdout: every pull, its boss, difficulty and result, and each player's totals.
- Each pull's events go to `<output_folder>` as a Parquet file, which Python, DuckDB and most data tools can open.
- Keep the game's original file name (`combat_2026-…txt`), because the date is read from it.

**From Rust: the `baras-core` crate.** It has the parser, live log tailing, encounters, timers, effects and queries,
with no user interface attached. `baras-overlay` draws the overlay windows. The app itself is built on both.

These interfaces serve the app first and can change between versions, so build against a specific release. If you need
something the engine doesn't expose, ask or send a pull request.

## How it fits together

```
combat log → parser → event processor → signals → timers, effects, challenges → overlays and app
```

| Folder           | What it holds                                         |
| ---------------- | ----------------------------------------------------- |
| `definitions/`   | Boss encounters and effects, in TOML                  |
| `types/`         | Types shared by the frontend and the native code      |
| `core/`          | Parser, encounters, timers, effects, queries, history |
| `overlay/`       | Overlay drawing and the windows on each platform      |
| `app/src-tauri/` | Desktop backend                                       |
| `app/src/`       | Frontend, in Dioxus                                   |
| `parse-worker/`  | The command line parser described above               |
| `raid-ocr/`      | Reads player names from the raid frames               |

Behavior specific to one boss or ability belongs in the definitions, not in Rust code. If the definitions can't express
what you need, extending them is a welcome change.

## Where things go

**A data query**

1. Result type in `types/src/query/`
2. The query in `core/src/query/`
3. Backend: `app/src-tauri/src/service/query.rs` and `commands/query.rs`, registered in `lib.rs`
4. Frontend: a call in `app/src/api.rs`, then your component

**An overlay**

1. Drawing in `overlay/src/overlays/`, with a variant in `OverlayData`
2. Settings in `types/src/overlay/`, and a new `OverlayType` in `kind.rs`
3. An entry in `app/src/overlay_catalog.rs`
4. Spawning in `app/src-tauri/src/overlay/`, and data routing in `router.rs`
5. A settings page in `app/src/components/settings/`

**A backend command**

1. The function in `app/src-tauri/src/commands/`
2. Registered in `lib.rs`
3. A wrapper in `app/src/api.rs`

**Worth reading first**

- [UI patterns](docs/ui-patterns.md) and [UI sizing](docs/ui-sizing.md), before any frontend change
- [Game reference](docs/game-reference.md), for SWTOR terms and where each game concept lives in the code

The quickest way in is to find the existing overlay or query closest to yours and follow it through the code.

## Pull requests

- Keep each one to a single change.
- AI tools are fine. But please write the pull request yourself.

## Licenses

The code is [GPL-3.0-or-later](LICENSE.txt) and the encounter and effect definitions are
[CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt). Contributions are accepted under the same terms.

You are free to reuse either one in your own project. If you share the result, credit BARAS, keep the license notices
and share your version under the same license. Game icons, game data and audio belong to their owners;
[NOTICE.md](NOTICE.md) has the details.
