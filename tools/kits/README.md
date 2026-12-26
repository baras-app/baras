# Class kits

Reads the game data extractor's output and writes, for one class pair:

- `definitions/talents/<pair>.toml`: the talent choices of every mirror pair of disciplines, once, with what each faction
  sees of a talent
- `<drafts>/<pair>.toml`: draft effects (buffs, DoTs, debuffs, cooldowns) nothing in `definitions/effects/` tracks yet

```
python3 tools/kits/generate.py powertech_vanguard --extractor ~/path/to/extractor --drafts ~/some/folder
```

The extractor checkout needs its `data/extracted` output. The tool never writes to `definitions/effects/`: pick entries
from the drafts by hand, then check them against logs with `baras-cli effects`. After curating, run it again: what is
covered no longer shows up in the drafts.

The comment above each draft names the ability in the game data, its stacks or charges, and the passives already counted
into its length. Mirrored talents share the Imperial id, which is what `conditions` on effects refer to.

`definitions/talents/gear.toml` has every tactical and legendary implant with the classes that can equip it: that is the
origin class only, never the discipline. The app dims those that change no effect of the discipline. `default_gear` of a
tree is set by hand from the current builds, and running it again keeps it.

**Names are the ones players see.** The game keeps old effects under reworked ones, so an ability or effect name in the
data can be one nobody sees. Gear is named after its item: `gear_names.csv` has the item of every tactical and legendary
implant, next to the hidden name of its ability, and for tacticals the `icon` to copy into `gear.toml`. Gear that is not in it has no item, so it cannot be worn.

**One entry per mirror pair.** `name` is the Imperial name of an effect and `mirror_name` the Republic one, with the ids of
both in one trigger. Use `{ability}` or `{effect}` as `display_text` only where the log has the visible name.

**What is not covered.** Every run ends with the talents, discipline passives and listed gear that change a cooldown, a
duration, a refresh or the charges of an effect we ship, when nothing in `definitions/effects/` accounts for it. A talent
or item is covered by a condition on its id, a passive by a modifier (or a length) that fits it, for every discipline that
has it on both sides. `[data]` means the change is in the game data, `[tooltip]` that only the words say so; where the data
has a talent change something else, the data wins. Check a line against a log before writing the modifier. The last list
has the talents that change abilities no effect tracks, for when one is added.

The check reads tooltips by their usual wording. It does not see a new wording, an active ability that changes another
one, a wrong number on a talent's modifier, or a higher stack limit (the log has the stacks).

A new pair goes into `PAIRS` in `gamedata.py`.

## Numbers

```
python3 tools/kits/numbers.py
```

Lists every shipped effect whose length or alacrity flag is not what `assets/game-data` has for the abilities and effects
in its trigger: the cooldown of a cooldown bar (with or without the cast time), whether alacrity shortens it, and how long
a buff or debuff lasts. It needs no extractor. Modifiers are not read, so an effect whose length a discipline passive
changes is listed until it is accepted.

`--accept` writes what differs now to `accepted_numbers.csv`, with a `why` column to fill in by hand. An accepted line
holds for those two numbers only: after a patch, a number that moved on either side is listed again, and so is an accepted
line that no longer applies. Exit code 1 when there is anything to look at.
