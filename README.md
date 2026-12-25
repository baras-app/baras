<p align="center">
  <img src="docs/images/app-icon.png" alt="BARAS icon" width="130">
</p>

<h1 align="center">BARAS</h1>

<p align="center">
  <b>Battle Analysis and Raid Assessment System</b><br>
  A free combat log parser and overlay suite for Star Wars: The Old Republic
</p>

<p align="center">
  <a href="https://baras-app.github.io/#install"><b>Download</b></a> &nbsp;&middot;&nbsp;
  <a href="https://baras-app.github.io">Website</a> &nbsp;&middot;&nbsp;
  <a href="https://baras-app.github.io/guides/">Guides</a> &nbsp;&middot;&nbsp;
  <a href="https://discord.gg/zmtkYkhSM4">Discord</a> &nbsp;&middot;&nbsp;
  <a href="docs/CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <img src="docs/images/screenshot-overview.jpg" alt="The BARAS overview of an Apex Vanguard kill, with each player's damage, healing and threat above a DPS chart" width="860">
</p>

## Just want to use it?

**[Download BARAS from the website](https://baras-app.github.io/#install).** It has the installer for your system and
the setup steps. You don't need anything from this page.

- **Need help?** Check the [FAQ](https://baras-app.github.io/#faq) or ask on [Discord](https://discord.gg/zmtkYkhSM4).
- **Found a bug?** Tell us on Discord or [open an issue](https://github.com/baras-app/baras/issues).
- **What's new?** Read the [changelog](https://baras-app.github.io/changelog/).

## Want to build something?

**[Start with the contributing guide](docs/CONTRIBUTING.md).** It covers setup, how the code fits together and where new
features go. Timer fixes, new overlays and other improvements are all welcome.

Have your own idea for an interface? You can build it on the BARAS engine and skip writing a parser and timer system.
See [Bring your own UI](docs/CONTRIBUTING.md#bring-your-own-ui), and [format.md](docs/format.md) for the data you get.

## What it does

- **Overlays:** more than 30, for metrics, boss timers, raid frames, effects, cooldowns and more
- **Boss timers:** built in for operations and some flashpoints, and you can edit them or make your own
- **Analysis:** damage, healing, rotations, death recaps and a replay of the fight on the map
- **History:** pulls, raid summaries, PvP matches and dummy parses
- **Streaming:** show your overlays in OBS as a browser source

## Platform support

| Platform      | Status                    |
| ------------- | ------------------------- |
| Windows 10/11 | ✔️ Native                 |
| Linux         | ✔️ X11, Wayland Native    |
| macOS         | ✔️ Native (Apple Silicon) |

Reading player names from the raid frames is not available on macOS. For Nix, there is a community
[flake](https://github.com/Axiaaa/baras-flake).

## Disclaimer

BARAS is a fan-made project and is not affiliated with, endorsed by, or connected to Electronic Arts Inc., Broadsword Online Games Inc., or Lucasfilm Ltd.

Star Wars: The Old Republic and all related properties, including logos, character names, and game assets, are trademarks or registered trademarks of Lucasfilm Ltd. and/or Electronic Arts Inc.

BARAS is free and open source. Game icons, datamined game data, audio clips, fonts and icon sets are the property of
their respective owners and are not covered by the BARAS licenses.

## License

- Source code: [GPL-3.0-or-later](LICENSE.txt). Releases before the switch remain available under [MIT](LICENSES/MIT.txt).
- Encounter and effect definitions: [CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt)
- Third-party assets: see [NOTICE.md](NOTICE.md)
