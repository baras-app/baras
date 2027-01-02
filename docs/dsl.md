# Definition files

BARAS learns about bosses and effects from TOML files. This page is the reference for writing them.

- **Encounter files** describe an area and its bosses: phases, counters, timers, challenges. They live in
  `definitions/encounters/`.
- **Effect files** describe buffs, debuffs, DoTs, HoTs and cooldowns. They live in `definitions/effects/`.

The two are separate systems. An effect cannot use a phase, and a boss timer cannot use an effect's definition.

The types behind this page are in `crates/baras-types/src/dsl/` and `crates/baras-engine/src/effects/definitions/config.rs`. If this page and the code
disagree, the code is right; please report it. For how the engine uses all this, read [how-it-works.md](how-it-works.md).

Contents: [first example](#your-first-change) · [checking](#check-your-file) · [versions](#file-versions) ·
[your own files](#your-own-files) · [areas](#areas) · [bosses](#bosses) · [entities](#entities) ·
[shared pieces](#shared-pieces) · [triggers](#triggers) · [conditions](#conditions) · [phases](#phases) ·
[counters](#counters) · [timers](#timers) · [challenges](#challenges) · [effects](#effects) ·
[silent mistakes](#mistakes-that-fail-silently)

## Your first change

This adds a counter, two phases and an alert to Grob'thok in The Dread Fortress. BARAS ships that boss in
`definitions/encounters/operations/the_dread_fortress.toml`. You don't edit that file. You write a small file of your own
that lies on top.

**1. Create the file** in your user folder, with any name you like. Its `[area]` says what it is about.

For the app, the user folder is `~/.config/baras/definitions/encounters/` on Linux,
`%APPDATA%\baras\definitions\encounters\` on Windows and `~/Library/Application Support/baras/definitions/encounters/` on
macOS. For `baras-cli` it is the folder you pass with `--user-definitions`. A file such as `the_dread_fortress_custom.toml` there holds what you changed in the app's Encounter
Builder. You can add to it or make another file beside it.

**2. Add this:**

```toml
version = 1

[area]
name = "The Dread Fortress"
area_id = 137438993402

[[boss]]
id = "grobthok"

[[boss.counters]]
id = "my_pipe_smashes"
name = "Pipe Smashes"
increment_on = { type = "ability_cast", abilities = [3307601559289856] }

[[boss.phases]]
id = "my_first_half"
name = "First Half"
start_trigger = { type = "combat_start" }

[[boss.phases]]
id = "my_second_half"
name = "Second Half"
start_trigger = { type = "boss_hp_below", hp_percent = 50.0, selector = [
  "Grob'thok, Who Feeds The Forge",
] }

[[boss.timer]]
id = "my_late_pipe_smash"
name = "Late Pipe Smash"
trigger = { type = "counter_changes", counter_id = "my_pipe_smashes" }
conditions = [{ type = "phase_active", phase_ids = ["my_second_half"] }]
is_alert = true
alert_text = "Pipe Smash"
```

**3. What it does.**

- `id = "grobthok"` says which bundled boss this belongs to. Everything in the bundled file stays.
- The counter goes up by one each time the boss casts Pipe Smash. It starts at 0 on every pull.
- The fight starts in First Half. When the boss drops to 50%, Second Half begins.
- The alert fires when the counter changes, but only in Second Half.
- The ability id comes from the bundled file. **Never guess an id.** Copy it from a bundled definition, from the app's
  combat log view with ids turned on, or from a log line, where it is the number in `{ }` after the ability's name.
- Start your own ids with something of yours, such as `my_`. An item with an id that exists in the bundled file changes that item.

**4. Check it.** See the next section.

## Check your file

```text
baras-cli check my_grobthok.toml
```

Many mistakes don't stop a file from loading. A misspelled field is skipped, and a trigger in the wrong place never fires.
`check` finds them. It prints one line per problem, as `file:line: level[code] item: message`:

- fields that don't exist, with a suggestion
- references to a phase, counter, timer or entity that doesn't exist, in timers, phases, counters, challenges and entities,
  and ids used twice
- triggers that do nothing where they are used, and empty lists
- fields that are ignored in a file for a bundled area
- names in `reset` that are no field, and entities without `ids`
- numbers of seconds that can't be used: negative, `nan`, `inf` or above 1,000,000,000. Only `adjust_duration_secs` and the
  `value` of `timer_time_remaining` may be negative

References are looked up in everything the boss has, so yours may point at bundled items. If you have several files for an
area, check their folder, not one file. For a bundled
boss it also says what your file changes, for example `merged into grobthok: +1 counter`. The app runs the same check on your
files and shows what it finds in the Encounter Builder.

`check` does not read a log, so it cannot say whether an item ever fires. Try your file on one:

```text
baras-cli parse <combat log> --out out --with fights,signals --user-definitions <user folder>
baras-cli timers <combat log> --fight <n> --user-definitions <user folder>
baras-cli live --replay <combat log> --speed 10 --user-definitions <user folder>
```

`out/signals.ndjson` then has every phase and counter that changed, and `live` prints the timers and alerts
([format.md](format.md) describes both). That is the best test there is: a phase that never comes is wrong, whatever the file
looks like.

`baras-cli schema encounter` and `baras-cli schema effect` print a JSON Schema, which many editors use for completion.

## File versions

A file names the version of the format it was written for, above the first `[table]`. Without that line it is read as
version 1.

```toml
version = 1
```

- A file with a newer version than the engine knows is refused with a clear message. It is never renamed or overwritten.
- The version goes up when a field is renamed or removed, when a trigger type is added, and when a new field makes
  something fire less often. An older engine would skip that field and fire too often.
- Encounter files and effect files count their versions separately.

## Your own files

### Encounters

Your files lie on top of the bundled ones and change only what they name. Nothing you write hides the rest of a bundled
area, boss or timer, so later fixes to it still reach you.

A file belongs to the area whose `area_id` it has. Its name and subfolder don't matter, and an area can have several files.
They are read in path order, those named `_custom` last because the app saves into them, and where two change one field the
later one counts. Older files of the app have no `[area]`:
one named `<bundled name>_custom.toml` is still found by that name. Code: `crates/baras-engine/src/dsl/layers.rs`.

| In your file | What happens |
| --- | --- |
| A boss id that exists | Changes that boss |
| A new boss id, with a `name` | Added as a new boss |
| A new boss id without a `name` | Skipped, as it is most likely a typo |
| Timer, counter, phase, challenge or entity that exists | Changes only the fields you name |
| A new one | Added after the bundled ones. It must be complete |
| Any other field of the boss, such as `notes` or `enabled` | Changes that field |
| The `name` of a bundled boss, and the rules in `[area]` | Ignored. History and preferences are kept under the name |

An entity is known by its `name`, everything else by its `id`. This makes one bundled timer shorter and takes its
`cancel_trigger` away:

```toml
[[boss.timer]]
id = "some_bundled_timer"
duration_secs = 14.0
reset = ["cancel_trigger"]
```

- To clear a bundled field, list it in `reset`. In `audio` it is `reset = ["audio.file"]`.
- `audio` is merged field by field. Every other field is replaced whole, lists included.

Colors, sounds, text and which overlay a timer uses are better set in the app. It stores those apart from the definition.

An entry with a mistake is skipped alone: a bundled timer then runs as it comes, and the rest of your file still counts. Only
a file that isn't valid TOML is skipped whole. The app's editors show what was skipped and why, and saving in the app keeps
such entries in the file. In Rust, that is `Encounters::problems()` and `Effects::problems()`.

For an area BARAS doesn't have, a file works the same way: give it an `[area]` with the `area_id`.

### Effects

In the app, your effects are in `definitions/effects.toml`, beside that `encounters` folder, with `version = 3` at the top. An entry whose
`id` is a bundled effect changes only the fields it names, with `reset` to clear one, as in encounters.

An entry with a new id is a complete effect of your own. If the file has a mistake, none of it is used until you fix it. BARAS
shows the error and does not change the file. An entry with a mistake in one of its fields is skipped alone.

The app converts an older file once, after a copy next to it (`effects.toml.v2.bak`). Every bundled effect you had changed becomes
an effect of your own with a new id, and the bundled one is switched off.

Other programs read `effects.toml` in the same way: `Effects::and_folder` in Rust, and `baras-cli --user-definitions` with the
folder it is in. They never write to it. Code: `crates/baras-engine/src/effects/definitions/user_overrides.rs`.

## Areas

```toml
[area]
name = "The Dread Fortress"
area_id = 137438993402
area_type = "operation"
```

| Field | Meaning |
| --- | --- |
| `name` | Required. For display; matching uses the id |
| `area_id` | The game's id for the area, from the line that logs entering it. `id` also works |
| `area_type` | `operation` (default), `flashpoint`, `uprising`, `lair_boss`, `training_dummy`, `open_world` |
| `timed_run_minutes`, `timed_run_title` | Time limit and title of a timed run |
| `timer_start` | Starts the run timer when a position is reached: `position` (required), `difficulties` |
| `combat_end` | Ends a trash fight that the game keeps open, see below |

A file without `area_id` is not used, except the training dummy file, which applies where nothing else does.

`[area.combat_end]` is for trash that never leaves combat because some NPCs are left alive. The fight ends when everything in
`final_kills` is dead and only NPCs from `lingering` remain. Both are lists of NPC ids. `difficulties` limits it.

## Bosses

```toml
[[boss]]
id = "grobthok"
name = "Grob'thok, Who Feeds The Forge"
difficulties = ["story", "veteran", "master"]
```

| Field | Meaning |
| --- | --- |
| `id` | Required. Must be unique; everything else refers to it |
| `name` | Shown to the player |
| `enabled` | Default `true`. When `false`, the boss is not detected and its timers don't load |
| `difficulties` | Where this boss exists. Empty = everywhere |
| `entities` | The NPCs of the fight, see [Entities](#entities) |
| `phases`, `counters`, `timer`, `challenges` | See below. **The key is `timer`, not `timers`** |
| `notes` | Text for the notes overlay |
| `maps`, `map_pages` | Map images for the replay |
| `parsely_slug` | The boss's name in Parsely links |
| `is_final_boss` | Killing it stops the operation timer |
| `is_optional_boss` | Not needed for a full clear |
| `unexplained_deaths_are_stuck` | Deaths with no visible cause are counted as `/stuck` |

**How a boss is found.** When an entity that triggers the encounter appears in combat, that boss becomes active. It does not
change again during the fight. For a boss that can't be told apart by its NPCs, `encounter_trigger` names an event instead.
It is only tried when no entity matched. With `encounter_trigger_fallback_secs`, the match waits that many seconds for a
better one.

**What counts as a kill.** By default, every entity with `is_kill_target = true` has to die. For other endings:

| Field | Meaning |
| --- | --- |
| `victory_trigger` | The pull is a kill only if this fired. Kill targets no longer decide |
| `victory_trigger_difficulties` | Where the trigger applies. Empty = everywhere |
| `victory_conditions` | All must be true when the trigger is judged |
| `wipe_revokes_victory` | If nobody is left standing it is a wipe, even if the trigger fired |
| `hold_combat_until_victory` | Leaving combat does not end the pull. Needs a `victory_trigger` |

## Entities

```toml
[[boss.entities]]
name = "Grob'thok, Who Feeds The Forge"
ids = [3302567857618944, 3302559267684352, 3273929015689216, 3302563562651648]
is_boss = true
is_kill_target = true

[[boss.entities.hp_markers]]
hp_percent = 97.0
label = "Adds"
```

| Field | Default | Meaning |
| --- | --- | --- |
| `name` | required | Your name for it, used by selectors |
| `ids` | empty | NPC ids. The same boss often has one per difficulty and group size: list them all |
| `is_boss` | `false` | Damage to it is boss damage |
| `triggers_encounter` | as `is_boss` | Its appearance activates the boss |
| `is_kill_target` | `false` | Has to die for a kill |
| `show_on_hp_overlay` | as `is_boss` | Shown on the boss health overlay |
| `hp_markers` | empty | Marks on its health bar: `hp_percent`, `label`, and optional limits |
| `shields` | empty | Shields it can have, see below |
| `single_instance` | `false` | Only one can exist. A second one means the boss was reset |
| `pushes_at` | none | Health percent at which it leaves the fight |
| `can_return` | `true` | Whether it comes back after that |

Limits on `hp_markers` are `difficulties`, `group_size` and `conditions`.

A shield has `label`, `start_trigger`, `end_trigger`, `total` and optionally `icon_ability_id`. If its size depends on the
difficulty, add `hp = [{ difficulties = [...], group_size = 16, total = ... }]`. The first entry that fits is used, then
`total`. An entry with a mistake in it is skipped without a message.

## Shared pieces

### Difficulties

`story`, `veteran` and `master`, or with a group size: `veteran_8`, `veteran_16`, `veteran_4`. An empty list means all.

### Ids and names

Lists of abilities, effects and entities take numbers and text: `abilities = [3307601559289856]` or
`abilities = ["Pipe Smash"]`. A number is an id. Text is a name, and upper and lower case don't matter.

**Use ids for abilities and effects.** A name only matches logs in your language. For entities, a name from this boss's
`entities` is fine: it stands for the ids listed there, in every language.

### Who: source and target

| Value | Matches |
| --- | --- |
| `any` | Everyone (default) |
| `local_player` | The player who wrote the log |
| `other_players` | Every other player |
| `any_player` | Every player. `group_members` is the old name |
| `any_friendly_player`, `any_enemy_player` | By side in PvP. In PvE every player is friendly and no player is an enemy |
| `any_companion`, `any_player_or_companion` | Companions |
| `any_except_local` | Everyone except the local player, NPCs included |
| `current_target` | What the local player has targeted |
| `boss` | Entities with `is_boss` |
| `npc_except_boss` | All other NPCs |
| `any_npc` | Every NPC |
| `{ selector = ["Name", 123] }` | These entities |

### Position

Some triggers take `position`, a list that must all be true:

```toml
position = [
  { entity = "source", axis = "x", op = "gt", value = 120.0 },
  { entity = "source", axis = "y", op = "between", min = -5.0, max = 5.0 },
]
```

`entity` is `source` or `target`. `axis` is `x`, `y`, `z`, `facing`, `x_minus_y` or `x_plus_y`. `op` is `gt`, `gte`, `lt`, `lte`
or `between`. If the position is not known, the trigger does not fire.

## Triggers

A trigger is something that happens at one moment. It is a table with a `type`:

```toml
trigger = { type = "effect_applied", effects = [3294703772500224], target = "local_player" }
```

### What each trigger does

"Empty list" says what happens when the list is empty or left out.

| Type | Fires when | Fields | Empty list |
| --- | --- | --- | --- |
| `combat_start` | The pull starts | | |
| `combat_end` | The fight is over | | |
| `time_elapsed` | This long into the pull | `secs` | |
| `ability_cast` | Someone uses an ability | `abilities`, source, target, position | never fires |
| `effect_applied` | An effect is applied | `effects`, source, target, position | never fires |
| `effect_removed` | An effect ends | `effects`, source, target, position | never fires |
| `damage_taken` | A hit lands | `abilities`, `mitigation`, source, target, position | **any ability** |
| `damage_dealt` | The same as `damage_taken` | the same | **any ability** |
| `healing_taken` | A heal lands | `abilities`, source, target, position | never fires |
| `threat_modified` | Threat changes, taunts included | `abilities`, `threat_value`, source, target | **any ability** |
| `boss_hp_below` | Health drops past a value | `hp_percent`, `selector` | **any entity of the boss** |
| `boss_hp_above` | Health rises past a value | `hp_percent`, `selector` | **any entity of the boss** |
| `npc_appears` | An NPC is first seen | `selector`, position | never fires |
| `entity_death` | Something dies | `selector`, position | **any death, players too** |
| `target_set` | An NPC picks a target | `selector` (the NPC), `target` | **anyone** |
| `phase_entered`, `phase_ended` | A phase starts or ends | `phase_id` | |
| `any_phase_change` | Any phase starts | | |
| `counter_reaches` | A counter arrives at a value | `counter_id`, `value` | |
| `counter_changes` | A counter changes | `counter_id` | |
| `timer_started`, `timer_expires`, `timer_canceled` | Another timer does this | `timer_id` | |
| `any_of` | Any of several triggers fires | `conditions`, a list of triggers | never fires |
| `never`, `manual` | Never | | |

Seven more exist only for [effect modifiers](#modifiers): `cast_canceled`, `healing_dealt`, `stacks_changed`,
`self_stacks_changed`, `resource_spent`, `killing_blow` and `target_died`. `combat_end` works there too.

Details that matter:

- **Health triggers fire on crossing.** A boss first seen at 40% does not cross 50%.
- **`npc_appears` fires for every copy.** Four adds with one id fire it four times. It skips corpses from the pull before,
  and never fires for an NPC first seen before the boss is detected: use `combat_start` for those.
- **`counter_reaches` fires on arriving.** A counter that stays at the value does not fire again.
- **`damage_taken` counts any hit,** also ones that were missed or absorbed. `mitigation` narrows it to a list of results:
  `hit`, `miss`, `parry`, `dodge`, `immune`, `resist`, `deflect`, `shield`, `absorbed`, `cover`, `reflected`.
- **`source` and `target` go on each trigger inside an `any_of`,** not on the `any_of`.
- **A boss's casts are not in every log.** In a fight with several bosses, a player only logs the ones they attacked or
  focused. For a phase, use health or an add appearing, or put one of those in an `any_of` beside the cast.

### Where each trigger works

A trigger in a place marked "no" loads without an error and never fires.

| Type | Timer | Counter | Phase start | Phase end | Victory | Shield | Effect |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `combat_start` | yes | no (1) | first phase | no | no | no | no |
| `combat_end` | no | no (1) | no | no | yes | no | no |
| `time_elapsed` | yes | no | yes | no | no | no | no |
| `ability_cast`, `effect_applied`, `effect_removed` | yes | yes | yes | yes | yes | yes | yes |
| `damage_taken`, `healing_taken` | yes | yes | yes | yes | yes | yes | yes |
| `damage_dealt` | yes | yes | yes | yes | yes | yes | no |
| `threat_modified` | yes | yes | yes | yes | yes | yes | no |
| `boss_hp_below` | yes | yes | yes | yes | yes | yes | no |
| `boss_hp_above` | yes | yes | yes | yes | yes | yes | no |
| `npc_appears`, `entity_death` | yes | yes | yes | yes | yes | yes | no |
| `target_set` | yes | yes | yes | yes | yes | yes | no |
| `phase_*`, `any_phase_change`, `counter_*` | yes | yes | yes | yes | yes | yes | no |
| `timer_*` | yes | yes | yes | yes | no | yes | no |
| `any_of` | yes | yes | yes | yes | yes | yes | no |

1. Counters are fresh on every pull, so they need neither. `combat_end` is the default of `reset_on` and can be left there.
   For a starting value, use `initial_value`.

"Timer" is the `trigger` field. `encounter_trigger` takes `ability_cast`, `effect_applied`, `effect_removed`, `damage_taken`
and `threat_modified`.

## Conditions

A condition is something that is true or false right now. It decides whether a trigger may fire. Timers, phases,
`hp_markers`, `victory_conditions`, effects, their modifiers and alerts take a list, and all of it must be true. Effects only read
`talent`, `gear`, `discipline`, `effect_active`, `effect_stacks`, `ability_used` and `health`, also inside `all_of`, `any_of`
and `not`.

| Type | True when | Fields |
| --- | --- | --- |
| `phase_active` | The fight is in one of these phases | `phase_ids` |
| `counter_compare` | A counter compares to a number | `counter_id`, `operator`, `value` |
| `counter_compare_counter` | Two counters compare | `counter_id`, `operator`, `other_counter_id` |
| `timer_time_remaining` | A running timer's time left compares | `timer_id`, `operator`, `value` in seconds |
| `all_of`, `any_of` | All, or any, of a list | `conditions` |
| `not` | The one inside is false | `condition` |
| `entities_seen`, `entities_dead` | Only for `victory_conditions` | `selector`, names from `entities` |
| `talent` | Only in effects. This talent is picked for the discipline played | `id` |
| `gear` | Only in effects. This tactical or legendary implant is picked for the discipline played | `id` |
| `discipline` | Only in effects. One of these disciplines is played | `disciplines` |
| `effect_active` | Only in effects. One of these game effects is on the player | `effects`, `on`, `only_mine` |
| `effect_stacks` | Only in effects. Its stacks compare to a number | `effects`, `on`, `only_mine`, `operator`, `value` |
| `ability_used` | Only in effects. The player used one of these abilities at most this long ago | `abilities`, `within_secs` |
| `health` | Only in effects. Health in percent compares to a number | `on`, `operator`, `percent` |

Operators: `eq`, `ne`, `lt`, `lte`, `gt`, `gte`. The default is `eq`, `gte` for `timer_time_remaining` and
`effect_stacks`, and `lte` for `health`.

- An empty `phase_ids` is always true.
- A counter that doesn't exist reads as 0, so a typo can make a condition true.
- `timer_time_remaining` is false when the timer is not running. `value = 0.01` asks "is it running?".
- `talent`, `gear` and `discipline` are false until the log has named the player's discipline.
- On an effect or an alert they ask about you. On a modifier they ask about whoever cast the effect. The talents and gear of others are
  not in the log, so `talent` and `gear` are false for them.
- `effect_active` and `effect_stacks` read the game's effects, not your definitions, so nothing has to be shown for them.
  `effects` takes ids and names. `on` is `player` (the default), `target`, whom that player has targeted, or `hit_target`.
  Effects from anyone count, and with `only_mine = true` only those the same player cast.
- **An effect removed at this very moment still counts as on.** A buff that is used up is logged as removed just before what
  it changed, with the same time. So a `not` around `effect_active` is only true from the next moment on.
- `effect_stacks` reads 0 when the effect is not on, and the highest count when several match. An effect without stacks has 1.
- After a death and in a new area nothing is on until the log says so again.
- `on = "hit_target"` is whom the damage, heal or effect landed on that fired the trigger. It is asked for each of them, so an
  area hit can count on one enemy and not on the next. Only modifiers with such a trigger have one.
- `ability_used` counts from the start of the cast. A cast that did not finish does not count.
- `health` is what the last log line about them said, so between two lines it is a little old. After 60 seconds without a line, after
  a death and in a new area it is unknown. **Unknown health makes the condition false, also inside `not`.**

```toml
conditions = [
  { type = "effect_active", effects = [4498488616288256, 4543697442045952] },
  { type = "effect_stacks", effects = ["Trauma"], on = "target", operator = "gte", value = 2 },
  { type = "ability_used", abilities = [3584300532367360], within_secs = 10.0 },
  { type = "health", on = "target", operator = "lte", percent = 30.0 },
]
```

## Phases

```toml
[[boss.phases]]
id = "wh_burn"
name = "Burn"
preceded_by = "wh_main"
start_trigger = { type = "boss_hp_below", hp_percent = 15.0, selector = ["The Writhing Horror"] }
```

| Field | Meaning |
| --- | --- |
| `id`, `name`, `start_trigger` | Required. `trigger` is the old name of `start_trigger` |
| `end_trigger` | Fires `phase_ended`. **Does not leave the phase**, see below |
| `preceded_by` | Only starts directly after this phase |
| `conditions` | Must be true to start |
| `resets_counters` | Counters set back to their `initial_value` when it starts |
| `difficulties` | Where it exists. Empty = everywhere |
| `enabled`, `display_text`, `note` | On or off, shorter name for display, note for the editor |

- A fight is in one phase at a time, and stays in it until another one starts. An `end_trigger` tells timers and counters
  that the phase is over, but `phase_active` stays true. If there is a time between two phases, make it a phase too.
- The first phase in the file with `combat_start` in its trigger is where the fight begins. Give every boss with phases one.
- If two phases could start on the same event, the first in the file wins.
- A phase never restarts itself. It can start again after another phase.
- With `difficulties`, timers that need the phase don't fire on the others either.

## Counters

```toml
[[boss.counters]]
id = "draxus_adds_alive"
name = "Adds Alive"
increment_on = { type = "npc_appears", selector = ["Subteroth", "Dispatcher"] }
decrement_on = { type = "entity_death", selector = ["Subteroth", "Dispatcher"] }
```

| Field | Meaning |
| --- | --- |
| `id`, `name`, `increment_on` | Required |
| `decrement_on` | Takes one off. Never below 0 |
| `reset_on` | Back to `initial_value` |
| `initial_value` | Value at the start of the pull. Default 0 |
| `set_value` | `increment_on` sets this value and does not add one |
| `track_effect_stacks` | The counter follows an effect's stacks, see below |
| `enabled`, `display_text`, `note` | As for phases |

Counters only run while the boss is active, and every pull starts fresh.

To follow stacks, use `track_effect_stacks = { effects = [...], target = "boss", aggregation = "max" }`. `aggregation` is
`max` (default), `sum` or `min` over everyone who matches `target`. The counter then ignores all its triggers, though
`increment_on` still has to be there.

## Timers

```toml
[[boss.timer]]
id = "nefra_voice_vet"
name = "Voice"
trigger = { type = "ability_cast", abilities = [3270007710547968] }
duration_secs = 33.0
can_be_refreshed = true
difficulties = ["veteran"]
```

`id`, `name` and `trigger` are required.

**When it runs**

| Field | Meaning |
| --- | --- |
| `duration_secs` | Length of the bar |
| `conditions`, `difficulties`, `group_size` | When it may start |
| `cancel_trigger` | Removes the bar |
| `can_be_refreshed` | The trigger restarts a running bar. Default `false`: it is ignored while the bar runs |
| `retrigger_lockout_secs` | Ignore the trigger for this long after it last fired |
| `repeats` | Start again this many times after running out |
| `chains_to` | Start this timer when the bar runs out |
| `per_target` | One bar for each target. Default `false` |
| `per_source` | One bar for each caster, removed when that caster dies. Wins over `per_target` |
| `moves_timer` | Shows no bar. Moves the end of these running timers to now plus `duration_secs` |
| `enabled` | When `false` it is not evaluated at all, so nothing that depends on it happens |

**How it looks**

| Field | Meaning |
| --- | --- |
| `display_text` | Text on the bar, in place of `name` |
| `color`, `icon_ability_id` | `[red, green, blue, alpha]`, and the ability whose icon is shown |
| `display_targets` | `timers_a` (default), `timers_b`. `[]` shows no bar but the timer still runs |
| `show_at_secs` | Hide the bar until this many seconds are left. 0 = always shown |
| `window_gcds` | Marks the end of the bar as "could happen from here", in steps of 1.5 s |
| `roles` | Who sees it unless they choose otherwise: `Tank`, `Healer`, `Dps`. Empty = everyone |

**Alerts and sound**

| Field | Meaning |
| --- | --- |
| `is_alert` | No bar, only an alert when the trigger fires |
| `alert_on` | For a bar, when to show text: `none`, `on_apply`, `on_expire`, `countdown` |
| `alert_text` | The text. Default is the timer's name |
| `alert_countdown_secs` | With `countdown`: how many seconds before the end |
| `audio.enabled`, `audio.file` | Sound on, and which file |
| `audio.offset` | Play it this many seconds before the end |
| `audio.countdown_start`, `audio.countdown_voice` | Spoken countdown from this number, and the voice |

Text can contain `{source}`, `{target}` and `{n}`, the number of the caster for `per_source`.

Timers run only in combat and all of them stop when the fight ends. So `combat_start` never fires as a `cancel_trigger`.

### Dynamic timers

`wait_for_ability` names the abilities whose next cast the bar should follow. The engine predicts that cast and moves the bar.
It needs a boss model file (`*.model.json`) beside the encounter file. Without one, the timer runs for `duration_secs`.

- The trigger is still needed. A prediction never starts a bar.
- A dynamic timer cannot start, end or be read by a phase, counter, condition or other timer. One that is linked
  like that runs as a fixed timer, also when it is a bundled one and the link is yours.
- `hold_on_near_tie = true` never moves the bar earlier when another ability is about as likely to come first.

Model files ship with BARAS and are open source, but their format is **not a public interface**. It can change in any
release, so there is no reference for it here.

## Challenges

A challenge adds something up for each player during the fight.

```toml
[[boss.challenges]]
id = "my_second_half_damage"
name = "Second Half Damage"
metric = "damage"
conditions = [
  { type = "phase", phase_ids = ["my_second_half"] },
  { type = "target", match = "boss" },
]
```

`id`, `name` and `metric` are required. Metrics: `damage`, `healing`, `effective_healing`, `damage_taken`,
`healing_taken`, `damage_absorbed`, `ability_count`, `effect_count`, `effect_stacks`, `interrupt_count`.

These conditions are not the ones timers use. All must be true:

| Type | Fields | Note |
| --- | --- | --- |
| `phase` | `phase_ids` | |
| `counter` | `counter_id`, `operator`, `value` | `operator` is required here |
| `source`, `target` | `match`, a value from [Who](#who-source-and-target) | Companions never match |
| `ability` | `ability_ids` | Ids only. Never true for `effect_count` and `effect_stacks` |
| `effect` | `effect_ids` | Ids only. Never true for damage and healing |
| `boss_hp_range` | `min_hp`, `max_hp` | Health of any NPC with `npc_id`, or of any boss of the encounter without it |

`target` never matches for `interrupt_count`.

Other fields: `display_text`, `description`, `enabled`, `color`, `difficulties`, `per_occurrence` (a separate result each
time the phase happens), `personal_best` (default `true`), `parsely`, and `columns`, which picks what the overlay shows:
`total_percent`, `total_per_second`, `per_second_percent` (default), `total_only`, `per_second_only`, `percent_only`.

## Effects

```toml
version = 3

[[effect]]
id = "kolto_probe"
name = "Kolto Probe"
trigger = { type = "effect_applied", effects = [814832605462528], source = "local_player", target = "any_player" }
refresh_abilities = [
  814832605462528,
  { ability = 1014376786034688, min_stacks = 2, trigger = "heal" },
]
duration_secs = 21.0
is_affected_by_alacrity = true
display_targets = ["raid_frames"]
color = [38, 181, 81, 255]
```

`id`, `name` and `trigger` are required.

**Mirror classes.** One effect covers both factions: put the ids of both in the trigger. `name` is the Imperial name then and
`mirror_name` the Republic one. The app shows the one of the caster's side, and swaps the icon with it.

**Trigger.** One of `effect_applied`, `effect_removed`, `ability_cast`, `damage_taken` or `healing_taken`. Nothing else works
here, `any_of` included. List several ids in one trigger instead. An empty list never fires, for `damage_taken` too.

**Who.** Besides `source` and `target`:

| Field | Meaning |
| --- | --- |
| `conditions` | The trigger only fires while all of these [conditions](#conditions) are true |
| `tracked_per` | What there is one of. `both` (default): one per source and target. `source`: one per caster, whoever it lands on, for cooldowns and lockouts. `target`: one per target, whoever cast it |
| `comes_from` | Ids of the talents and gear that give the effect. Blocks nothing, the effect list grays it out while none is picked |
| `disciplines` | Only when the local player has one of these. Empty = always |
| `source_disciplines`, `target_disciplines` | Only for a source or target with one of these. Unknown never matches |

**How long**

| Field | Meaning |
| --- | --- |
| `duration_secs` | Leave it out if the effect has no fixed length |
| `is_affected_by_alacrity` | Shorten the duration by the player's alacrity |
| `ignore_effect_removed` | Run the full duration even if the game removes the effect |
| `cooldown_ready_secs` | Stay visible as "ready" for this long after the end |
| `persist_past_death` | Keep it when whoever has it dies. With `tracked_per = "source"` only the caster's own death ends it |
| `track_outside_combat` | Default `true`. `false` clears it when combat ends |

An effect on the `cooldowns` or `cooldowns_b` overlay always runs its full duration.

**Charges.** For an ability with several charges, set `max_charges`. `duration_secs` is the time one takes to come back:

```toml
duration_secs = 45.0
max_charges = 2
```

The log never says how many are left, so they are counted, from full. Each use spends one. The bar is the recharge that runs,
the next one begins when it ends, and the count next to it is the charges left, 0 too. A use that the count says is impossible
starts the recharge again. A talent that adds a charge is a [modifier](#modifiers) with `add_charges`. The alerts then mean:

| `on` | Fires when |
| --- | --- |
| `start` | Each use, also while a recharge runs |
| `ready` | Each charge is back |
| `end` | All of them are back |
| `countdown` | Each recharge has `secs` left |
| `stacks_reach`, `stacks_below` | The charges left get to `stacks`, or drop below it |

`ignore_refreshes` does nothing with more than one charge. If the trigger is a hit, a use that hits several times spends a charge
each time: add a `retrigger_lockout_secs`.

**Refreshing**

| Field | Meaning |
| --- | --- |
| `refresh_abilities` | Abilities that restart the duration, see below |
| `is_refreshed_on_modify` | A change in stacks restarts it too |
| `ignore_refreshes` | The trigger does not restart it while it runs. `refresh_abilities` still do |
| `retrigger_lockout_secs` | Ignore the trigger for this long after it last fired. `refresh_abilities` still work |
| `single_instance_per_target` | The game allows one per target, whoever cast it |
| `is_aoe_refresh` | The ability hits several targets and refreshes the ones it hits |
| `aoe_refresh_immediate` | Any damage from the ability counts, not only the first hit |
| `default_stacks` | Stacks to assume when the application was not seen |

An entry of `refresh_abilities` is an ability, or a table: `ability`, `min_stacks`, `trigger` (`activation`, `heal` or
`damage`), `ignore_immune_resist` for `damage`, and `on_first_damage` for `activation`. The last one waits for the first hit.
It is on by default for the DoT tracker.

**Where it shows.** `display_targets` takes `raid_frames`, `effects_a`, `effects_b`, `effects_c`, `cooldowns`, `cooldowns_b`,
`dot_tracker` and `boss_health`. The default is nowhere. `display_target`, `personal_buffs` (now `effects_a`),
`personal_debuffs` (now `effects_b`) and `effects_overlay` are old names that still work.

**How it looks.** `display_text`, `color`, `icon_ability_id`, `show_icon`, `show_countdown`, `show_at_secs`, `display_source`,
`show_target`, `show_single_stack`, `stack_priority`, `track_uptime` (keep a gray icon while it is missing) and
`track_uptime_after_first` (only once it was seen).

### Alerts

`alerts` is a list, so an effect can speak at several moments. This is different from timers:

```toml
audio = { enabled = true }
alerts = [
  { on = "stacks_reach", stacks = 3, text = "{effect} x{stack}", sound = "sounds/Alert.mp3" },
  { on = "countdown", secs = 5.0, countdown_voice = "Amy" },
  { on = "ready", sound = "speak", retrigger_lockout_secs = 10.0, conditions = [{ type = "discipline", disciplines = ["Pyrotech"] }] },
]
```

| `on` | Fires when |
| --- | --- |
| `start` | The trigger fires. Also while the effect runs, unless it has a `refreshed` alert |
| `end` | It is over, for whatever reason |
| `countdown` | The last `secs` seconds begin. The text shows the time left |
| `ready` | Its time ran out, or a modifier canceled it |
| `refreshed` | It is refreshed while it runs |
| `ended_early` | It is removed more than a second before its time ran out |
| `stacks_reach` | The count gets to `stacks` from below, also when it starts there |
| `stacks_below` | The count drops below `stacks`, also when the effect ends |

| Field | Meaning |
| --- | --- |
| `text` | Can contain `{source}`, `{target}`, `{ability}`, `{effect}` and `{stack}`. An alert without text, sound or voice shows the effect's name |
| `sound` | A file, or `speak` to read the text aloud. With `countdown` it plays once, when the countdown begins |
| `countdown_voice` | For `countdown`: who says the seconds, from 10 at most |
| `conditions` | As for the effect: all must be true at that moment |
| `retrigger_lockout_secs` | Stays quiet this long after it fired, even if the effect ends and starts again |

`audio.enabled` switches all sounds of the effect, off by default. On without a sound in `alerts`, the effect speaks its name,
or the text of its `end` alert, at the end. With `is_alert` no effect is tracked and all alerts fire with the trigger.

The older `alert_on`, `alert_text`, `alert_countdown_secs` and the `file`, `offset`, `countdown_start` and
`countdown_voice` of `audio` still work and are read as such a list. Next to `alerts` they are ignored. In a change to a bundled
effect they replace its whole list.

### Modifiers

A modifier changes a running effect when something happens to the player or NPC who has it:

```toml
modifiers = [
  { trigger = { type = "damage_taken" }, refill_duration = true, max_duration_secs = 30.0 },
]
```

Without a `trigger` it applies from the start: the bar is that much longer or shorter, before alacrity. This is for talents
that change a cooldown. Such a modifier only uses `adjust_duration_secs`, `add_charges` and `conditions`. Its seconds are
skipped when a player changed `duration_secs` of a bundled effect: their number is final. A condition on a running effect is
read when the trigger fires. A refresh by other means keeps what it added.

```toml
modifiers = [
  { adjust_duration_secs = -30.0, conditions = [{ type = "talent", id = "jet_escape" }] },
]
```

| Field | Meaning |
| --- | --- |
| `adjust_duration_secs` | Add seconds, or take them away with a negative number |
| `add_charges` | Only without a `trigger`: the ability has this many charges more |
| `per_stack` | Multiply those seconds by the stacks the trigger's effect now has. For `effect_applied`, `stacks_changed` and `self_stacks_changed` |
| `refill_duration` | Back to the full duration |
| `max_duration_secs` | Never longer than this, counted from when it was applied |
| `cancel` | End the effect. With several charges, give one back. When `cast_canceled` does it, no alert fires |
| `requires_crit` | Only critical hits or heals |
| `conditions` | Only while all of these [conditions](#conditions) are true |
| `retrigger_lockout_secs` | Ignore the trigger for this long after it last fired, also when the effect ended and started again in between. Formerly `icd_secs` |
| `icd_from_application`, `icd_affected_by_alacrity` | Count that time from the start, and shorten it by alacrity |

| Trigger | Fires when the holder |
| --- | --- |
| `ability_cast` | Uses an ability |
| `cast_canceled` | Began to cast one of these `abilities` and did not finish. This is about the caster of the effect |
| `damage_taken` | Is hit, by anyone |
| `damage_dealt` | Hits something, or is hit by whoever cast the effect: your DoT refilled by your own attacks |
| `healing_taken`, `healing_dealt` | Is healed, or heals |
| `effect_applied`, `effect_removed` | Gains or loses another effect. With `target`, whoever that is gains or loses it |
| `stacks_changed` | Has stacks of another effect change. `direction`: `increased`, `decreased`, `neutral` |
| `self_stacks_changed` | Has stacks of this effect change |
| `resource_spent` | Spends energy, force or the like. `per_amount` scales the seconds by what was spent |
| `killing_blow` | Kills something |
| `target_died` | Someone died with one of these `effects` on, put there by the caster of this effect. Who killed them does not matter |
| `combat_end` | Leaves combat. Only for effects you cast, once for each fight |
| `any_of` | Does any of these |

Here an empty list of abilities means any ability, for casts and healing too, but never fires for `cast_canceled`. An empty list
of effects never fires for `effect_applied`, `effect_removed` and `target_died`, and means any effect for `stacks_changed`.
`source` and `target` are only checked on `effect_applied` and `effect_removed`. This is an effect you put on someone else:

```toml
trigger = { type = "effect_applied", effects = [815232037421056], source = "local_player", target = "any_except_local" }
```

`cast_canceled` fires when the cast was canceled, interrupted or failed, for example because the target died. Channels do not count:
their cooldown runs on. This takes back a bar that started with the cast:

```toml
modifiers = [
  { cancel = true, trigger = { type = "cast_canceled", abilities = [3400617666019328] } },
]
```

Give it a modifier of its own: inside `any_of` it ends the bar like any other `cancel`, with alerts.

`damage_taken` and `damage_dealt` take two more fields in a modifier:

- `damage_kind`: `direct` or `periodic`, the ticks of a damage over time effect. The log does not say which one it is. It comes from
  our game data: what is not known as a tick counts as `direct`.
- `attack_type`: a list of `melee`, `ranged`, `force` and `tech`. An ability without a known type does not count.

```toml
trigger = { type = "damage_taken", damage_kind = "direct", attack_type = ["melee", "ranged"] }
```

A first stack is logged as `effect_applied` and the next ones as `stacks_changed`. To count every stack gained, use both. This
takes 2, 4 and 6 seconds off for the first three:

```toml
modifiers = [
  { adjust_duration_secs = -2.0, per_stack = true, trigger = { type = "any_of", conditions = [
    { type = "effect_applied", effects = [986266225082653] },
    { type = "stacks_changed", effects = [986266225082653], direction = "increased" },
  ] } },
]
```

A fight is over some seconds after you leave combat, when the log shows that it does not go on. `combat_end` waits for that and
then counts from the moment you left.

## Mistakes that fail silently

The file loads, no error is shown, and it doesn't work.

1. **`[[boss.timers]]`.** The key is `timer`. Your timers are skipped.
2. **A misspelled field.** Unknown fields are ignored. `duration = 30` gives a timer with no length.
3. **A trigger where it does nothing.** Check [the table](#where-each-trigger-works).
4. **An empty list.** In some triggers it means "anything", in others "never".
5. **A typo in an id you refer to.** What waits for that phase, counter or timer never happens.
6. **A typo in the id of a bundled timer you want to change.** With all its fields there, you added a second timer.
7. **A phase that starts on a cast.** It works in your log and not for the players who don't log that boss.
8. **An `end_trigger` used to leave a phase.** The phase stays active until another starts.
9. **Ability names in another language.** They match nothing.
10. **Missing NPC ids.** The boss works in veteran and not in master, because master uses another id.
11. **`enabled = false` to hide a bar.** It stops the timer, and everything waiting for it. To only hide it, use
    `display_targets = []`.
12. **`alert_at_secs`, `audio.alert_text`, `on_apply_trigger_timer` and `on_expire_trigger_timer`.** Some old files have these
    fields. Nothing reads them.

`baras-cli check` finds most of these. For the rest, try the file on a log and look at what fired.
