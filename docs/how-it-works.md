# How the BARAS engine works

This page explains what happens between a line in a combat log and a bar on the screen, and why it is done that way.
Most of it is about the hard cases: what goes wrong if you do the simple thing, and what the engine does instead.

It is written for people building on BARAS, and for the AI tools they use. If you only want results, you don't need any
of it: run `baras-cli` and read its output (see [AGENTS.md](../AGENTS.md)). If you are changing the engine, or copying a
part of it, read the section on that part first. Nearly every rule here exists because a real log broke the simple
version.

Related pages: [dsl.md](dsl.md) for the definition files, [format.md](format.md) for the output of `baras-cli`,
[docs/game-reference.md](game-reference.md) for game terms. SWTOR is not World of Warcraft, so check game
assumptions there before you write code.

## The path of a log line

```text
file → reader → parser → event → processor → signals → effects, timers
                                    ↓                       ↓
                                  fight  ←  counters, phases, shields
```

1. **Reader** (`crates/baras-engine/src/log/follower.rs`). Follows the file the game is writing and hands over whole lines.
2. **Parser** (`crates/baras-engine/src/log/parser.rs`). Turns a line into a `CombatEvent`: time, source, target, ability,
   effect and details. An event is one line and knows nothing about the lines around it.
3. **Processor** (`crates/baras-engine/src/session/processor.rs`). The only place that changes the state of a fight. It works
   in three stages for each event:
   - *Learn from the line.* Who is the local player, health, deaths, the area, new NPCs, which boss this is, targets.
   - *Work out what it means.* Effects, casts and damage become signals. Counters and phases react to them, and to each
     other, until nothing changes. Then the victory trigger and the challenges are checked.
   - *Move the fight forward.* Does this line start or end combat?
4. **Signals** (`crates/baras-engine/src/signal.rs`). Short messages such as "boss detected", "phase changed" or
   "counter changed". Everything after this point listens to signals, not to log lines.
5. **Effects** (`crates/baras-engine/src/effects/`) track buffs, debuffs, DoTs, HoTs and cooldowns.
   **Timers** (`crates/baras-engine/src/timers/`) track boss mechanics. The two are separate systems with separate definitions. Effects
   work without any boss being known.

The order inside step 3 matters. Triggers are checked before combat is ended by the same line, so a line that both kills
the boss and ends the fight still counts as a kill.

**What a fight is made of.** `crates/baras-engine/src/encounter/mod.rs` builds a fight from small parts, each in its own folder:
`lifecycle/` (start and end), `identification/` (which boss), `roster/` (players, NPCs, deaths), `mechanics/` (phases,
counters, shields, victory), `metrics/` (damage and healing), `challenges/`, `revives/`, `shielding/` and `pvp/`.

**Knowledge about one boss belongs in a definition, not in code.** The engine knows what a phase is. It does not know
that a certain boss has three. If you find yourself writing `if boss == ...`, it belongs in `definitions/`.

## Reading the log

### The file is not UTF-8

**The simple way:** read the file as UTF-8. It works until a player or an NPC has an accent in the name. Then the read
fails, or the name is damaged and no longer matches itself.

**What the engine does:** decodes each line as Windows-1252. File: `crates/baras-engine/src/log/events.rs`.

### The last line is often half written

**The simple way:** read to the end of the file whenever it grows. Sooner or later you parse half a line, drop it, then
parse the other half and drop that too.

**What the engine does:** a line counts only once its line ending has arrived. The rest stays in the buffer until the next
read. File: `crates/baras-engine/src/log/follower.rs`.

### Lines have a time but no date

A line starts with `HH:MM:SS.mmm`. The date is only in the file name.

**The simple way:** take the date from the file name, and add a day when the time goes backward. This breaks in three
ways. The game stamps its first lines before it creates the file, so those can be earlier than the file name's time. Lines
can arrive slightly out of order, which looks like midnight. And a parser that starts in the middle of a file, or splits it
between threads, never sees the moment the time went backward.

