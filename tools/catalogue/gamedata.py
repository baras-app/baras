"""Extractor output (dedicatedabilitydataswtorsextractor `data/extracted`) as lookups.

Reads the node dumps (dis/, apc/, tal/, abl/) and the CSVs it writes. Talent texts and item effect
names come from the game's string tables, read through the extractor itself (`Strings`).
"""

import csv
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]

# Imperial discipline → Republic mirror (same table as the effectgen skill)
DISC_MIRROR = {
    "Lightning": "Telekinetics", "Madness": "Balance", "Corruption": "Seer",
    "Hatred": "Serenity", "Deception": "Infiltration", "Darkness": "KineticCombat",
    "Vengeance": "Vigilance", "Rage": "Focus", "Immortal": "Defense",
    "Annihilation": "Watchman", "Carnage": "Combat", "Fury": "Concentration",
    "Arsenal": "Gunnery", "InnovativeOrdnance": "AssaultSpecialist", "Bodyguard": "CombatMedic",
    "Pyrotech": "Plasmatech", "AdvancedPrototype": "Tactics", "ShieldTech": "ShieldSpecialist",
    "Concealment": "Scrapper", "Lethality": "Ruffian", "Medicine": "Sawbones",
    "Marksmanship": "Sharpshooter", "Engineering": "Saboteur", "Virulence": "DirtyFighting",
}
DISC_BOTH = {**DISC_MIRROR, **{v: k for k, v in DISC_MIRROR.items()}}

# These abilities share the same Trauma effect and tooltip behavior, but the
# extractor has no mirror link for them.
_SHATTER_SNIPE = "abl.agent.skill.mods.tier1.shatter_snipe"
_FLOURISH_BURST = "abl.smuggler.skill.mods.tier1.flourish_burst"
EXTRA_ABILITY_MIRRORS = {_SHATTER_SNIPE: _FLOURISH_BURST, _FLOURISH_BURST: _SHATTER_SNIPE}

# Imperial base class (package key) → catalogue file for abilities both advanced classes share
BASE_PAIRS = {"sith_warrior": "warrior_knight", "sith_inquisitor": "inquisitor_consular",
              "bounty_hunter": "bounty_hunter_trooper", "agent": "agent_smuggler"}

# Imperial advanced class → catalogue file (class pair)
PAIR_FILES = {
    "Sorcerer": "sorcerer_sage", "Assassin": "assassin_shadow", "Juggernaut": "juggernaut_guardian",
    "Marauder": "marauder_sentinel", "Mercenary": "mercenary_commando", "Powertech": "powertech_vanguard",
    "Operative": "operative_scoundrel", "Sniper": "sniper_gunslinger",
}

# locTextRetrieverMap entries and the fields of one
TOOLTIP_KEY, NAME_KEY = "2806211896052149513", "15685385242400905286"
STR_ID, STR_BUCKET = "4611686093000569992", "4611686093000569993"
TOKEN = re.compile(r"<<\d+(?:\[[^\]]*\])?>>")


def clean_text(text: str | None) -> str | None:
    """Tooltip text with the game's value tokens (filled in at runtime) shown as #"""
    return " ".join(TOKEN.sub("#", text or "").split()) or None


def text_ids(fields: dict, bucket: str) -> dict[str, tuple[str, str]]:
    """Text key → (string bucket, string id) of a node"""
    out = {}
    for item in (fields.get("locTextRetrieverMap") or {}).get("loc_retriever", {}).get("list", []):
        sub = {str(x["id"]): x["value"] for x in item["value"]}
        out[str(item["key"])] = (sub.get(STR_BUCKET) or bucket, str(sub.get(STR_ID) or ""))
    return out


class Strings:
    """The game's string tables, through the extractor's own reader"""

    def __init__(self, extractor_root: Path):
        sys.path.insert(0, str(extractor_root))
        from extractor.strings import StringResolver  # noqa: E402 (the extractor checkout)

        resources = extractor_root / "data" / "extract_work" / "resources"
        if not resources.is_dir():
            raise FileNotFoundError(resources)
        self._r = StringResolver(resources)

    def get(self, bucket: str, string_id) -> str:
        return (self._r.resolve(bucket, str(string_id)) or "").strip()


def _int(s) -> int | None:
    try:
        return int(s)
    except (TypeError, ValueError):
        return None


def num(s) -> float | None:
    try:
        return float(s)
    except (TypeError, ValueError):
        return None


def _fields(node: dict) -> dict:
    return {f["name"]: f["value"] for f in node.get("fields", [])}


def _sub(entry_value: list) -> dict:
    return {s["name"]: s["value"] for s in entry_value if isinstance(s, dict) and "name" in s}


@dataclass
class PackageEntry:
    fqn: str
    level: int


@dataclass
class Discipline:
    name: str  # KineticCombat (Discipline enum name)
    class_name: str  # Marauder
    role: str
    spec_packages: list[str]
    mods_package: str
    choices: dict[int, list[str]]  # level → asset fqns in column order
    defaults: dict[int, str]  # level → default asset fqn


