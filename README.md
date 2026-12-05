# BARAS

The **Battle Analysis and Raid Assessment System** (BARAS) is the ultimate companion for SWTOR endgame content.

<p align="center">
  <img src="etc/app-icon.png" alt="BARAS Icon" width="150">
</p>

<p align="center">
  <a href="https://baras-app.github.io">Website</a> &nbsp;&middot;&nbsp;
  <a href="https://discord.gg/zmtkYkhSM4">
    <img src="https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white" alt="Discord">
  </a>
</p>

> **Questions, bugs, or feedback?** Join the [Discord server](https://discord.gg/zmtkYkhSM4) — it's the fastest way to get help.

## Installation

See the [installation guide](https://baras-app.github.io/getting-started/installation/) on the official website to install a release version and view documentation and features.

## Platform Support

| Platform      | Status                   |
| ------------- | ------------------------ |
| Windows 10/11 | ✔️ Native                |
| Linux         | ✔️ X11, Wayland Native   |
| MacOS         | 🟡 Native (experimental) |

A Nix flake is available [here](https://github.com/Axiaaa/baras-flake).

## Building from Source

### Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain)
- `wasm32-unknown-unknown` target: `rustup target add wasm32-unknown-unknown`
- [Dioxus CLI](https://dioxuslabs.com/): `cargo install dioxus-cli` (use the latest release; older versions can cause build issues)
- [Tauri CLI](https://v2.tauri.app/): `cargo install tauri-cli`
- [just](https://github.com/casey/just) command runner (optional, for convenience commands)

#### Linux Dependencies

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

### Development

Build the parse-worker sidecar, then start the Tauri dev server with hot-reload:

```
just dev
```

This runs `cargo tauri dev` with the frontend served on `localhost:1420`.

`just dev` keeps its settings, history and caches in a separate `baras-dev` config directory (set through
`BARAS_CONFIG_DIR`), so it can run beside an installed copy without touching it. `just dev-seed` copies your installed
settings, definitions and characters into it; `just dev-live` runs against the installed copy's directory instead.

Before opening a pull request, `just lint` and `just test` run the same checks as CI.

### Release Build

Build the parse-worker sidecar and bundle platform-specific artifacts:

```
just bundle
```

There is no cross-platform compilation, the file type produced depends on your operating system:

- **Linux**: AppImage and `.deb` in `target/release/bundle/`
- **Windows**: NSIS installer in `target/release/bundle/nsis/`
- **macOS**: `.dmg` in `target/release/bundle/dmg/`

**Note:** You will receive an error message informing you that the compiled application is unsigned. This does not prevent the application from running.

### Manual Steps

If not using `just`, the parse-worker sidecar must be built and placed before the Tauri build:

```bash
# 1. Build the parse-worker
cargo build --release -p baras-parse-worker

# 2. Copy to Tauri's sidecar binaries directory with the target triple suffix
mkdir -p app/src-tauri/binaries
cp target/release/baras-parse-worker app/src-tauri/binaries/baras-parse-worker-<TARGET_TRIPLE>
#   Linux:   baras-parse-worker-x86_64-unknown-linux-gnu
#   Windows: baras-parse-worker-x86_64-pc-windows-msvc.exe
#   macOS:   baras-parse-worker-aarch64-apple-darwin

# 3. Build the app (the release config bundles the parse-worker; without it the app ships without one)
cd app && cargo tauri build --config "$PWD/src-tauri/tauri.release.conf.json"
```

### Validate Definitions

> **Deprecated.** This tool drives timers with its own copy of the app's loop and drifts from it.
> Check timers in the app instead: Data Explorer → Replay → Timers.

The `baras-validate` CLI tool replays combat logs against encounter definitions:

```
cargo run --bin baras-validate -- --boss revan --log test-log-files/operations/hm_tos_revan.txt
```

## Configuration

Application configuration directories are stored in:

- **Windows**: `%APPDATA%\baras\`
- **Linux/macOS**: `~/.config/baras/`

- `config.toml` - the primary configuration file saving global settings and overlay profiles
- `encounters` - timer definitions for bosses. Adding a file in the same format will load it into the app.
- `effects` - definitions for effects

## Disclaimer

BARAS is a fan-made project and is not affiliated with, endorsed by, or connected to Electronic Arts Inc., Broadsword Online Games Inc., or Lucasfilm Ltd.

Star Wars: The Old Republic and all related properties, including logos, character names, and game assets, are trademarks or registered trademarks of Lucasfilm Ltd. and/or Electronic Arts Inc.

BARAS is free and open source. Game icons, datamined game data, audio clips, fonts and icon sets are the property of
their respective owners and are not covered by the BARAS licenses.

## License

- Source code: [GPL-3.0-or-later](LICENSE.txt). Releases before the switch remain available under [MIT](LICENSES/MIT.txt).
- Encounter and effect definitions: [CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt)
- Third-party assets: see [NOTICE.md](NOTICE.md)