**What the engine does:** compares every line with the time of the *first line of the file*. Earlier than that means the
next day. This needs no memory of other lines, so any part of the file can be parsed alone. If the first line is twelve
hours or more away from the time in the file name, the date itself is moved by a day. A log is assumed to cross midnight at
most once. File: `crates/baras-engine/src/log/parser.rs`.

This is why a log needs its original name. Rename it and the date is gone.

### Brackets, missing names and strange numbers

- Names can contain brackets, so splitting a line on `[` breaks. The parser matches the outer groups.
- A target of `=` means "same as the source".
- A number after `~` is the amount that had an effect. The number before it is what the hit was worth.
- Lines that cannot be parsed are counted and the first few are logged, never dropped without a trace.
  File: `crates/baras-engine/src/log/dropped.rs`. If that count is not zero after a game patch, the format has changed.

### Use ids, not names

Names are translated: the same boss has a different name in a German log. Ids are the same everywhere. An NPC has two:
the *class id* says what it is, the *log id* says which one. Two adds of the same kind share the first and differ in the
second. Mixing them up is a common mistake: health belongs to a log id, a definition refers to a class id.

## Clocks

### Game time is not your computer's time

**The simple way:** compare a line's time with the system clock to get "seconds left". The two clocks can differ by tens
of seconds, and not by the same amount on every computer. Bars start too full or already empty.

**What the engine does:** never compares them. Between lines, "now" is the last game time seen plus the time that has
passed since, measured with a clock that only counts forward. Late lines never move it back.
File: `crates/baras-engine/src/log/live_clock.rs`. A replay uses the event times alone, so it gives the same answer on every run.

### A quiet log still needs a clock

No lines arrive while a raid runs back, so nothing would end the fight or empty a bar. The caller has to tick the engine
between lines. File: `crates/baras-engine/src/encounter/lifecycle/tick.rs`.

## Where a pull starts and ends

The simple rule is "`EnterCombat` starts a fight and `ExitCombat` ends it". It is right for most trash and wrong for
many bosses. The rules are in `crates/baras-engine/src/encounter/lifecycle/` (`pve.rs`, `tick.rs`, `outcome.rs`) and
`crates/baras-engine/src/encounter/identification/`.

What breaks it, and what the engine does:

- **Combat drops for a moment and comes back.** One kill would become two fights. The engine waits 3 seconds on a boss
  and 1 second on trash. An `EnterCombat` in that window continues the fight, and once the window has passed its
  challenges carry on too.
- **Deaths and damage land just after `ExitCombat`.** The last death would be missing. Events in the window still count,
  but they don't make the fight longer.
- **`ExitCombat` never comes.** The fight would run for minutes. 60 seconds without damage ends it, and the end is set
  back to the last damage. Deaths after that end are dropped.
- **The raid dies and runs back while someone is still in combat.** Two pulls would become one. The fight ends when
  every player is dead, and in most cases when the local player revives at the medcenter.
- **A battle rez writes an `EnterCombat`.** It would start a new fight. The engine continues the running one, because the
  player got up where they fell.
- **The boss resets and is pulled again without leaving combat.** Two pulls would become one. If the definition marks the
  boss as `single_instance`, a new copy of it ends the old pull.
- **The boss is pulled while adds from trash are alive.** The boss fight would start minutes early. The running fight is
  kept as trash and the boss gets its own pull.
- **The raid leaves the area.** Entering an area always ends the fight.

### Kill or wipe

**The simple way:** the boss died, so it was a kill. But some bosses never die in the log. They surrender, leave, or
finish on a scripted event. Others have several bodies that all have to die.

**What the engine does:** a definition says what winning means. By default every entity marked `is_kill_target` must die.
A boss can have a `victory_trigger` instead, and then only that decides. A few bosses drop everyone out of combat in the
middle of the fight. `hold_combat_until_victory` keeps those as one pull. File:
`crates/baras-engine/src/encounter/lifecycle/outcome.rs`.

A trigger can first fire in the seconds after `ExitCombat`. That is still a kill, timed at the exit. If it had already
fired, what comes after the exit does not move the kill time. File: `crates/baras-engine/src/encounter/mechanics/victory.rs`.

