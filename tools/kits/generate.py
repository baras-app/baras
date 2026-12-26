"""Talent trees and draft effects of one class pair. See README.md."""

import argparse
import json
import re
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

from coverage import Coverage
from gamedata import DISC_MIRROR, PAIRS, GameData, branches, is_passive, num

DEFINITIONS = Path(__file__).resolve().parents[2] / "definitions"
MIN_COOLDOWN = 9.0
SKIP_KINDS = {"cc", "snare", "root", "other"}


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", text.lower()).strip("_")


# ─── TOML ──────────────────────────────────────────────────────────────────

def value(v) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        return repr(round(v, 3))
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {value(x)}" for k, x in v.items()) + " }"
    if isinstance(v, list):
        if isinstance(v[0], dict) and "adjust_duration_secs" in v[0]:
            return "[\n" + "".join(f"  {value(x)},\n" for x in v) + "]"
        return "[" + ", ".join(value(x) for x in v) + "]"
    return str(v)


def table(header: str, entry: dict, notes: list[str] = ()) -> str:
    lines = [*(f"# {n}" for n in notes), header]
    return "\n".join(lines + [f"{k} = {value(v)}" for k, v in entry.items() if v not in (None, [])]) + "\n"


# ─── Talents ───────────────────────────────────────────────────────────────

def talent_ids(gd: GameData, imperial: str) -> dict[str, str]:
    """Choice → id, the Imperial name for both mirrors"""
    out = {}
    choices = [f for row in gd.disciplines[imperial].choices.values() for f in row]
    for fqn in choices:
        out[fqn] = slug(gd.abilities[fqn]["name"])
    for row in gd.disciplines[DISC_MIRROR[imperial]].choices.values():
        for fqn in row:
            theirs = next((f for f in choices if gd.mirror(f) == fqn or gd.mirror(fqn) == f), None)
            if theirs is None:
                print(f"no mirror: {fqn}", file=sys.stderr)
            out[fqn] = out[theirs] if theirs else slug(gd.abilities[fqn]["name"])
    return out


def faces(gd: GameData, name: str, ids: dict[str, str]) -> dict[str, tuple[int, bool, dict]]:
    """Talent id → level, default, and what this discipline's side sees of it"""
    disc, out = gd.disciplines[name], {}
    for level, row in disc.choices.items():
        for column, fqn in enumerate(row, 1):
            ability = gd.abilities[fqn]
            out[ids[fqn]] = (level, disc.defaults.get(level) == fqn, {
                "name": ability["name"], "icon": ability["icon"], "description": gd.description(fqn), "column": column,
            })
    return out


def tree(gd: GameData, imperial: str, ids: dict[str, str], gear: list[str]) -> str:
    body = ["\n".join(["[[tree]]", f"discipline = {value(imperial)}", f"default_gear = {value(gear) if gear else '[]'}"]) + "\n"]
    theirs = faces(gd, DISC_MIRROR[imperial], ids)
    for talent, (level, is_default, face) in faces(gd, imperial, ids).items():
        mirror = theirs.pop(talent, None)
        if mirror is None or mirror[0] != level:
            sys.exit(f"{imperial}: {talent} is not the same talent on the Republic side")
        if mirror[1] != is_default:
            print(f"{imperial}: {talent} is a default on one side only, the Imperial one is used")
        body.append(table("[[tree.talent]]", {"id": talent, "level": level, "is_default": is_default or None})
                    + table("[tree.talent.imperial]", face) + table("[tree.talent.republic]", mirror[2]))
    if theirs:
        sys.exit(f"{imperial}: only on the Republic side: {', '.join(theirs)}")
    return "\n".join(body)


def default_gear(path: Path) -> dict[str, list[str]]:
    """Imperial discipline → the tacticals and implants of the build we ship, set by hand"""
    if not path.exists():
        return {}
    return {t["discipline"]: t.get("default_gear", []) for t in tomllib.loads(path.read_text(encoding="utf-8"))["tree"]}


# ─── Effects ───────────────────────────────────────────────────────────────