@dataclass
class GameData:
    root: Path
    strings: Strings
    abilities: dict[str, dict] = field(default_factory=dict)  # fqn → ability row
    effects: list[dict] = field(default_factory=list)
    effects_by_fqn: dict[str, list[dict]] = field(default_factory=dict)
    effect_by_num: dict[tuple[str, str], dict] = field(default_factory=dict)
    disciplines: dict[str, Discipline] = field(default_factory=dict)  # enum name → discipline
    tooltips: dict[str, str] = field(default_factory=dict)  # ability fqn → tooltip

    @classmethod
    def load(cls, extractor: Path) -> "GameData":
        root = extractor / "data" / "extracted"
        if not (root / "dis").is_dir() or not (root / "apc").is_dir():
            raise SystemExit(f"{root} has no dis/ and apc/ node dumps: run the extractor with --keep-work")
        gd = cls(root, Strings(extractor))
        with open(root / "ability_data.csv", encoding="utf-8-sig") as f:
            for r in csv.DictReader(f):
                gd.abilities.setdefault(r["fqn"], r)
        with open(root / "effect_data.csv", encoding="utf-8-sig") as f:
            for r in csv.DictReader(f):
                gd.effects.append(r)
                gd.effects_by_fqn.setdefault(r["ability_fqn"], []).append(r)
                gd.effect_by_num.setdefault((r["ability_fqn"], r["effect_number"]), r)
        tips = root / "intermediate" / "ability_tooltips.csv"
        if tips.exists():
            with open(tips, encoding="utf-8-sig") as f:
                gd.tooltips = {r["fqn"]: r["tooltip"] for r in csv.DictReader(f) if r.get("tooltip")}
        for path in sorted((root / "dis").glob("*/*.json")):
            d = gd._discipline(_fields(json.loads(path.read_text(encoding="utf-8"))))
            gd.disciplines[d.name] = d
        return gd

    @staticmethod
    def _discipline(f: dict) -> Discipline:
        choices = {}
        bit_asset = {it["key"]: it["value"] for it in f.get("disDisciplineUtilityBitToUnlockedAsset", [])}
        for it in f.get("disDisciplineUnlockLevelToListOfUtilityChoices", []):
            choices[int(it["key"])] = [bit_asset[b] for b in it["value"]["list"]]
        defaults = {int(it["key"]): bit_asset[it["value"]]
                    for it in f.get("disDisciplineUnlockLevelToDefaultUtilityBit", [])}
        return Discipline(
            name=f["disDisciplinePackageName"].replace(" ", ""),
            class_name=f["disDisciplineTabName"],
            role=f.get("disDisciplineRole", ""),
            spec_packages=f["disDisciplinePackageIds"]["list"],
            mods_package=f["disDisciplineUtilityPackageId"],
            choices=dict(sorted(choices.items())),
            defaults=defaults,
        )

    # ─── Packages ──────────────────────────────────────────────────────────

    def package(self, fqn: str) -> list[PackageEntry]:
        """Abilities and talents a package grants, with their required level."""
        f = _fields(self.node(fqn) or {})
        out = []
        for list_name, level_key in (("ablPackageAbilitiesList", "ablAbilityDataRequiredLevel"),
                                     ("ablPackageTalentsList", "talTalentDataRequiredLevel")):
            for it in f.get(list_name, []):
                sub = _sub(it["value"]) if isinstance(it.get("value"), list) else {}
                out.append(PackageEntry(it["key"], _int(sub.get(level_key)) or 1))
        return out

    @staticmethod
    def class_packages(spec_fqn: str) -> list[str]:
        """apc.sith_warrior.marauder.annihilation → advanced class and base class packages."""
        parts = spec_fqn.split(".")
        return [".".join(parts[:3] + ["base"]), ".".join(parts[:2] + ["base"])]

    def talent_stats(self, fqn: str) -> list[tuple[str, float, str]]:
        """(stat, value, key) a talent node changes, e.g. STAT_abl_time_cooldown on an ability."""
        out = []

        def walk(x):
            if isinstance(x, list):
                if x and all(isinstance(i, dict) and "name" in i for i in x):
                    m = {i["name"]: i["value"] for i in x}
                    if "talStatInfoStat" in m and "talStatInfoKey" in m:
                        out.append((m["talStatInfoStat"], float(m.get("talStatInfoStatValue") or 0), m["talStatInfoKey"]))
                for i in x:
                    walk(i)
            elif isinstance(x, dict):
                for v in x.values():
                    walk(v)

        if fqn.startswith("tal."):
            walk(self.node(fqn))
        return out

    def node(self, fqn: str) -> dict | None:
        """Raw node dump of an abl., apc. or tal. fqn"""
        path = self.root / Path(*fqn.split(".")).with_suffix(".json")
        return json.loads(path.read_text(encoding="utf-8")) if path.exists() else None

    def description(self, fqn: str) -> str | None:
        """What the game's tooltip says, tokens as #"""
        if fqn.startswith("abl."):
            return clean_text(self.tooltips.get(fqn))
        tooltip = text_ids(_fields(self.node(fqn) or {}), "str.tal").get(TOOLTIP_KEY)
        return clean_text(self.strings.get(*tooltip)) if tooltip else None

    # ─── Ids and mirrors ───────────────────────────────────────────────────

    def ability_id(self, fqn: str) -> int | None:
        row = self.abilities.get(fqn)
        return _int(row["global_combat_id"]) if row else None

    def mirror_ability_id(self, fqn: str) -> int | None:
        mirror = self.mirror_fqn(fqn)
        return self.ability_id(mirror) if mirror else None

    def mirror_fqn(self, fqn: str) -> str | None:
        return (self.abilities.get(fqn) or {}).get("mirror_fqn") or EXTRA_ABILITY_MIRRORS.get(fqn)

    def mirror_effect(self, row: dict) -> dict | None:
        """Same effect number on the mirror ability"""
        mfqn = self.mirror_fqn(row["ability_fqn"])
        return self.effect_by_num.get((mfqn, row["effect_number"])) if mfqn else None

    def mirror_effect_id(self, row: dict) -> int | None:
        """Ability-named effects log under the ability id."""
        m = self.mirror_effect(row)
        return _int(m["effect_id"]) if m else None


def is_passive(row: dict | None) -> bool:
    return bool(row) and row.get("is_passive") == "True"