The game also does not always log a death, mostly in 16-player raids. Health reaching zero counts as a death too, and the
real line corrects the time and killer if it comes within 3 seconds. After that it is a new death.
File: `crates/baras-engine/src/encounter/roster/deaths.rs`.

## Time between pulls

This is the most common source of wrong numbers. After a wipe the next fight already exists in memory, waiting for
combat. It receives every line written while the raid runs back, buffs up and waits.

**The simple way:** add everything to the current fight. The next pull then starts with deaths from people jumping off a
ledge to reset, a lowest boss health from the last try, and healing done in the hallway.

**What the engine does:** anything counted per pull is limited to the time between entering and leaving combat.

- Deaths are recorded only in combat, or up to the end time of the fight that just ended. Run-back and reset deaths belong
  to no pull. File: `crates/baras-engine/src/encounter/roster/deaths.rs`.
- Damage and healing before the start time are dropped. File: `crates/baras-engine/src/encounter/metrics/events.rs`.
- NPCs join the roster only in combat, and corpses from the last try are not taken for new enemies. A corpse doesn't fire
  `npc_appears` either.
  File: `crates/baras-engine/src/encounter/roster/tracking.rs`.

Stacks of an effect are the exception. They are a state, not a total, so a counter that follows them starts the pull at
the stacks already on the player. File: `crates/baras-engine/src/encounter/mechanics/counter.rs`.

If you add a new total, test it with a log where the raid wipes and jumps to its death before the next pull.

## Revives

**The simple way:** the game applies an effect called Recently Revived, so a player who gets it was revived.

The same effect is used for three other things: at the moment of death, when a script saves players from a fall, and in
some fights as part of a mechanic. Treating all of them as a medcenter revive ends fights that are still going.

**What the engine does:** it is a medcenter revive only if a player got the effect at full health while marked dead, outside
PvP. A battle rez is recognized by its own cast: a player who comes back while someone's rez is pending keeps the fight
going. File: `crates/baras-engine/src/encounter/revives/events.rs`.

## What makes a run, a match, a character

Some answers need more than one fight, and often more than one log. The engine gives them in `baras_engine::facts`, from its
own fights or from records a program kept of them, so that two programs say the same.

- **A run** is the pulls made in one server instance, up to the kill of the final boss. A crash or a relog does not end it:
  NPC ids and boss kills show whether the next visit is the same instance. An operation is cleared when every required
  boss of that difficulty is dead, a flashpoint when the final boss is. Which bosses are required comes from the
  definitions.
- **An arena match** ends when one side has two rounds, or when the log says so.
- **A character** can be renamed or change server. The log's player id tells who it is.

What a player prefers to see is not decided there: names of runs, notes, filters and archived logs belong to the app.
Files: `crates/baras-engine/src/facts/`, difficulties in `crates/baras-types/src/difficulty.rs`.

## Logs that start in the middle

A normal log begins with the line that says which area you are in. After a crash or a disconnect the new log has no such
line. Without an area there are no definitions: no boss, no phases and no timers for the rest of the evening.

**What the engine does:** notices that the first event is not an area line and marks the log. If the new log shows the same
player still in the place where the previous log ended, it carries over the area and the discipline. `Live` knows that from
the log it followed until then, the app from what it saved for the previous log. If anything doesn't fit, it leaves the area
unknown, because a wrong area is worse than none. `Live` cannot help when it is started after the disconnect.
Files: `crates/baras-engine/src/engine/area_resume.rs`, `crates/baras-engine/src/log/newest.rs`,
`crates/baras-core/src/history/resume.rs`.

Two related details:

- A boss first seen at 40% did not just cross 50%. The first health reading is a starting point and crosses nothing.
- A buff that was already running has no "applied" line. For some effects a change in charges is enough to start tracking.

## Not everyone logs the same fight

Each player's log is written from their own point of view. In a fight with several bosses, a player only logs the casts of
a boss they have used an ability on or set as focus target.

**The simple way:** start a phase on a boss's cast. It works in your log. For half the raid the phase never starts, and
everything that depends on it is wrong.

