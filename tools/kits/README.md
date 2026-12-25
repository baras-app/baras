# Class kits

Reads the game data extractor's output and writes, for one class pair:

- `definitions/talents/<pair>.toml`: the talent choices of every discipline, both factions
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

A new pair goes into `PAIRS` in `gamedata.py`.