def tracked(folder: Path) -> tuple[set[tuple[str, int]], set[int]]:
    """(trigger kind, id) of every shipped effect, and the ids a shipped cooldown starts on"""
    all_ids, cooldowns = set(), set()
    for path in folder.glob("*.toml"):
        for e in tomllib.loads(path.read_text(encoding="utf-8")).get("effect", []):
            found = {(t["type"], x) for t in branches(e["trigger"])
                     for x in t.get("effects", []) + t.get("abilities", []) if isinstance(x, int)}
            all_ids |= found
            ids = {x for _, x in found}
            shown = e.get("display_targets") or e.get("display_target") or []
            if any(s.startswith("cooldowns") for s in ([shown] if isinstance(shown, str) else shown)):
                cooldowns |= ids
    return all_ids, cooldowns


def overlay(r: dict, passive: bool) -> str | None:
    if r["is_hidden"] == "True" or r["kind"] in SKIP_KINDS or "buff.social" in r["tags"]:
        return None
    if r["slot"] == "positive":
        return "raid_frames" if r["kind"] == "hot" else "effects_a"
    if r["slot"] == "negative" and r["kind"] in ("dot", "debuff"):
        return "dot_tracker" if r["kind"] == "dot" else "effects_b"
    return None


class Drafts:
    def __init__(self, gd: GameData, pair: str):
        self.gd = gd
        self.imperial = [d for d in DISC_MIRROR if gd.disciplines[d].class_name == PAIRS[pair]]
        self.ids = {d: talent_ids(gd, d) for d in self.imperial}
        self.tracked, self.tracked_cooldowns = tracked(DEFINITIONS / "effects")
        self.owners = defaultdict(list)  # ability or talent fqn → Imperial disciplines that have it
        self.needs = {}  # fqn → talent id, where it is a choice
        self.shared = set()
        for name in self.imperial:
            disc = gd.disciplines[name]
            own, base = gd.granted(disc)
            choices = {f for row in disc.choices.values() for f in row}
            self.shared |= base - own
            for fqn in own | base | choices:
                self.owners[fqn].append(name)
            for fqn in choices:
                self.needs[fqn] = self.ids[name][fqn]
        self.stats = defaultdict(list)  # (stat, ability fqn or tag) → (talent fqn, value)
        for fqn in self.owners:
            for stat, amount, key in gd.talent_stats(fqn):
                self.stats[stat, key.removeprefix("tag.abl.")].append((fqn, amount))

    def write(self, path: Path):
        body = []
        for fqn in sorted(self.owners, key=lambda f: (-len(self.owners[f]), f)):
            row = self.gd.abilities.get(fqn)
            if row and fqn.startswith("abl."):
                body += [x for x in (self.cooldown(fqn, row), *self.effects(fqn, row)) if x]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("version = 3\n\n" + "\n".join(body), encoding="utf-8")
        print(f"{path}: {len(body)} drafts")

    def cooldown(self, fqn: str, row: dict) -> str | None:
        ids, secs = self.gd.ability_ids(fqn), num(row["cooldown"])
        effects = {int(r["effect_id"]) for r in self.gd.effects.get(fqn, [])}
        if (is_passive(row) or not secs or secs < MIN_COOLDOWN or self.is_tracked("ability_cast", ids)
                or self.tracked_cooldowns & effects):
            return None
        return self.entry(fqn, row["name"], "_cd", secs, [("stat_abl_time_cooldown", fqn)], {
            "trigger": {"type": "ability_cast", "abilities": ids, "source": "local_player", "target": "any"},
            "is_affected_by_alacrity": row["ignore_alacrity"] == "False",
            "cooldown_ready_secs": 10.0,
            "display_targets": ["cooldowns"],
        }, [f"charges {row['max_charges']}"] if row["max_charges"] else [])

    def effects(self, fqn: str, row: dict):
        seen = set()
        for r in self.gd.effects.get(fqn, []):
            shown, secs, stacks = overlay(r, is_passive(row)), num(r["duration_secs"]), num(r["max_charges"]) or 0
            mirror = self.gd.mirror_effect(r)
            ids = list(dict.fromkeys(int(x["effect_id"]) for x in (r, mirror) if x))
            if not shown or ids[0] in seen or (secs is None and stacks <= 1) or self.is_tracked("effect_applied", ids):
                continue
            seen.add(ids[0])
            tags = {t for x in (r, mirror) if x for t in x["other_tags"].split(";") if t}
            yield self.entry(fqn, r["name"], "", secs, [("stat_eff_time_duration", k) for k in (fqn, *sorted(tags))], {
                "trigger": {"type": "effect_applied", "effects": ids, "source": "local_player", "target": "any"},
                "is_affected_by_alacrity": r["kind"] in ("dot", "hot") and r["ignore_alacrity"] == "False",
                "icon_ability_id": self.gd.ability_ids(fqn)[0] if int(r["effect_id"]) not in self.gd.ability_ids(fqn) else None,
                "display_targets": [shown],
            }, [f"max stacks {stacks:g}"] if stacks > 1 else [])

    def is_tracked(self, kind: str, ids: list[int]) -> bool:
        return any((kind, i) in self.tracked for i in ids)

    def mirror_name(self, fqn: str, name: str, suffix: str) -> str | None:
        row = self.gd.abilities.get(self.gd.mirror(fqn) or "")
        if not row or row["name"] == name:
            return None
        return row["name"] + (" Cooldown" if suffix else "")

    def entry(self, fqn: str, name: str, suffix: str, secs: float | None, stats: list, fields: dict,
              notes: list[str]) -> str:
        owners, modifiers = self.owners[fqn], []
        notes = [fqn, *(["also the other advanced class"] if fqn in self.shared else []), *notes]
        for talent, amount in dict.fromkeys(x for s in stats for x in self.stats[s]):
            theirs = [d for d in self.owners[talent] if d in owners]
            if talent in self.needs:
                modifiers.append((amount, {"type": "talent", "id": self.needs[talent]}))
            elif theirs == owners and secs:
                notes.append(f"{secs:g} {amount:+g} ({self.gd.abilities[talent]['name']})")
                secs += amount
            elif theirs:
                modifiers.append((amount, {"type": "discipline", "disciplines": both(theirs)}))
        comes_from = [self.needs[fqn]] if fqn in self.needs else []
        return table("[[effect]]", {
            "id": slug(name) + suffix, "name": name + (" Cooldown" if suffix else ""),
            "mirror_name": self.mirror_name(fqn, name, suffix), "display_text": "{ability}" if suffix else "{effect}",
            "enabled": False, "duration_secs": secs, "persist_past_death": True if suffix else None, **fields, "disciplines": both(owners), "comes_from": comes_from,
            "modifiers": [{"adjust_duration_secs": a, "conditions": [c]} for a, c in modifiers],
        }, notes)