**What the engine does:** nothing can bring back a line that was never written, so this is a rule for definitions. Use
something every player logs for phases, such as a boss's health or an add appearing. If a cast is the best signal, put it
in an `any_of` beside one that everybody has.

The same goes for comparing two logs of one pull. Times differ slightly between players and so do the events. Match on boss,
rough start time and characters, never on exact times.

## Who is the local player

**The simple way:** the first player in the file is the one who wrote it. In a raid that is often someone else.

**What the engine does:** uses only lines that the game writes for the local player: entering an area and entering combat.
Until one of those arrives, the local player is unknown. File: `crates/baras-engine/src/session/players.rs`.

### Disciplines

The game logs a line when a player's discipline changes, but enemies in PvP never get one. The engine narrows theirs down
from the abilities they use, and only from casts, damage and healing. An effect line can name the affected player as its
source, so it proves nothing. File: `crates/baras-engine/src/session/players.rs`.

An effect limited to certain disciplines never matches a player whose discipline is unknown. A missing icon is better than
the wrong one. File: `crates/baras-engine/src/effects/tracker/filters.rs`.

## What counts as boss damage

**The simple way:** the NPC with the most health is the boss. That counts big adds and misses bosses that share a health
pool or come in pairs.

**What the engine does:** an NPC is a boss only if the area's definition marks it with `is_boss`. NPCs that are not listed
are adds. A small table in the code covers only places that have no definition. Files: `crates/baras-engine/src/dsl/area_bosses.rs`,
`crates/baras-engine/src/game_data/bosses.rs`.

## Shields and absorbed damage

The log says how much of a hit was absorbed. It does not say by which shield, or who cast it.

**The simple way:** give it to the last shield applied. With two healers and a few defensive abilities that is wrong much of
the time.

**What the engine does:** keeps every live shield on a target in the order they were cast, with an estimate of how much each
can hold, and spends them in that order. It allows for shields that break without a line, shields whose removal arrives
late, recasts, and tank shield procs that are not cast shields at all. It keeps track between pulls too, because a shield
cast before the pull absorbs damage in it. Files: `crates/baras-engine/src/encounter/shielding/`.

This is an estimate. Treat shares between healers as close, not exact.

Boss shields are something else: a definition gives their size and what starts and ends them, and the engine subtracts the
damage they absorb. File: `crates/baras-engine/src/encounter/mechanics/boss_shields.rs`.

## Effects

The rules are in `crates/baras-engine/src/effects/tracker/`.

### The removal line decides, the duration is a guess

**The simple way:** start a countdown and remove the effect at zero. Alacrity, extensions and server delay make that wrong
by a second or more, and a refresh that arrives just after your zero creates a second copy.

**What the engine does:** the game's removal line ends an effect. The duration only hides it when that line is late. For a
few seconds after that, a refresh can still bring it back. File: `crates/baras-engine/src/effects/tracker/tick.rs`.

### Removals can arrive late, or without a source

- When a DoT is applied again, the removal of the *old* one can be logged up to a second *after* the new one. Obeying it
  deletes a DoT that is still running. The engine ignores a removal that comes right after a refresh.
  File: `crates/baras-engine/src/effects/tracker/apply.rs`.
- When an NPC disappears, its effects are removed by a line with an empty source `[]`. If you look effects up by source and
  target you will not find it. The engine clears what a target carried when that target dies, and lets the duration end the
  rest. Don't write a fallback that removes any effect with the same name. It would take other players' copies with it.
- Entering an instance writes the area line twice, with the running effects listed in between. Clearing effects on both
  throws away the list. The engine clears only when the area changes. File: `crates/baras-engine/src/effects/tracker/signal.rs`.

### Two casters, one target

Two healers can each have a HoT on the same player, so an effect is stored by source *and* target. A few buffs are the
opposite: only one can exist per target, whoever cast it. A definition says which with `single_instance_per_target` and
`refresh_scope`.

### The logged target of a cast is often wrong

For most casts the game writes the caster as the target. The engine follows each player's target changes and uses that
instead. A friendly ability cast with an enemy targeted lands on the caster.
Files: `crates/baras-engine/src/session/emit.rs`, `crates/baras-engine/src/effects/tracker/signal.rs`.

