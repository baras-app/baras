# BARAS output format

BARAS reads the combat logs of Star Wars: The Old Republic. `baras-cli` runs its engine on a log and writes files any
language can read: Parquet for the events, JSON for the fights. You need no Rust and no parser of your own.

Each [BARAS release](https://github.com/baras-app/baras/releases) has it for Windows, Linux and macOS, as
`baras-cli_<version>_<system>`. Unpack it and keep the `definitions` folder beside the program. To build it yourself:
`cargo build --release -p baras-cli`.

## Quick start

```sh
baras-cli parse combat_2026-01-26_20_00_00_123456.txt --out out
duckdb < crates/baras-cli/examples/queries.sql
```

```python
import duckdb, json

summary = json.load(open("out/summary.json", encoding="utf-8"))
for fight in summary["fights"]:
    print(fight["name"], fight["result"], fight["duration_ms"] / 1000)

fight = summary["fights"][0]
print(duckdb.sql(f"""
    SELECT source_name, SUM(damage) AS total
    FROM 'out/{fight["parquet_file"]}'
    WHERE source_entity_type = 'Player' AND source_id <> target_id AND combat_time_secs IS NOT NULL
    GROUP BY source_id, source_name ORDER BY total DESC
"""))
```

Parquet needs a reader such as DuckDB or pyarrow; `--format csv` needs none. The second line runs the examples in
[queries.sql](../crates/baras-cli/examples/queries.sql) on the log's first fight: point its first statement at another
file for another fight. CSV files are very large relative to the parquet, and are not recommended for use outside of basic analysis.

The program reads the `definitions` folder beside itself. `--definitions`, or the `BARAS_DEFINITIONS` variable, names
another one: a program you built yourself needs the folder of that name in this repository.

The examples are damage per player, healing with shields, a death recap and an ability breakdown. Read [the traps](#traps) before you write your own: most wrong numbers come from one of them.

## Commands

| Command | What it does |
| --- | --- |
| `parse <log or folder> --out <folder>` | Writes the files below. A folder of logs gets one subfolder per log; links in it are skipped. `-` reads one log from standard input and needs `--date` |
| `fights <log>` | Prints one line per fight, for people: number, start, length, result, players, deaths, name, difficulty. Programs read `summary.json` |
| `timers <log> --fight <n>` | Prints every boss timer of one fight as JSON, see [One fight's timers and effects](#one-fights-timers-and-effects) |
| `effects <log> --fight <n>` | Prints every tracked effect of one fight as JSON |
| `cut <log> --fight <n> --out <file or folder>` | Writes one fight as a log of its own |
| `anonymize <log or folder> --out <folder>` | Copies whole logs without player names, see [Hiding names](#hiding-names) |
| `logs <folder>` | Prints who played, when and where in each log of a folder, see [Listing a folder](#listing-a-folder) |
| `live` | Follows the log the game is writing and prints what happens, see [Live](#live) |
| `check <file or folder>` | Reports mistakes in definition files |
| `schema encounter` or `schema effect` | Prints the JSON Schema of a definition file, for editor completion |
| `--version` | Prints `engine_version`, `schema_version` and `rules_version`, see [versions](#versions) |

Options of `parse`, `fights`, `timers`, `effects`, `cut` and `live` (`--date` and `--names` there only with `--replay`):

| Option | Meaning |
| --- | --- |
| `--definitions <folder>` | Boss and effect definitions. Default: the `definitions` folder beside the program |
| `--user-definitions <folder>` | Your own, merged over the others: the app's `definitions` folder, or a folder of encounter files |
| `--date <date>` | When a renamed log was started, see [Dates](#dates) |
| `--names hide` or `--names hide-others` | Replaces player names, see [Hiding names](#hiding-names) |

Options of `effects` and `live`:

| Option | Meaning |
| --- | --- |
| `--alacrity <percent>` | Yours without buffs. It shortens the effects it applies to. Default: 0 |

Talents, tactical and implants are the ones in the `talents.toml` of `--user-definitions`, else the build BARAS ships.

Options of `parse` only:

| Option | Meaning |
| --- | --- |
| `--with events,fights,signals` | What to write. Default: `events,fights` |
| `--format parquet` or `--format csv` | How to write events and fights, see [CSV](#csv). Default: `parquet` |
| `--threads <n>` | At most, and by default, one per core |
| `--max-bytes <n>` | Refuses larger logs. For servers that take uploads, which should also run one process per upload with a limit on its time and memory |

Options of `live` only:

| Option | Meaning |
| --- | --- |
| `--log-dir <folder>` | Where the game writes its logs. Default: the game's own folder |
| `--replay <log>` | Plays an old log as if the game were writing it now, with its pauses, and stops at its end. For a single fight, `cut` it out first |
| `--speed <n>` | How much faster than the game to replay. Default: 1 |
| `--with fights,encounters,effects,signals,cues` | What to send. Default: all of it. `cues` needs `encounters` or `effects` |
| `--all-sounds` | Also the timer sounds and countdowns that are turned off in the definitions |
| `--port <n>` | See [Asking instead of listening](#asking-instead-of-listening) |
| `--allow-browsers` | With `--port`: web pages can ask it too |

The program never reads the BARAS app's settings. It exits with 0 when everything worked, 1 when something failed and
2 when the command line is wrong. In a folder, a log that fails is reported and skipped, and the exit code is 1.
Mistakes in `--definitions`, or a `definitions/encounters` folder with nothing in it, are an error: the fights would have no bosses. Mistakes in `--user-definitions` are warnings, and the rest is used; `check` reports them as errors.

Everything that is not data goes to standard error, one line each. `error: …` is why the program stopped, `warning: …` is
something it left out and went on without, `note: …` is for your information. A mistake in a definition file is written as
`file:line: level[code] item: message`. `-v` adds the engine's own lines (which fights it found and why they ended, which
files it read), `-vv` every decision, `-q` leaves only errors; `RUST_LOG` goes before all three. Paths in these lines have
your home folder written as `~` (`%USERPROFILE%` on Windows).

With `--errors json` each of these lines is one JSON object with `level` and `text`. A definition mistake also has `file`,
`line`, `code`, `item` and `message`, and an engine line has its values as fields of their own. Only a wrong command line
is still written as text.

```json
{"level":"error","text":"could not read ~/logs/combat.txt: No such file or directory (os error 2)"}
{"level":"info","text":"Fight ended","fight":1,"boss":"Nefra, Who Bars The Way","reason":"boss killed","success":true,"at":"2026-01-26 12:20:43.330"}
```

### Dates

Lines in a combat log carry a time of day and no date. The date comes from the first of these that applies:

1. `--date`: a day (`2026-01-26`), or a day and time (`2026-01-26T20:15:00`). It is the day the log was **started**.
2. The game's stamp, `combat_YYYY-MM-DD_HH_MM_SS_ffffff`, anywhere in the file name. `combat_… (1).txt` and
   `raid night combat_….txt` both work.
3. Otherwise it is an error that asks for `--date`. The file's modified time is never used.

A time earlier than the log's first line is the next day. `--date` with a folder is an error.

### Listing a folder

`logs <folder>` prints one JSON object (`--hide-names` replaces the names and ids of who logged with Player 1, Player 2, …) with `schema_version`, `engine_version` and `logs`, oldest first. It needs no
definitions. Only names exactly as the game writes them are listed, so copies and renamed logs are not.

| Field | Meaning |
| --- | --- |
| `file`, `size` | Its name, and its size in bytes |
| `start` | Local time, from the name |
| `last_event` | Local time of the last line. `null` for an empty log |
| `player` | `id` and `name` of the player who logged. `null` when the log has no area line and no fight of theirs |
| `areas` | Each area and difficulty once, in the order they were entered, with the fields of `area` in [summary.json](#summaryjson). Empty for a log that goes on after a crash, until the player enters another area |

### Cutting a fight

`cut` copies the lines as they are in the file: the fight and the 5 seconds after it, the line that entered the area,
and the last discipline line of each player in the fight that has none inside it. The result parses alone.

`--fight` is the number `fights` prints, the `fight_id` in `summary.json`. The cut log numbers its own fights from the start again. If `--out`
is an existing folder, the file gets the name the game would have given it, with the start of the fight. An existing
file is never overwritten.

If you entered the area 12 hours or more before the fight, the cut log can come out a day off. Pass `--date` with it.

### One fight's timers and effects

`timers` and `effects` answer "what would BARAS have shown in this fight", for checking a definition against a log.
`--fight` is the number `fights` prints. Both print one JSON object with `schema_version`, `engine_version`,
`rules_version`, `fight_id`, `name`, `start` and `duration_secs`. Every `…_secs` is in seconds into the fight.

`timers` runs the fight as the app's Replay tab does: every timer of the area's bosses, whatever role it is for, with no
settings of the player. A fight that is no boss fight, or in an area without definitions, is an error.

| Field | Meaning |
| --- | --- |
| `timers` | Each time a bar ran, by start: `id`, `name`, `start_secs`, `end_secs` (where its zero was when it left), `stop_secs` (when it left: earlier if canceled or restarted, later if it waited at zero), `ended`, `show_at_secs` (shown for its last seconds only, 0 = all of it), `dynamic` (follows a boss model) and `moves` |
| `ended` | `expired`, `canceled`, `restarted` (started again while it ran) or `removed` (the boss model found the ability can no longer come) |
| `moves` | Each time a dynamic bar's zero moved: `at_secs`, `end_secs`. Empty for a bar that never moved |
| `alerts` | `at_secs`, `id`, `text` |
| `cues` | When each timer's sound is due, as if every sound were on: `at_secs`, `id` |
| `changes` | Phases entered (`kind` `phase`: `at_secs`, `id`) and counters changing (`kind` `counter`: also `value`), in the order the engine saw them |

`effects` reads the log up to the end of the fight as if it were being written, and lists what the effect tracker had on
somebody during the fight in `effects`, one entry for each time, by start.

| Field | Meaning |
| --- | --- |
| `id`, `name`, `source`, `target`, `is_mine`, `display_targets` | As in the [live messages](#timers-effects-and-cues) |
| `start_secs` | Below 0 for one that was on before the fight |
| `end_secs`, `ended` | `ran_out` (its time was up) or `removed` (gone before that). Both `null` for one still on when the fight ended |
| `total_secs` | Its length as last set. `null` when only the log can end it |
| `stacks`, `stack_changes` | How many when it started, or when the fight did, and each change after: `at_secs`, `stacks` |
| `refreshed_secs` | Each time its end was moved |
| `ready_secs` | A cooldown: when it was up again. A cooldown used again while it showed as ready starts a new entry |

`cues` lists the sounds, countdowns and alert texts of the effects by time: `at_secs`, and the fields of a
[live cue](#timers-effects-and-cues).

### Hiding names

`--names hide` turns players into `Player 1`, `Player 2` and so on, in the order they appear in the log. The character
id becomes the same number, because an id identifies a player too. A player keeps the number through the whole log, and
`parse` and `cut` agree on it. `--names hide-others` leaves the player who logged as is, and hides everyone if the log
does not say who that is.

`anonymize` does the same to whole logs, for example before you attach one to a bug report. A folder is read with its
subfolders. Each log is numbered on its own, so a player can have another number in the next one. File and folder names
stay as they are, and you get a note for each file the game did not name itself. A file with lines the game did not write
is skipped. `anonymize <log or folder> --check` writes nothing, and fails if a log still names a player.

With either, `live --replay` leaves out the `path` of the log, because a file name can have a name in it.

Companions keep their own name and never show their owner. Dates, times, server, gear and disciplines are not hidden,
so someone who was there can still recognize the fight.

### CSV

`--format csv` is for spreadsheets and simple scripts. Parquet is the default, and is much smaller and faster.

| File | Content |
| --- | --- |
| `0004.csv` | One fight's events: the same rows and columns as its Parquet file |
| `fights.csv` | One row per fight: `fight_id`, `events_file`, then the fields of a fight in `summary.json` except `parquet_file` and `players` |
| `players.csv` | One row per player per fight: `fight_id`, then the fields of a player in `summary.json` |

`summary.json` is written too, with `parquet_file` null. The files are UTF-8 with a header row and commas. A value with a
comma, a quote or a line break is in double quotes, and quotes inside it are doubled. An empty cell is null or an empty
text. Lists and objects (`shield_credits`, `deaths`, `phases`, `bosses`, `counters`, `challenges`) are JSON text.

**Import id columns as text.** Ids are exact in the file, but spreadsheets round numbers over 15 digits, and a rounded id
matches nothing. Use the import dialog instead of double-clicking the file: choose UTF-8, and set `id` and every column
ending in `_id` to text.

## Files

| File | Written with | Content |
| --- | --- | --- |
| `summary.json` | `fights` | One object: the log and its fights |
| `0004.parquet` | `events` | Every event of the fight with `fight_id` 4 |
| `signals.ndjson` | `signals` | What happened, one JSON object per line |

Always take the Parquet name from `parquet_file` in `summary.json`. Ids can have gaps.

`summary.json` is written last. When you asked for `fights` and it is not there, the run did not finish.

**Using a folder again.** `parse` leaves a file named `.baras-cli` in the folder it writes to. When it finds that file, it
first deletes what is there under the names it uses itself: `summary.json`, `signals.ndjson`, `fights.csv`, `players.csv`, and
files like `0004.parquet` and `0004.csv`. Other files stay. If there are files with those names and no `.baras-cli`, it
deletes nothing and stops with an error.

### Versions

| Name | Meaning |
| --- | --- |
| `schema_version` | Goes up when a field is renamed, removed or changes meaning. New fields, message types and values do not raise it, so ignore what you do not know |
| `rules_version` | Goes up when the same log and definitions give other numbers than before |
| `engine_version` | The BARAS version the program was built from. For people: a new one does not mean other numbers |
| `definitions_hash` | SHA-256 over the encounter files and boss models used, yours included. Effects are not in it: they do not change a fight's numbers |

**To know whether a stored result is out of date,** compare `rules_version` and `definitions_hash`, and parse the log again
when either is different.

They are in `summary.json`, in the `log` message of `live`, and as text in the [metadata of every Parquet file](#the-fight-in-a-parquet-file).
CSV files do not have them.

### The fight in a Parquet file

A Parquet file explains itself without `summary.json`. Its key-value metadata has the versions above and `fight`: the
fight as the engine sees it, as JSON text. The files the BARAS app writes have the same. Reading it does not read the rows.

```sql
WITH file AS (
    SELECT decode(value)::JSON AS fight FROM parquet_kv_metadata('out/0004.parquet') WHERE decode(key) = 'fight'
)
SELECT fight->>'name' AS name, (fight->>'duration_ms')::BIGINT AS duration_ms FROM file;
```

```python
import json
import pyarrow.parquet as pq

fight = json.loads(pq.read_metadata("out/0004.parquet").metadata[b"fight"])
print(fight["name"], [player["name"] for player in fight["players"]])
```

- It is the engine's own form of the fight, not the one in `summary.json`. `fight_id`, `name`, `kind`, `start`, `end`,
  `duration_ms`, `partial`, `counters` and the area, boss and difficulty fields have the same names. The result is
  `success` and `end_reason` here, and the fields inside `players` and `deaths` differ.
- `start`, `end` and `duration_seconds` are in whole seconds, so divide by `duration_ms` here too.
- `fight` is missing when it was no real fight, and `definitions_hash` when the definitions did not come from files.

### summary.json

| Field | Meaning |
| --- | --- |
| `schema_version`, `engine_version`, `rules_version`, `definitions_hash` | See [versions](#versions) |
| `player` | `id` and `name` of the player who logged, or `null` |
| `area` | Where the log ends: `id`, `name`, `difficulty_id`, `difficulty`, `server` |
| `unparsed_lines` | Lines the parser rejected, those over 4,096 bytes or with a name over 256 included. More than a handful means the game changed its log format |
| `fights` | In log order |
| `runs` | Operations and flashpoints, in log order, each up to the kill of the final boss, or else to where the group left it or the log stops: `area_id`, `name` (always English when there is a definition), `difficulty_id`, `difficulty`, `start`, `end`, `duration_ms`. An operation starts at its start region, else with the first boss pull, a flashpoint at the entry |

Each fight:

| Field | Meaning |
| --- | --- |
| `fight_id` | Number within this log |
| `parquet_file` | `null` when events were not written |
| `name` | For display, such as `Coratanni - 2` |
| `kind` | `operation`, `flashpoint`, `pvp`, `dummy` or `open_world` |
| `boss_id`, `boss_name` | From the definitions, always English. `boss_id` is `null` for trash and bosses without a definition |
| `difficulty_id`, `difficulty` | See [difficulties](#difficulties). The name is in the game's language |
| `area_id`, `area_name` | The name is in the game's language. `0` is unknown |
| `server` | The game's server code, such as `he3000` |
| `start`, `end` | Local time in whole seconds, no time zone |
| `duration_ms` | Exact. Divide by this, not by `end` - `start` |
| `result` | `kill`, `wipe`, `reset`, `left_combat`, `log_end`, `win` and `loss` (PvP), `unknown`. Trash is a `kill` too: a boss fight has a `boss_id`. A kill is what the boss's definition says it is, so a boss or an add in `bosses` can be alive at one |
| `partial` | The log is missing part of the fight |
| `players` | Totals per player, below. Companions are not in it |
| `deaths` | `player_id`, `name`, `at_secs` into the fight, `killer_id`. `killer_id` is `null` when the log names no killer, or the player themselves. It is an entity id: its name is in the events, not here |
| `phases` | `id` and `at_secs`, in the order they were entered. Names are in the definitions and in the [live fight](#the-fight-going-on) |
| `bosses` | `npc_id`, `name`, `hp_pct` last seen, `lowest_hp_pct`, `lowest_at_secs`, `dead`. After a reset `hp_pct` can be back at 100 |
| `counters` | Final values, by counter id. One that never changed is missing |
| `challenges` | `name`, `metric`, `value`, `duration_secs`, `per_second`, and `players` with `id`, `name`, `value`, `percent` and `per_second`. `metric` is `damage`, `healing`, `effective_healing`, `damage_taken`, `healing_taken`, `ability_count`, `effect_count`, `effect_stacks`, `damage_absorbed` or `interrupt_count` |

Each player, with totals over the whole fight:

| Field | Meaning |
| --- | --- |
| `id`, `name` | Character id and name. The id stays the same between logs |
| `discipline`, `class`, `role` | English. `role` is `tank`, `healer` or `dps`. `null` when unknown |
| `item_rating` | Since game version 8.0, else `null` |
| `team` | PvP only: `friendly` or `enemy`, seen from the player who logged |
| `damage`, `damage_effective`, `damage_boss` | Damage to anyone but themselves. `damage_boss` is the part of `damage` that hit bosses |
| `healing`, `healing_effective` | Both include `shielding` |
| `shielding` | Damage absorbed by shields this player put on others or themselves |
| `healing_received`, `healing_received_effective` | Heals only, no shields |
| `damage_taken`, `damage_taken_effective` | Includes damage they did to themselves |
| `threat` | Running total that never drops below 0, so not a plain sum of the `threat` column |
| `interrupts` | Times an interrupt ability was used, whether or not it stopped a cast |
| `actions_per_minute` | Ability activations per minute |
| `damage_crit_pct`, `healing_crit_pct` | 0-100, of landed hits and heals |

There are no per-second fields: `dps = damage * 1000 / duration_ms`.

### signals.ndjson

Every line has a `type` and `t`, the local time with milliseconds. `fight_id` is that of the fight it
belongs to and is left out when there is none, as for a death on the run back or in the seconds after a fight.

```json
{"type":"boss_hp_changed","entity_id":5320000112163,"npc_id":3273941900591104,"name":"Dread Master Bestia","percent":50,"hp":9564605,"max_hp":19129210,"t":"2026-01-26T20:14:03.512","fight_id":4}
```

| `type` | Fields | Has a `fight_id` |
| --- | --- | --- |
| `combat_started` | none | always |
| `combat_ended` | `success` | always |
| `boss_detected` | `boss_id`, `boss_name`, `npc_id` | if inside the fight |
| `boss_hp_changed` | `entity_id`, `npc_id`, `name`, `percent`, `hp`, `max_hp` | if inside the fight |
| `phase_changed` | `boss_id`, `from`, `to` | if inside the fight |
| `phase_ended` | `phase` | if inside the fight |
| `counter_changed` | `counter`, `from`, `to` | if inside the fight |
| `entity_death` | `entity_id`, `name`, `kind`, `npc_id`, `killer_id` | if inside the fight |
| `entity_revived` | `entity_id`, `kind`, `npc_id` | if inside the fight |
| `area_entered` | `area_id`, `area_name`, `difficulty_id`, `difficulty` | never |
| `instance_reset` | `run_started` | never |
| `local_player` | `id`, `name` | never |
| `discipline_changed` | `player_id`, `discipline_id`, `discipline`, `class` | never |

- `percent` is rounded up and sent once per whole percent: 50 is the moment "below 50%" becomes true, 0 is dead.
- `kind` is `player`, `npc`, `companion` or `unknown`.
- These can be `null`: `npc_id` for a player, `killer_id` when the log names none or the player themselves, `from` for a boss's first phase, and
  `difficulty_id` and `difficulty` outside instances.
- In `live` most deaths have no `killer_id` yet: the log names the killer after the death. `fight_ended` has those of players.
- `run_started` is when the clock of the new instance started, or `null` when it has not yet.
- `combat_ended` has the time the fight ended, which can be earlier than lines before it. Sort by `t` if you need order.

## Live

`baras-cli live` prints one JSON object per line, in UTF-8, until you stop it. It follows the newest log in the folder
and goes over to a newer one when the game starts it. It waits while the folder is empty or not there yet. With `--replay` it
ends with the log.

Python:

```python
import json, subprocess

live = subprocess.Popen(["baras-cli", "live"], stdout=subprocess.PIPE, encoding="utf-8")
for line in live.stdout:
    message = json.loads(line)
    if message["type"] == "timers":
        print([(bar["name"], bar["remaining_secs"]) for bar in message["timers"]])
    elif message["type"] == "fight_ended":
        print(message["fight"]["name"], message["fight"]["result"])
```

C#:

```csharp
using System.Diagnostics;
using System.Text;
using System.Text.Json;

var info = new ProcessStartInfo("baras-cli.exe")
{
    RedirectStandardOutput = true,
    // Without it .NET reads the output in the console's code page, and accented names break
    StandardOutputEncoding = new UTF8Encoding(false),
    UseShellExecute = false,
    CreateNoWindow = true,
};
info.ArgumentList.Add("live");

using var live = Process.Start(info)!;
while (live.StandardOutput.ReadLine() is { } line)
{
    using var message = JsonDocument.Parse(line);
    if (message.RootElement.GetProperty("type").GetString() == "fight_ended")
    {
        var fight = message.RootElement.GetProperty("fight");
        var name = fight.GetProperty("name").GetString();
        var result = fight.GetProperty("result").GetString();
        Console.WriteLine($"{name}: {result}");
    }
}
```

Read on a thread of its own, so a busy program does not fall behind. If you redirect standard error, read that too: a full pipe
stops `live`. Errors that end the program are written there.

Every message has a `type` and `sent_at`, the time it was written in UTC with milliseconds. `fight`, `timers` and `effects` also
say where in the game they stand:

| Field | Meaning |
| --- | --- |
| `t` | The game's clock: local time with milliseconds, no time zone, as in the log and in [signals.ndjson](#signalsndjson). It is never before the last line read, and between two lines it runs on. `null` before the first line |
| `at_secs` | The same moment in seconds into the fight going on, `null` between fights. It also counts on in the seconds after combat, unlike `elapsed_secs`. The same count as `start_secs` and `end_secs` of the commands [`timers` and `effects`](#one-fights-timers-and-effects) |

Seconds left count from there: a bar runs out at `at_secs` + `remaining_secs`. The game writes its log in batches, so place bars
by these two and not by `sent_at`.

| `type` | Fields | Sent | Needs in `--with` |
| --- | --- | --- | --- |
| `log` | [Which log](#which-log) and versions | First of all, and again for each new log | |
| `problem` | `code`, `text`, `count`, see [trouble](#trouble-with-the-log) | When something is wrong with the log | |
| `alive` | none | After 5 seconds without another message | |
| `fight` | `fight`: the [fight going on](#the-fight-going-on), or `null` | When it starts, ends or changes boss or phase, else at most twice a second | `fights` |
| `run` | `run`: the clock of the operation, flashpoint or PvP match, or `null` before the first. `name`, `area_id`, `difficulty_id`, `start`, `running` and `elapsed_secs` when sent: count on from there while `running` is `true`, see [the clock](#the-clock-of-a-run) | When it starts or stops, or is not where counting on would have it | `fights` |
| `fight_ended` | `fight`: the [result](#the-end-of-a-fight) | Once for each fight | `fights` |
| `timers` | `timers`: every [bar](#timers-effects-and-cues) on screen, soonest first | When a bar comes, goes, moves or changes state | `encounters` |
| `effects` | `effects`: every [buff, debuff and cooldown](#timers-effects-and-cues) shown | When one comes, goes, is refreshed or changes stacks | `effects` |
| `signal` | `signal`: an object as in [signals.ndjson](#signalsndjson), with a `fight_id` only when combat starts or ends | When it happens | `signals` |
| `cue` | `cue`: [something to say, play or show](#timers-effects-and-cues) | When it is due | `cues`, and `encounters` or `effects` |

```json
{"type":"log","schema_version":1,"rules_version":1,"engine_version":"2026.12.22","definitions_hash":"5f0c…","path":"/games/CombatLogs/combat_2026-01-26_20_00_00_123456.txt","started":"2026-01-26T20:00:00","sent_at":"2026-01-26T19:00:01.204Z"}
{"type":"timers","t":"2026-01-26T20:14:03.487","at_secs":95.2,"timers":[{"id":"bestia_swelling_despair","name":"Swelling Despair","target":null,"state":"running","remaining_secs":12.4,"total_secs":20.0,"color":[200,80,80,255],"icon_ability_id":null}],"sent_at":"2026-01-26T19:14:03.512Z"}
{"type":"cue","cue":{"source":"timer","id":"bestia_swelling_despair","action":{"type":"countdown","seconds":3},"text":"3"},"sent_at":"2026-01-26T19:14:12.911Z"}
{"type":"fight","t":"2026-01-26T20:18:40.051","at_secs":null,"fight":null,"sent_at":"2026-01-26T19:18:40.077Z"}
{"type":"alive","sent_at":"2026-01-26T19:18:45.101Z"}
```

- `fight`, `run`, `timers` and `effects` are always the whole state: replace what you had.
- After the `log` message comes the state as it is, also in the middle of a fight, starting with the signals `local_player`,
  `area_entered` and `discipline_changed` for what is known by then.
- Lines a log already had when `live` opened it are never sent as signals or cues, and a fight that ended in them gets no
  `fight_ended`: `live` reads them first, then sends the state they left. Use `parse` for those fights.
- **A closed pipe** is noticed at the next message, so 5 seconds after your program is gone at the latest. `live` then ends with
  exit code 0.
- **Late messages.** If you read too slowly, messages wait in the pipe and come in order. Compare `sent_at` with your clock:
  take the last state, and drop cues that are a few seconds old.
- Boss timers need `encounters` in `--with`, buffs need `effects`. Bosses and phases are known with `fights`,
  `encounters` or `effects`: with `signals` or `cues` alone no definitions are read.

### Which log

| Field | Meaning |
| --- | --- |
| `path` | The file. `null` while there is no log yet, and when names are hidden |
| `started` | When it was started: local time in whole seconds, no time zone. `null` without a log |
| `schema_version`, `rules_version`, `engine_version` | See [versions](#versions) |
| `definitions_hash` | See [versions](#versions). `null` when no definitions are read |

A `log` message means that everything before it is over: forget the fight, timers and effects you had. A run can go on in the next log: its `run` message follows. `fight_id` starts
again with each log, so `started` and `fight_id` together identify a fight.

### Trouble with the log

`live` goes on by itself after each of these. `text` is for people and can change.

| `code` | Meaning |
| --- | --- |
| `log_unreadable` | The log or its folder could not be read. It is tried again every second. The same trouble is sent once until the log has something new |
| `log_gone` | The file was moved, renamed or deleted. A fight that was going on stays in `fight` for about a minute, and its clock runs on |
| `unparsed_lines` | `count` lines of this log were not understood so far. Sent at the first one, then each time there are ten times as many. More than a handful means the game changed its log format |

`count` is `null` for the other two. A replay that cannot be read ends the program instead.

### The clock of a run

- The clock stops at the kill of the final boss. When the group leaves an operation it runs on for ten minutes, because people go out
  to switch characters. If nobody is back by then, it stops and goes back to the moment they left.
- When the group resets the instance, the clock starts again, and the pulls from before are not part of the new run. The names of the
  fights count from 1 again too.
- With `--speed 2` count on twice as fast.

### The end of a fight

`fight_ended` has the same object as `fights` in [summary.json](#summaryjson), with `parquet_file` `null`. It comes right after
the `combat_ended` signal, and before the `fight` message that no longer has this fight. Nothing changes it anymore. The game
logs some damage and deaths late, so it usually comes a few seconds after combat. Combat that does not count as a fight, and is
not in `summary.json` either, gets none.

### Timers, effects and cues

Each of `timers`:

| Field | Meaning |
| --- | --- |
| `id`, `target` | Together they identify a bar. `id` is from the definition, `target` has `id` and `name` or is `null` |
| `name` | For display |
| `state` | `running`, `held` (at zero, waiting for the boss) or `canceled` |
| `remaining_secs`, `total_secs` | Seconds left at the moment of the message, and the length of the bar |
| `color`, `icon_ability_id` | See below |

Each of `effects`:

| Field | Meaning |
| --- | --- |
| `id`, `source`, `target` | Together they identify one. `source` and `target` have `id` and `name` |
| `name` | For display |
| `is_mine` | Cast by the player who logs |
| `stacks` | How many |
| `ready` | A cooldown that is up again |
| `display_targets` | Where the definition wants it shown: `raid_frames`, `effects_a`, `effects_b`, `effects_c`, `cooldowns`, `cooldowns_b`, `dot_tracker`, `boss_health`, and `effects_overlay` from older definitions |
| `remaining_secs`, `total_secs` | `remaining_secs` is `null` when only the log can end it, `total_secs` when the length is not known |
| `color`, `icon_ability_id` | See below |

A `cue`:

| Field | Meaning |
| --- | --- |
| `source`, `id` | `timer` or `effect`, and its id |
| `action` | By its `type`: `countdown` with `seconds`, `sound` with a `file` (`null`: speak the text), or `show_text` with a `color`, which can be `null` |
| `text` | Always there, for text to speech. A text that counts down is sent once |

Most timers have their sound turned off in the definitions, and then send no `countdown` and no `sound`. `--all-sounds` turns them
all on; your own definitions can do it for single timers with `audio.enabled`.

- A bar the definition only shows near its end (`show_at_secs`) is not in `timers` before that.
- **Seconds left** are those at `sent_at`. Count down yourself: no message comes only because time passed. With `--speed 2` a
  bar with 10 seconds left ends in 5.
- Colors are red, green, blue and opacity, 0-255.
- **Icons and sounds do not come with the program.** `icon_ability_id` is the game's id of an ability. A `file` such as
  `mechanic-sounds/Adds.mp3` is below `assets/` in this repository. Neither is covered by the BARAS license, see
  [NOTICE.md](../NOTICE.md).

### The fight going on

Totals and lists are those up to now. Every `…_secs` is in seconds into the fight, unless the table says otherwise.

| Field | Meaning |
| --- | --- |
| `fight_id`, `name`, `kind` | As in `summary.json` |
| `area` | Of the fight: `id`, `name`, `difficulty_id`, `difficulty`, `server` |
| `elapsed_secs` | How long it has lasted. Can go back a little at the end, which is known only seconds later |
| `in_combat` | `false` in the seconds after combat, in which the same fight can still go on |
| `boss_id`, `boss_name` | `null` for trash, and until the boss shows up in the log |
| `phase`, `phase_name`, `phase_secs` | `phase_secs` is the time since the phase began |
| `phases`, `counters`, `deaths` | As in `summary.json`. A counter that never changed is there too, with 0 |
| `bosses` | The health bars the BARAS app shows: `entity_id`, `npc_id`, `name`, `hp`, `max_hp`, `shields` |
| `npcs` | Every NPC and companion seen, also the dead, in the order they showed up. Fields below |
| `players` | Totals per player, with the fields of `summary.json` |
| `player_states` | Every player seen: `id`, `name`, `discipline`, `class`, `role`, `team`, `hp`, `max_hp`, `dead`, `target`, `position`, `first_seen_secs`, `last_seen_secs` |
| `incoming_damage` | Who hurts the player who logs: `entity_id`, `name`, `per_second` over the last 20 seconds, `total` |
| `challenges` | As in `summary.json`, with `enabled` (the definition wants it shown), `color`, `columns` (what to show of each player: `total_percent`, `total_per_second`, `per_second_percent`, `total_only`, `per_second_only` or `percent_only`) and `windows` (each time it was on, for a challenge counted per occurrence: `value`, `duration_secs`, `per_second`, `players`) |
| `pvp` | `null` outside PvP. `kind` (`warzone` or `arena`), `killing_blows`, `participation_kills` and `deaths` of the player who logs, their `medals` in the whole match, `won` (an arena round, once decided), `enemies` (ids in `player_states`, without those who were replaced) |

Each of `npcs`:

| Field | Meaning |
| --- | --- |
| `entity_id`, `npc_id`, `name` | `npc_id` is the same for all of its kind |
| `is_companion` | A player's companion |
| `hp`, `max_hp`, `dead`, `lowest_hp_pct` | As the log last showed it |
| `target` | `id` and `name`, or `null`. The name is `null` for somebody the fight has not shown yet |
| `position` | `x`, `y`, `z`, `facing`, or `null` |
| `first_seen_secs`, `last_seen_secs`, `died_at_secs` | `last_seen_secs` is of the last line that had it alive |
| `is_boss`, `is_kill_target`, `show_on_hp_overlay` | From the boss definition |
| `pushes_at`, `hp_markers` | From the boss definition: the health percent at which it leaves without dying, and `hp_pct` and `name` of what happens at others |
| `shields` | Those up now: `name`, `remaining`, `total`, `icon_ability_id` |

### Asking instead of listening

With `--port`, `live` also answers `GET /` on that port with the state as it is now. Ask as often as you like: nothing has
to be read in order, and the seconds left are those of the moment you asked. Only programs on the same computer can reach it.

```sh
baras-cli live --port 47611 > /dev/null &
curl http://127.0.0.1:47611/
```

| Field | Meaning |
| --- | --- |
| `sent_at`, `t`, `at_secs` | As in the messages |
| `log` | The last `log` message |
| `catching_up` | `true` while lines the log already had are read: `fight`, `run`, `last_fight`, `timers` and `effects` are empty until then |
| `fight` | The [fight going on](#the-fight-going-on), or `null` |
| `run` | As in the `run` message |
| `last_fight` | The last [result](#the-end-of-a-fight), also of a fight from before `live` was started, or `null` |
| `timers`, `effects` | As in the [messages](#timers-effects-and-cues) |

- `--with` decides what is filled in, as for the messages. Signals, cues and `fight_ended` are only on standard output.
- The messages are still written: read them or send them nowhere, as above. A full pipe stops `live`, and the port with it.
- Any other path gets a 404. Send the whole request at once: a client gets two seconds for everything.
- Web pages cannot read it, and a request for another host name than `127.0.0.1` or `localhost` gets a 403. For an overlay in
  a browser or OBS start `live` with `--allow-browsers`. Every website open on this computer can then read the state too.

## Parquet columns

One row per log line, in log order. Types are Arrow's. Only the columns marked *null* can be null: elsewhere "nothing"
is `0` or an empty string.

| Column | Type | Meaning |
| --- | --- | --- |
| `timestamp` | timestamp (ms) | Local time, no time zone |
| `line_number` | uint64 | Line in the log, from 1. Use it to order rows with the same time |
| `source_id` | int64 | Who did it. One NPC or companion that was summoned, or one character |
| `source_name` | string | NPC names are in the game's language |
| `source_npc_id` | int64 | Kind of NPC or companion, the same in every log. `0` for players |
| `source_entity_type` | string | `Player`, `Npc`, `Companion` or empty |
| `source_hp`, `source_max_hp` | int32 | Health, as the line has it |
| `source_x`, `source_y`, `source_z` | float32, *null* | Position, in the game's map units |
| `source_facing` | float32, *null* | Direction in degrees. Can be below 0 or above 360 |
| `target_id`, `target_name`, `target_npc_id`, `target_entity_type` | as source | Who it was done to. Same as the source for actions on oneself |
| `target_is_boss` | bool | The target is one of the fight's bosses |
| `target_hp`, `target_max_hp` | int32 | Health, as the line has it |
| `target_x`, `target_y`, `target_z`, `target_facing` | float32, *null* | As source |
| `ability_id`, `ability_name` | int64, string | The ability behind the event. The name is in the game's language |
| `effect_type_id`, `effect_type_name` | int64, string | What kind of line it is, see [ids](#line-kinds) |
| `effect_id`, `effect_name` | int64, string | What happened: damage, a heal, a death, or the buff or debuff |
| `damage` | int32 | Damage before absorbs. `0` when the attack missed |
| `damage_effective` | int32 | Damage that counted. Equal to `damage` when the log gives no other number |
| `damage_absorbed` | int32 | Damage absorbed |
| `damage_type_id`, `damage_type` | int64, string | See [damage types](#damage-types). `0` when the log has none |
| `is_crit` | bool | Critical hit or critical heal |
| `is_reflect` | bool | Reflected damage |
| `defense_type_id` | int64 | Why an attack did not land in full, see [avoidance](#avoidance). `0` for a plain hit |
| `heal_amount` | int32 | The whole heal |
| `heal_effective` | int32 | The part that was not overheal |
| `threat` | float32 | Threat from this event. Can be negative |
| `charges` | int32 | Stacks, on lines that apply or change them |
| `resource_amount` | float32 | Depends on the line: resource spent or restored, fall damage, item rating on a discipline line, durability (0-1) on a durability line |
| `fight_id` | uint32 | Same as in `summary.json` |
| `combat_time_secs` | float32, *null* | Seconds into the fight. Null before combat, held at the end of the fight after it |
| `phase_id`, `phase_name` | string, *null* | Boss phase, English |
| `area_name` | string | In the game's language |
| `boss_name` | string, *null* | From the definitions, English. Null until the boss is recognized |
| `difficulty` | string, *null* | In the game's language |
| `shield_credits` | list, *null* | Whose shields absorbed this hit: structs of `effect_id`, `source_id` and `amount` |
| `raid_encounter_id` | int64, *null* | This and the other `raid_` columns are only on the [raid start and end lines](#rows-you-will-want), and hold what the game wrote. This one is of the boss, the same in every log |
| `raid_pull_id` | uint32, *null* | Another one for each pull. The start and the end of a pull share it |
| `raid_players` | uint8, *null* | Players present, not the group size |
| `raid_difficulty` | uint8, *null* | `1` is story, `2` is veteran and master |
| `raid_nightmare` | bool, *null* | True for master |

## Ids

Names depend on the language of the player's game, ids do not. Filter and group by id.

### Rows you will want

| You want | Filter |
| --- | --- |
| Damage | `effect_id = 836045448945501` |
| Heals | `effect_id = 836045448945500` |
| Deaths | `effect_id = 836045448945493`. The target died, the source killed it |
| Fall damage | `effect_id = 836045448945484` |
| Revives | `effect_id = 836045448945494` |
| Ability uses | `effect_id = 836045448945479` |
| Interrupted casts | `effect_id = 836045448945482` |
| Canceled casts | `effect_id = 836045448945481` |
| Taunts | `effect_id = 836045448945488` |
| Target changes | `effect_id = 836045448953668` (set) and `836045448953669` (cleared) |
| Enter and exit combat | `effect_id = 836045448945489` and `836045448945490`. Logged only for the player who logs |
| Raid start and end | `effect_id = 836045448953671` and `836045448953672`. The game's own bounds of an operation boss pull, since game version 8.0 |

### Line kinds

| `effect_type_id` | Kind |
| --- | --- |
| 836045448945472 | Event: the ids above other than damage and heals |
| 836045448945477 | An effect was applied. Damage and heals are this kind too |
| 836045448945478 | An effect was removed |
| 836045448953666 | Stacks of an effect changed |
| 836045448945473 | Resource spent |
| 836045448945476 | Resource restored |
| 836045448953664 | Area entered |
| 836045448953665 | Discipline changed |
| 836045448953670 | Phase event: raid start and end |
| -1 | Average durability. The log has no id for it, this one is ours |

### Damage types

| `damage_type_id` | `damage_type` |
| --- | --- |
| 836045448940873 | `kinetic` |
| 836045448940874 | `energy` |
| 836045448940875 | `elemental` |
| 836045448940876 | `internal` |

### Avoidance

| `defense_type_id` | Meaning | Did it land? |
| --- | --- | --- |
| 836045448945502 | Miss | no |
| 836045448945503 | Parry | no |
| 836045448945505 | Dodge | no |
| 836045448945507 | Resist | no |
| 836045448945508 | Deflect | no |
| 836045448945506 | Immune | usually not |
| 836045448953649 | Reflected away | no |
| 836045448945509 | Shield roll (tanks) | yes, reduced |
| 836045448945510 | Cover | no |
| 836045448945511 | Absorbed | yes |

### Difficulties

| `difficulty_id` | Difficulty |
| --- | --- |
| 836045448953651 | 8 players, Story |
| 836045448953652 | 8 players, Veteran |
| 836045448953655 | 8 players, Master |
| 836045448953653 | 16 players, Story |
| 836045448953654 | 16 players, Veteran |
| 836045448953656 | 16 players, Master |
| 836045448953658 | 4 players, Story |
| 836045448953657 | 4 players, Veteran |
| 836045448953659 | 4 players, Master |

## Traps

**Rows outside the fight.** A file also has lines from before the fight, and a few seconds from after it. Before combat
`combat_time_secs` is null: add `combat_time_secs IS NOT NULL` to every total, or heals before the fight count. Rows
after the end keep the time of the end and do count in the totals of `summary.json`.

**Duration.** Divide by `duration_ms` from `summary.json`, or by `MAX(combat_time_secs)`. The time between the first and
last row is longer than the fight.

**Gross and effective damage.** DPS in BARAS is `damage`. `damage_effective` is the log's own second number and
is lower when part of the hit was absorbed or did not count, for example on a target that was already dead. It can be 1
higher than `damage` through rounding. Pick one and say which.

**Self damage.** Some abilities hurt their user. Leave out `source_id = target_id` for damage done, keep it for damage
taken.

**Attacks that did not land** are damage rows with `damage = 0` and a `defense_type_id`. They do not change a sum,
but they do change `COUNT(*)` and `AVG`. Count hits with `damage > 0`.

**Absorbed damage has two sources.** A shield someone cast absorbs part of `damage`, and `shield_credits` says
whose it was. A tank's own shield roll (`836045448945509`) has its absorbed part *outside* `damage`, and that part
is nobody's healing. So never add up `damage_absorbed` as healing: use `shield_credits`.

**Shields are healing that is not in the heal rows.** Without them some healers look far too low. When several shields
are up the log does not say which one absorbed a hit, so the split between casters is worked out by the engine.

**Overheal** is `heal_amount - heal_effective`.

**Falls** have the player as the *source*, no target, and the damage in `resource_amount`. They are not damage rows.

**The killing hit can come after the death.** Look a few seconds past the death row, as the example does. A death
the engine only saw as 0 health is in `summary.json` but has no death row.

**Companions are separate.** They have their own `source_id` and type `Companion`, and nothing says who owns them.
Filter on `source_entity_type = 'Player'` or their damage appears beside the players'.

**Group by id, show the name.** Different NPCs share a name, and one NPC type has a new `source_id` every time it
appears. Use `source_npc_id` for the type.

**Health on a row can be old,** mostly for the source. Do not rebuild a boss's health from it: use `boss_hp_changed`.

**Removed effects** can have the affected player as the source instead of the one who cast it.

**Discipline rows** have `effect_id = 0`, because the game's class ids do not fit in an int64. Take the discipline from
`players` in `summary.json` or from the `discipline_changed` signal.

**No time zone.** Times are the clock of the computer that logged. `new Date("2026-01-26T20:00:00")` in JavaScript reads
them as the time zone of whoever looks at your page. Two players' logs of the same fight can also differ by seconds.

**64-bit integers.** Many JavaScript Parquet readers return `BigInt` for ids. Every id seen so far also fits in a
normal number, so `Number(id)` is fine.

**Encoding.** The game writes its logs in Windows-1252, not UTF-8. This matters only if you read or edit the log
yourself: `open(path, encoding="cp1252")`. Everything `baras-cli` writes is UTF-8, except a cut log, which stays as the
game wrote it.
