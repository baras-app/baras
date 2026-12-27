"""Talents, passives and gear that change a shipped effect nothing accounts for. See README.md."""

import re
import tomllib
from collections import defaultdict
from csv import DictReader
from dataclasses import dataclass, replace
from pathlib import Path

from gamedata import DISC_MIRROR, Change, GameData, branches, is_passive, num

GEAR_NAMES = Path(__file__).with_name("gear_names.csv")
COOLDOWN_KINDS = {"cooldown", "charges"}


@dataclass
class Tracked:
    entry: dict
    ids: set[int]
    fqns: dict[str, float]  # ability → length without talents or passives, both sides of a mirror pair
    tags: set[str]
    charges: float  # it starts with
    is_cooldown: bool
    is_debuff: bool  # not a DoT

    def is_for(self, side: str) -> bool:
        return side in self.entry.get("disciplines", [side])

    def is_touched(self, change: Change) -> bool:
        if (change.kind in COOLDOWN_KINDS) != self.is_cooldown:
            return False
        if change.kind == "stacks" and "default_stacks" not in self.entry:
            return False
        if change.kind == "refresh" and self.is_debuff:
            return False
        return change.key in self.fqns or change.key in self.tags


# ─── Conditions ────────────────────────────────────────────────────────────

def applies(condition: dict, side: str, is_picked: bool) -> bool:
    """For this discipline, with every talent and gear picked or none"""
    match condition["type"]:
        case "discipline":
            return side in condition["disciplines"]
        case "talent" | "gear":
            return is_picked
        case "all_of":
            return all(applies(c, side, is_picked) for c in condition["conditions"])
        case "any_of":
            return any(applies(c, side, is_picked) for c in condition["conditions"])
        case "not" if condition["condition"]["type"] == "discipline":
            return not applies(condition["condition"], side, is_picked)
    return True


def mentions(condition: dict, pick: tuple[str, str]) -> bool:
    inner = [*condition.get("conditions", []), *filter(None, [condition.get("condition")])]
    return (condition["type"], condition.get("id")) == pick or any(mentions(c, pick) for c in inner)


# ─── Tooltips ──────────────────────────────────────────────────────────────

class Tooltips:
    """Changes only the words of a tooltip have"""

    def __init__(self, names: dict[str, set[str]]):
        self.names = names  # lower case name → ability fqns
        name = "(?:" + "|".join(sorted(map(re.escape, names), key=len, reverse=True)) + r")\b"
        self.name = re.compile(rf"\b{name}", re.I)
        some = rf"(?P<names>\b{name}(?:(?:'s)?(?: burn| bleed)?(?:,? and |,? or |, )(?:your )?{name})*)"
        self.patterns = [(kind, re.compile(p, re.I)) for kind, p in (
            ("cooldown", rf"cooldowns? (?:of|on|for) (?:your |the )?{some}"),
            ("cooldown", rf"{some}(?:'s)? (?:active )?cooldown"),
            ("cooldown", rf"{some} has no cooldown"),
            ("cooldown", rf"{some}(?:(?!\b{name}).)*?\bits cooldown"),
            ("charges", rf"{some} (?:now )?(?:gets|gains|has) (?:an?|one|two|three|\d) (?:additional |extra )?charge"),
            ("refresh", rf"refresh\w* (?:and tick )?(?:the duration of )?(?:your )?{some}"),
            ("duration", rf"(?<!for the )(?<!refresh the )(?<!refreshes the )durations? of (?:your )?{some}"),
            ("duration", rf"{some}(?:'s)? (?:duration|lasts? (?:for )?\d)"),
        )]

    def changes(self, sentence: str) -> list[Change]:
        out = []
        for kind, pattern in self.patterns:
            for m in pattern.finditer(sentence):
                amount, is_percent = None, False
                if kind == "cooldown":
                    before, after = sentence[:m.end()], sentence[m.end():]
                    if secs := re.match(r"(?: is| are)?(?: (?:reduced|decreased))? by (\d+(?:\.\d+)?) second", after):
                        amount = -float(secs[1])
                    elif re.search(r"(?:finish|reset|refresh)\w* (?:\w+ ){0,2}cooldown", before, re.I):
                        amount, is_percent = -1.0, True
                out += [Change(kind, fqn, amount, is_percent) for fqn in self.named(m["names"])]
        return out

    def named(self, text: str) -> list[str]:
        return [f for n in self.name.findall(text) for f in sorted(self.names[n.lower()])]


def sentences(text: str) -> list[str]:
    return re.split(r"(?<=[.!?]) (?=[A-Z])", text)


# ─── Check ─────────────────────────────────────────────────────────────────

