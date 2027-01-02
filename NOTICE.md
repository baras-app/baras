# Licensing Notice

## BARAS source code

Copyright (c) 2025 The BARAS Authors.

The BARAS source code is licensed under the GNU General Public License v3.0 or later ([LICENSE.txt](LICENSE.txt)).
Releases before the license change were published under the MIT License ([LICENSES/MIT.txt](LICENSES/MIT.txt));
those releases remain available under MIT.

## Encounter and effect definitions

The hand-written definitions in `definitions/encounters/` and `definitions/effects/` are licensed under
Creative Commons Attribution-ShareAlike 4.0 ([LICENSES/CC-BY-SA-4.0.txt](LICENSES/CC-BY-SA-4.0.txt)).
Reuse requires attribution to BARAS and distribution under the same license.

## Building on BARAS

- **Running `baras-cli` from your own program** asks nothing of you. What it writes is yours, and so is your program,
  open or closed.
- **Passing on the definitions**, changed or not, means passing them on under CC BY-SA 4.0 with credit to BARAS. That
  is why they are licensed apart from the code: improvements to boss and effect definitions stay shared.
- **Changing the BARAS code** and passing on the result means publishing your changes under the GPL. Sending them
  upstream is the easy way to do that.

## Third-party assets: NOT covered by the BARAS licenses

The following files are not part of the BARAS source code and are not licensed under GPL-3.0 or CC BY-SA 4.0.
All rights remain with their respective owners.

**Star Wars: The Old Republic game assets**, property of Electronic Arts Inc., Broadsword Online Games Inc.
and/or Lucasfilm Ltd., included for identification and interoperability only:

- Class, discipline, faction, role and crew skill icons: `crates/baras-overlay/assets/class/`, `crates/baras-overlay/assets/discipline/`,
  `crates/baras-overlay/assets/role/`, `app/assets/icons/class/`, `app/assets/icons/discipline/`, `app/assets/icons/faction/`,
  `app/assets/icons/crew/`
- Datamined game data: `assets/game-data/` and the game data values embedded in
  `crates/baras-engine/src/game_data/` (the generating code is BARAS source)

**Audio** in `assets/sounds/` and `assets/mechanic-sounds/`:

- Text-to-speech voice clips, created by Keetsune and provided to BARAS with permission
- Star Wars film audio clips, property of Lucasfilm Ltd.
- Countdown voices taken from Starparse

**Fonts and icon sets** under their own licenses:

- Inter (`crates/baras-overlay/assets/fonts/`): SIL Open Font License 1.1 ([LICENSES/OFL-1.1-Inter.txt](LICENSES/OFL-1.1-Inter.txt))
- Barlow Condensed (`crates/baras-overlay/assets/fonts/`): SIL Open Font License 1.1 ([LICENSES/OFL-1.1-BarlowCondensed.txt](LICENSES/OFL-1.1-BarlowCondensed.txt))
- Font Awesome (`app/assets/fontawesome/`): see [app/assets/fontawesome/LICENSE.txt](app/assets/fontawesome/LICENSE.txt)

## Disclaimer

BARAS is a fan-made project and is not affiliated with, endorsed by, or connected to Electronic Arts Inc.,
Broadsword Online Games Inc., or Lucasfilm Ltd. Star Wars: The Old Republic and all related properties are
trademarks or registered trademarks of Lucasfilm Ltd. and/or Electronic Arts Inc.
