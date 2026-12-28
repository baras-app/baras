# SWTOR game reference

Game terms and rules BARAS relies on, for contributors and the AI tools they use. SWTOR is not World of
Warcraft: if a mechanic is not stated here, in the encounter definitions or in game data, do not assume it exists.

## Not WoW

- **Targeting:** tab target only. No hover targeting, mouseover or focus casting; do not
  assume WoW UI features exist. A friendly ability used
  with an enemy targeted lands on the caster.
- **Global cooldown:** 1.5s base, shortened by Alacrity for players. Bosses and most NPCs have a base 1.5s GCD, though there are some exceptions.
  Actions take place on a 0.1s grid, which roughly corresponds to the server's tick rate. Exact timestamps in the logs are stochastic due to network code, latency, and other game-engine factors.
- **Resources:** each class has its own (Force, Rage/Focus, Energy, Heat, Ammo). No mana.
- **Specs:** called Disciplines, chosen within a Combat Style. Disciplines have talent choices,
  one of three per pick. The log does not show which talents a player chose.
- **Factions:** Republic and Empire classes are mirrors: the same kit under different
  ability names and IDs.
- **Difficulties:** Story, Veteran, Master. Temple of Sacrifice, The Ravagers and R-4 Anomaly have
  no Master mode, although game data has leftover branches for it. No LFR, Mythic+, keystones or weekly affixes.
- **Group sizes:** operations are 8 or 16 players, flashpoints 4. No flexible raid size.
- **Revives:** the in-combat revive has a 5 minute cooldown on the healer who casts it. It is
  not a group-wide lockout.
- **Addons:** the game has no addon API. External tools only see the combat log and the
  screen; they cannot read cooldowns, positions or boss health directly from the client.
- **Logs:** a boss's casts are not logged by every player in multi-boss fights.

## Basics

Roles are tank, healer and DPS, set by Discipline. Each row is an Empire style and its
Republic mirror, with Disciplines in matching order.

| Combat Style (Empire / Republic) | Tank                            | Healer                   | DPS                                                                             |
| -------------------------------- | ------------------------------- | ------------------------ | ------------------------------------------------------------------------------- |
| Juggernaut / Guardian            | Immortal / Defense              |                          | Vengeance / Vigilance, Rage / Focus                                             |
| Marauder / Sentinel              |                                 |                          | Annihilation / Watchman, Carnage / Combat, Fury / Concentration                 |
| Assassin / Shadow                | Darkness / Kinetic Combat       |                          | Deception / Infiltration, Hatred / Serenity                                     |
| Sorcerer / Sage                  |                                 | Corruption / Seer        | Lightning / Telekinetics, Madness / Balance                                     |
| Powertech / Vanguard             | Shield Tech / Shield Specialist |                          | Pyrotech / Plasmatech, Advanced Prototype / Tactics                             |
| Mercenary / Commando             |                                 | Bodyguard / Combat Medic | Arsenal / Gunnery, Innovative Ordnance / Assault Specialist                     |
| Operative / Scoundrel            |                                 | Medicine / Sawbones      | Concealment / Scrapper, Lethality / Ruffian                                     |
| Sniper / Gunslinger              |                                 |                          | Marksmanship / Sharpshooter, Engineering / Saboteur, Virulence / Dirty Fighting |

In code, discipline keys are in `assets/game-data/discipline_ids.csv`. Vanguard is `specialist.*`
there, and Pyrotech is `powertech.firebug`.

- **Raid makeup:** 8-player is 2 tanks, 2 healers, 4 DPS. 16-player is usually 2 tanks (sometimes
  3), 4 healers, the rest DPS. Groups change the makeup to suit the fight.
- **Jargon:** SM / HM / NiM = Story / Veteran / Master. DCD = defensive cooldown. Pull = one
  attempt, combat start to combat end. Wipe = failed pull. Enrage = time limit on a boss.
  Parse = a damage or healing result, often on a training dummy.
- **Combat stealth:** Force Cloak only takes the player out of combat outside group content. In group
  content they stay in combat.

## Content

Boss mechanics are not repeated here: see `definitions/encounters/`. Bosses are listed
in the order of their definition file.