class Coverage:
    def __init__(self, drafts, effects: Path, gear: dict[str, list[dict]]):
        self.gd: GameData = drafts.gd
        self.drafts, self.gear = drafts, gear
        # Every effect of an ability has its id in the upper half of its own
        self.by_id = {int(r["global_combat_id"]) >> 32: f for f, r in self.gd.abilities.items()}
        self.tracked = [self.track(e) for path in sorted(effects.glob("*.toml"))
                        for e in tomllib.loads(path.read_text(encoding="utf-8")).get("effect", [])
                        if branches(e["trigger"])[0].get("source") == "local_player"]
        sides = set(drafts.imperial) | {DISC_MIRROR[d] for d in drafts.imperial}
        ours = {f for t in self.tracked if any(t.is_for(s) for s in sides) for f in t.fqns}
        known = {f for f in drafts.owners if f.startswith("abl.")} | ours
        self.fqn_of = {n["id"]: f for f in {*drafts.owners, *known, *filter(None, map(self.gd.mirror, known))}
                       if (n := self.gd.node(f))}
        names = defaultdict(set)
        for fqn in known:
            row = self.gd.abilities.get(fqn)
            if row and row["name"] and (fqn in ours or not is_passive(row)):
                names[row["name"].lower()].add(fqn)
        self.tooltips = Tooltips(names)

    def track(self, entry: dict) -> Tracked:
        starts = branches(entry["trigger"])
        ids = {x for t in starts for x in t.get("effects", []) + t.get("abilities", []) if isinstance(x, int)}
        shown = entry.get("display_targets") or entry.get("display_target") or []
        is_cooldown = "cooldowns" in ([shown] if isinstance(shown, str) else shown)
        fqns, tags, charges, kinds = {}, set(), 0, set()
        for fqn in filter(None, (self.by_id.get(i >> 32) for i in ids)):
            rows = [r for r in self.gd.effects.get(fqn, [])
                    if any(t["type"] == "ability_cast" for t in starts) or int(r["effect_id"]) in ids]
            row = next((r for r in rows if r["is_hidden"] != "True"), {})
            tags |= {x for r in rows for x in r["other_tags"].split(";") if x}
            kinds |= {r["kind"] for r in rows}
            charges = num(row.get("initial_charges")) or charges
            secs = num(self.gd.abilities[fqn]["cooldown"] if is_cooldown else row.get("duration_secs")) or 0
            for f in filter(None, (fqn, self.gd.mirror(fqn))):
                fqns.setdefault(f, secs)
        return Tracked(entry, ids, fqns, tags, charges, is_cooldown, kinds == {"debuff"})

    def resolve(self, change: Change) -> Change:
        return replace(change, key=self.fqn_of.get(change.key, change.key).removeprefix("tag.abl."),
                       needs=tuple(self.fqn_of.get(n, n) for n in change.needs))

    def abilities(self, key: str) -> set[str]:
        """The abilities a change to this ability or tag can be about in a tooltip. The game keeps old abilities next to
        new ones of the same name, so a talent can still change one nobody has"""
        if row := self.gd.abilities.get(key):
            return self.tooltips.names.get(row["name"].lower(), set())
        return {f for f in self.drafts.owners for r in self.gd.effects.get(f, []) if key in r["other_tags"].split(";")}

    def sources(self, imperial: str) -> list[tuple[str, str, tuple[str, str] | None, str]]:
        """(ability fqn, name, what a condition on it says, where it is from) of all that can change an effect"""
        out = []
        for fqn, owners in self.drafts.owners.items():
            if imperial in owners and (fqn in self.drafts.needs or fqn.startswith("tal.")
                                       or is_passive(self.gd.abilities.get(fqn))):
                pick = self.drafts.ids[imperial].get(fqn)
                out.append((fqn, self.gd.abilities[fqn]["name"], pick and ("talent", pick),
                            "talent" if pick else "passive"))
        with open(GEAR_NAMES, encoding="utf-8") as f:
            items = {r["item_name"].removesuffix(" Package"): "abl.itm." + r["ability"] for r in DictReader(f)}
        for g in self.gear.get(imperial, []):
            if g["name"] in items:
                out.append((items[g["name"]], g["name"], ("gear", g["id"]), g["slot"]))
            else:
                print(f"{imperial}: {g['name']} is not in {GEAR_NAMES.name}")
        return sorted(out, key=lambda s: (s[3] == "passive", s[1]))

    def found(self, imperial: str, sources: list) -> dict[str, list[tuple[Change, str, str]]]:
        """Ability fqn → (change, sentence, data or tooltip)"""
        texts = {fqn: sentences(self.gd.description(fqn)) for fqn, *_ in sources}
        out = defaultdict(list)
        for fqn, *_ in sources:
            for c in map(self.resolve, self.gd.changes(fqn)):
                has = [f for f in c.needs if imperial in self.drafts.owners.get(f, [])]
                if c.needs and not has:
                    continue
                owner = next((f for f in has if f in texts), fqn)
                named = [s for s in texts[owner] if c.key in self.tooltips.named(s)]
                exact = [s for s in named if any((x.kind, x.key) == (c.kind, c.key) for x in self.tooltips.changes(s))]
                said = next(iter(exact + named), " ".join(texts[owner]))
                out[owner].append((c, said, "data"))
        data = {(f, c.kind, a) for f, found in out.items() for c, *_ in found for a in self.abilities(c.key)}
        for fqn, *_ in sources:
            for s in texts[fqn]:
                # Passives merged into one keep their sentence in both tooltips
                same = [f for f in texts if s in texts[f]]
                out[fqn] += [(c, s, "tooltip") for c in dict.fromkeys(self.tooltips.changes(s))
                             if not any((f, c.kind, c.key) in data for f in same)
                             and not (c.key == fqn and c.kind != "cooldown")]
        return out

    # ─── Is it covered ─────────────────────────────────────────────────────

    def is_covered(self, t: Tracked, side: str, change: Change, said: str, pick, constant: list[Change]) -> bool:
        same = [x for x in self.tracked if x.is_for(side) and x.is_cooldown == t.is_cooldown and x.ids & t.ids]
        if pick:
            return any(self.has_pick(x.entry, side, pick) for x in same)
        return any(self.has_passive(x, side, change, said, constant) for x in same)

    def has_pick(self, e: dict, side: str, pick: tuple[str, str]) -> bool:
        if pick[1] in e.get("comes_from", []):
            return True
        groups = [e.get("conditions", []), *(m.get("conditions", []) for m in e.get("modifiers", []))]
        return any(any(mentions(c, pick) for c in g) and all(applies(c, side, True) for c in g) for g in groups)

    def has_passive(self, t: Tracked, side: str, change: Change, said: str, constant: list[Change]) -> bool:
        e = t.entry
        modifiers = [m for m in e.get("modifiers", []) if all(applies(c, side, False) for c in m.get("conditions", []))]
        if change.kind == "stacks":
            return e["default_stacks"] == t.charges + change.amount
        if change.kind == "charges":
            return e.get("ignore_refreshes", False)
        if change.kind == "refresh":
            by = {i >> 32 for f in self.tooltips.named(said) for i in self.gd.ability_ids(f)}
            refreshing = [r["ability"] if isinstance(r, dict) else r for r in e.get("refresh_abilities", [])]
            return (any(isinstance(i, int) and i >> 32 in by for i in refreshing)
                    or any(m.get("refill_duration") for m in modifiers))
        fixed = [m for m in modifiers if "trigger" not in m]
        if change.is_constant:
            length = e.get("duration_secs", 0) + sum(m.get("adjust_duration_secs", 0) for m in fixed)
            for fqn, base in t.fqns.items():
                mine = [c for c in constant if c.kind == change.kind and (c.key == fqn or c.key in t.tags)]
                expected = base + sum(c.amount * base if c.is_percent else c.amount for c in mine)
                if change in mine and abs(length - expected) < 0.01:
                    return True
        return any(self.fits(m, change) for m in modifiers if ("trigger" not in m) == change.is_constant)

    def fits(self, m: dict, change: Change) -> bool:
        if change.is_percent:
            return change.amount == -1 and m.get("cancel", False)
        return change.amount is None or abs(m.get("adjust_duration_secs", 0) - change.amount) < 0.01

    # ─── Output ────────────────────────────────────────────────────────────

    def print(self):
        lines, untracked = defaultdict(list), defaultdict(list)
        for imperial in self.drafts.imperial:
            sides = (imperial, DISC_MIRROR[imperial])
            sources = self.sources(imperial)
            found = self.found(imperial, sources)
            constant = [c for fqn, _, pick, _ in sources if not pick for c, *_ in found[fqn] if c.is_constant]
            for fqn, name, pick, kind in sources:
                for change, said, origin in found[fqn]:
                    touched = [t for t in self.tracked if t.is_touched(change)]
                    for side in sides:
                        for t in touched:
                            if t.is_for(side) and not self.is_covered(t, side, change, said, pick, constant):
                                key = (name, pick[1] if pick else kind, t.entry["id"], describe(change), origin, said)
                                if side not in lines[key]:
                                    lines[key].append(side)
                    if imperial in self.drafts.owners.get(change.key, []):
                        ability = self.gd.abilities[change.key]["name"]
                        named = self.tooltips.names.get(ability.lower(), set())
                        if (not any(named & t.fqns.keys() and t.is_for(s) for t in self.tracked for s in sides)
                                and imperial not in untracked[ability, name]):
                            untracked[ability, name].append(imperial)
        print(f"\nNot covered by a modifier or condition: {len(lines)}")
        for (name, what, effect, change, origin, said), sides in lines.items():
            print(f"\n{', '.join(sides)}\n  {name} ({what}) -> {effect}: {change} [{origin}]\n    {said}")
        print("\nChanges to abilities no effect tracks:")
        for (ability, name), owners in sorted(untracked.items()):
            if owners:
                print(f"  {ability}: {name} ({', '.join(owners)})")


def describe(c: Change) -> str:
    if c.amount is None:
        return c.kind
    if c.is_percent:
        return f"{c.kind} {c.amount:+.0%}"
    return f"{c.kind} {c.amount:+g}" + (" s" if c.kind in ("cooldown", "duration") else "")
