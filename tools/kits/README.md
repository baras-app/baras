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

Tacticals and legendary implants (`[[tree.gear]]`) are listed by hand, and running it again keeps them. List only gear that
people wear and that changes an effect in `definitions/effects/`.

**Names are the ones players see.** The game keeps old effects under reworked ones, so an ability or effect name in the
data can be one nobody sees. Gear is named after its item: `gear_names.csv` has the item of every tactical and legendary
implant, next to the hidden name of its ability. Gear that is not in it has no item, so it cannot be worn.

**One entry per mirror pair.** `name` is the Imperial name of an effect and `mirror_name` the Republic one, with the ids of
both in one trigger. Use `{ability}` or `{effect}` as `display_text` only where the log has the visible name.

A new pair goes into `PAIRS` in `gamedata.py`.