| Operation                                                   | Bosses                                                                                 |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Eternity Vault                                              | XRR-3, Gharj, Pylons, Infernal Council, Soa                                            |
| Karagga's Palace                                            | Bonethrasher, Jarg & Sorno, Foreman Crusher, G4-B3, Karagga                            |
| Explosive Conflict                                          | Zorn & Toth, Firebrand & Stormcaller, Vorgath, Kephess                                 |
| Terror From Beyond                                          | Writhing Horror, Dread Guard, Operator IX, Kephess the Undying, The Terror From Beyond |
| Scum and Villainy                                           | Dash'Roode, Titan 6, Thrasher, Operations Chief, Olok, Cartel Warlords, Styrak         |
| The Dread Fortress                                          | Nefra, Draxus, Grob'thok, Corruptor Zero, Brontes                                      |
| The Dread Palace                                            | Bestia, Tyrans, Calphayus, Raptus, Dread Council                                       |
| The Ravagers                                                | Sparky, Bulo, Torque, Master & Blaster, Coratanni                                      |
| Temple of Sacrifice                                         | Malaphar, Sword Squadron, Underlurker, Revanite Commanders, Revan                      |
| Gods from the Machine                                       | Tyth, Aivela & Esne, Nahut, Scyva, Izax                                                |
| Dxun                                                        | Red, Lights Out, According To Plan, Trandoshans, Huntmaster, Apex Vanguard             |
| R-4 Anomaly                                                 | IP-CPT, Watchdog, Lord Kanoth, Hallway, Lady Dominique                                 |
| Children of Nul (live since 8.0; Story and Veteran defined) | Kenox Oro, Force Experiment V-0R, Engine Antechamber, Vunsilla Akossa                  |

- **Short names:** EV, KP, EC, TFB, SnV, DF, DP, Rav, ToS, Gods, Dxun, R4.
- **Legacies:** the operations from EC through DP: EC, TFB, SnV, DF, DP.
- **Hardmares:** HM Rav, HM ToS, HM Gods, HM Dxun.
- **Timer (raid sense):** an achievement run clearing an operation within a time limit, which gives
  that character a title. Not the same as a BARAS timer (a countdown from a definition).
- **Bonus bosses:** Hateful Entity (SnV), Dreadful Entity (TFB). Most flashpoints have an option bonus boss on master difficulty.
- **Orbital Core:** 4-player content that has a unique instance type with no difficulty logged.
- **Lair bosses:** The Eyeless, Xenoanalyst II, Mutated Geonosian Queen, Colossal Monolith,
  Golden Fury, Propagator Core XR-53. World (open-world) bosses are separate.
- **Uprisings:** short group content, one file each in `definitions/encounters/uprisings/` treated identical to flashpoints for logging purposes.
- **Flashpoints:** one file each in `definitions/encounters/flashpoints/`.

## Combat log

- **Header:** a log starts with `AreaEntered`. One that does not comes from a crash or disconnect
  where the character never left the area.
- **Encoding:** Windows-1252, not UTF-8.
- **Boss casts:** in multi-boss fights a player only logs a boss's casts after casting on or
  focus-targeting it. Use signals everyone logs.
- **Talents:** not logged.
- **Revives:** `RECENTLY_REVIVED` means a medcenter revive only when applied at full HP to a dead
  player. It is also used for safe-fall grace and on death. In-combat revives do not apply it.
- **Interrupts:** a player interrupting a cast logs `AbilityInterrupt` with the interrupted
  ability's id. NPCs log their own dropped casts too, so check the source starts with `@`.
- **Taunt-like fixates:** "boss fixates on you" effects log the player as source, boss as target.
- **Blank source:** a `RemoveEffect` with source `[]` means the NPC despawned.
- **Game data vs log:** datamined values do not map 1:1 to the log. Classify with data, measure
  timings from parses.

## Already implemented

Check here before building or rescanning. Paths are under `crates/baras-engine/src/` unless noted.

| Game concept                                 | Where                                                                                             |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Log parsing                                  | `log/`                                                                                            |
| Combat start/end, deaths, revives            | `session/`, `fight/lifecycle/`, `fight/roster/`, `fight/revives/`                                 |
| Boss phases, counters, challenges            | `fight/mechanics/`, `fight/challenges/`                                                           |
| Boss timers, reactive forecasts              | `timers/`, `timers/reactive/`                                                                     |
| Buffs, DoTs, cooldowns                       | `effects/`, definitions in `definitions/effects/`                                                 |
| Alacrity and GCD                             | `effects/alacrity.rs`, `game_data/off_gcd_abilities.rs`, `crates/baras-analysis/src/query/gcd.rs` |
| Shield absorbs                               | `fight/shielding/`, `game_data/shield_absorbs.rs`                                                 |
| Mirror abilities                             | `game_data/mirror_abilities.rs` (generated)                                                       |
| Taunts, interrupts, raid debuffs, DCDs       | `game_data/` (`taunt_effects`, `interrupt_abilities`, `raid_debuffs`, `defensive_cooldowns`)      |
| Threat, death recap, rotation, uptime        | `crates/baras-analysis/src/query/`                                                                |
| Bosses and difficulties by NPC id            | `game_data/` (`bosses`, `raids`, `world_bosses`)                                                  |
| Lockouts, character roster                   | `crates/baras-core/src/characters/`                                                               |
| Pull history, PvP, dummy parses, patch dates | `crates/baras-core/src/history/`, `game_data/patches.rs`                                          |
| Raid frame player assignment                 | `crates/baras-raid-ocr/`                                                                          |
| Parsely upload and ratings                   | `app/src-tauri/src/service/`                                                                      |