def both(imperial: list[str]) -> list[str]:
    return sorted([*imperial, *(DISC_MIRROR[d] for d in imperial)])


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("pair", choices=PAIRS)
    ap.add_argument("--extractor", required=True, type=Path, help="extractor checkout with data/extracted filled")
    ap.add_argument("--drafts", required=True, type=Path, help="folder for the draft effects")
    args = ap.parse_args()
    out = args.drafts.expanduser().resolve()
    if out.is_relative_to(DEFINITIONS):
        ap.error("--drafts must be outside definitions/: the shipped effects are edited by hand")

    gd = GameData.load(args.extractor.expanduser().resolve())
    drafts = Drafts(gd, args.pair)
    drafts.write(out / f"{args.pair}.toml")
    path = DEFINITIONS / "talents" / f"{args.pair}.toml"
    defaults = default_gear(path)
    listed = tomllib.loads((DEFINITIONS / "talents" / "gear.toml").read_text(encoding="utf-8"))["gear"]
    gear = [g for g in listed if PAIRS[args.pair] in g.get("classes", [PAIRS[args.pair]])]
    trees = [tree(gd, d, ids, defaults.get(d, [])) for d, ids in drafts.ids.items()]
    path.parent.mkdir(exist_ok=True)
    path.write_text("\n".join(["version = 1\n", *trees]), encoding="utf-8")
    print(f"{path}: {len(trees)} trees")
    Coverage(drafts, DEFINITIONS / "effects", {d: gear for d in drafts.ids}).print()


if __name__ == "__main__":
    main()