## When one thing drives another

A timer can start a phase. The phase can reset a counter. The counter can start another timer.

**The simple way:** check timers, then counters, then phases, once per line. Whatever depends on something checked later is
one line late, or never happens.

**What the engine does:** two loops, both limited.

- Counters and phases take turns on the same event until neither changes. Each signal is used once, so nothing is counted
  twice. File: `crates/baras-engine/src/session/processor.rs`.
- Timers that start, end or are canceled go back to shields, counters and phases, and the result goes back to the timers.
  File: `crates/baras-engine/src/encounter/mechanics/timer_events.rs`.

A circular definition stops at the limit and does not hang the program.

### A timer ends at its own time

**The simple way:** look for finished timers whenever a line arrives. But a timer rarely ends exactly on a line. A phase
that follows it then starts late, and by a different amount live, where the engine is also ticked between lines. Two
timers that end between the same two lines count once instead of twice. A cast that comes just after a timer's end is
handled before it, so a counter is reset first and raised after, instead of the other way round.

**What the engine does:** before every line and every tick it runs what was due until then, one end at a time, in order of
time. An end carries its own time, and so does everything that follows from it: a phase, a counter, the next timer in a
chain. That timer can end before the line too. Triggers on combat time (`time_elapsed`) work the same way. A fight that ends
because no lines come is over at that moment, so later ends don't count for it. File: `crates/baras-engine/src/engine/mod.rs`.

If you add a system, decide which side it is on. Things that feed the fight (timers, counters, phases) must behave the same
live and in a finished log. Things that are only shown (colors, sounds, which overlay) must never feed back into it.

## Fixed and dynamic boss timers

A **fixed** timer has a trigger and a length: when the boss casts this, count down 30 seconds. It is easy to write and easy
to check, and it is right when the boss follows a schedule.

Many bosses don't. They have a list of abilities with cooldowns and priorities, and use the first one that is ready at
their next turn. A cast can slip because something more important was ready, because of a stun, or because a phase changed.
A fixed bar then reaches zero with nothing happening.

A **dynamic** timer names the ability it waits for. The engine keeps a model of what the boss can cast, updates it with
every cast it sees, and moves the bar to the next likely cast. The code is in `crates/baras-engine/src/timers/reactive/`. Its rules:

- **Only shown, never used.** A dynamic timer cannot drive a phase, a counter, a condition or another timer. A guess must
  not change what the log says happened. A definition that tries is refused.
- **Bars don't jump around.** Small changes in the forecast are ignored, and a bar that runs out early waits at zero for a
  moment. File: `crates/baras-engine/src/timers/active/shown.rs`.
- **Sounds follow the bar on screen,** never the forecast behind it. A countdown that disagrees with the bar is worse than
  none. Files: `crates/baras-engine/src/timers/audio/`.
- **It falls back.** Without a model, the bar runs for its written length like a fixed timer.

The code and the boss models are open source like the rest of the project. The format of the `*.model.json` files is **not a
public interface**. It follows what the engine needs and can change in any release, without a version number or notes. Use
the timers through the engine. Don't build a tool that reads the model files.

## Live and finished logs

The app follows a live log one line at a time. A finished log is parsed on all cores at once, then processed in order,
because the state of a fight depends on every line before it. Both use the same parser, processor and definitions, and both
should give the same fights. When they differ, that is a bug.

So nothing may depend on how often the engine is called. A value takes its time from the line or the timer it comes from,
never from the last tick.

If you copy one path and simplify the other, they drift apart, and users see different numbers for the same pull depending
on when they opened it.

## Before you change or copy something

- Look for the reason first. Code that looks redundant is usually there for a log you haven't seen.
- Test with real logs: a wipe with a reset, a kill with a death in the last second, a night that crosses midnight, a log
  that starts after a crash, a 16-player raid, and a fight with two bosses.
- Never rebuild fights or timers in a script beside the engine. Use its output. A second version of the rules is wrong
  in different places.
- If the engine is wrong, fix it here. Everyone who uses it gets the fix.
