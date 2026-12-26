"""Extractor output (`data/extracted`) as lookups: disciplines, packages, abilities, effects, texts."""

import csv
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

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
# Class pair → Imperial advanced class
PAIRS = {
    "sorcerer_sage": "Sorcerer", "assassin_shadow": "Assassin", "juggernaut_guardian": "Juggernaut",
    "marauder_sentinel": "Marauder", "mercenary_commando": "Mercenary", "powertech_vanguard": "Powertech",
    "operative_scoundrel": "Operative", "sniper_gunslinger": "Sniper",
}

# Mirrors the extractor leaves out, both ways
_MODS = "abl.{}.skill.mods.tier1.{}"
MORE_MIRRORS = {
    _MODS.format(empire, ours): _MODS.format(republic, theirs)
    for empire, republic, ours, theirs in (
        ("sith_inquisitor", "jedi_consular", "maul_spike", "shadow_spike"),
        ("sith_inquisitor", "jedi_consular", "force_magnetism", "force_magnetism"),
        ("sith_warrior", "jedi_knight", "overwhelming_slashes", "debilitating_slashes"),
        ("sith_warrior", "jedi_knight", "snaring_slash", "snaring_slash"),
        ("agent", "smuggler", "curbing_strategies", "curbing_strategies"),
        ("agent", "smuggler", "shatter_snipe", "flourish_burst"),
        ("sith_warrior", "jedi_knight", "projected_scream", "blade_burst"),
    )
}
MORE_MIRRORS |= {theirs: ours for ours, theirs in MORE_MIRRORS.items()}

# locTextRetrieverMap entries and the fields of one
TOOLTIP_KEY = "2806211896052149513"
STR_ID, STR_BUCKET = "4611686093000569992", "4611686093000569993"
# <<1>>, <<1[%d seconds/%d second/%d seconds]>> with the forms for zero, one and more
TOKEN = re.compile(r"<<(\d+)(?:\[([^\]]*)\])?>>")
# What a change is, by the stat's name in a talent and its number in an effect
CHANGES = {
    "stat_abl_time_cooldown": "cooldown", "stat_abl_charges_recharge_time": "cooldown", "64": "cooldown",
    "stat_abl_charges_max": "charges", "422": "charges",
    "stat_eff_time_duration": "duration", "65": "duration",
    "stat_eff_charges_initial": "stacks",
}
COOLDOWN_ACTIONS = ("effAction_ModifyCooldown", "effAction_ModifyRechargeTime")


def num(s) -> float | None:
    try:
        return float(s)
    except (TypeError, ValueError):
        return None


def branches(trigger: dict) -> list[dict]:
    """Those of an `any_of`, else the trigger itself"""
    if trigger["type"] != "any_of":
        return [trigger]
    return [b for t in trigger["conditions"] for b in branches(t)]


def is_passive(row: dict | None) -> bool:
    return bool(row) and row.get("is_passive") == "True"


def _fields(node: dict | None) -> dict:
    return {f["name"]: f["value"] for f in (node or {}).get("fields", [])}


def _sub(value: list) -> dict:
    return {s["name"]: s["value"] for s in value if isinstance(s, dict) and "name" in s}


def _params(entry: dict) -> dict:
    """The parameters of an effect's action or condition"""
    return {str(p["key"]): p["value"] for name in ("effStringParams", "effIntParams", "effFloatParams", "effBoolParams")
            for p in _items(entry.get(name))}


def _items(value) -> list:
    return value.get("list", []) if isinstance(value, dict) else value or []


@dataclass(frozen=True)
class Change:
    kind: str  # cooldown, charges, duration, stacks, refresh
    key: str  # ability fqn, its node id, or a tag of the effect
    amount: float | None  # seconds, or a share of the base; None where only the tooltip has the change
    is_percent: bool = False
    is_constant: bool = False  # from the start, not when something happens
    needs: tuple[str, ...] = ()  # node ids of the talents and abilities it asks for


@dataclass
class Discipline:
    name: str
    class_name: str
    spec_packages: list[str]
    mods_package: str
    choices: dict[int, list[str]]  # level → fqns in column order
    defaults: dict[int, str]


@dataclass
class GameData:
    root: Path
    strings: object
    abilities: dict[str, dict] = field(default_factory=dict)
    effects: dict[str, list[dict]] = field(default_factory=dict)  # ability fqn → rows
    disciplines: dict[str, Discipline] = field(default_factory=dict)
    tooltips: dict[str, str] = field(default_factory=dict)

    @classmethod
    def load(cls, extractor: Path) -> "GameData":
        root = extractor / "data" / "extracted"
        if not (root / "dis").is_dir() or not (root / "apc").is_dir():
            raise SystemExit(f"{root} has no dis/ and apc/ node dumps: run the extractor with --keep-work")
        sys.path.insert(0, str(extractor))
        from extractor.strings import StringResolver

        work = extractor / "data" / "extract_work"
        resources = next((p for p in (work / "resources", work / "dossier" / "resources") if p.is_dir()), None)
        if resources is None:
            raise SystemExit(f"{work} has no resources: run the extractor with --keep-work")
        gd = cls(root, StringResolver(resources))
        for r in _rows(root / "ability_data.csv"):
            gd.abilities.setdefault(r["fqn"], r)
        for r in _rows(root / "effect_data.csv"):
            gd.effects.setdefault(r["ability_fqn"], []).append(r)
        for r in _rows(root / "intermediate" / "ability_tooltips.csv"):
            gd.tooltips[r["fqn"]] = r["tooltip"]
        for path in sorted((root / "dis").glob("*/*.json")):
            d = _discipline(_fields(json.loads(path.read_text(encoding="utf-8"))))
            gd.disciplines[d.name] = d
        return gd

    # ─── Packages ──────────────────────────────────────────────────────────

    def package(self, fqn: str) -> list[str]:
        f = _fields(self.node(fqn))
        return [it["key"] for name in ("ablPackageAbilitiesList", "ablPackageTalentsList") for it in f.get(name, [])]

    def granted(self, disc: Discipline) -> tuple[set[str], set[str]]:
        """What the discipline has without a choice: its advanced class's own, and the base class's"""
        parts = disc.spec_packages[0].split(".")
        base = ".".join(parts[:2] + ["base"])
        own = [*disc.spec_packages, disc.mods_package, ".".join(parts[:3] + ["base"])]
        chosen = {f for row in disc.choices.values() for f in row}
        return {f for p in own for f in self.package(p)} - chosen, set(self.package(base)) - chosen

    def talent_stats(self, fqn: str) -> list[tuple[str, float, str]]:
        """(stat, value, ability fqn or tag) of everything a talent changes"""
        return [(m["talStatInfoStat"].lower(), float(m.get("talStatInfoStatValue") or 0), m["talStatInfoKey"])
                for m in self._talent_rows(fqn)]

    def _talent_rows(self, fqn: str) -> list[dict]:
        out = []

        def walk(x):
            if isinstance(x, list):
                m = _sub(x)
                if "talStatInfoStat" in m and "talStatInfoKey" in m:
                    out.append(m)
                for i in x:
                    walk(i)
            elif isinstance(x, dict):
                for v in x.values():
                    walk(v)

        walk(self.node(fqn) if fqn.startswith("tal.") else None)
        return out

    def changes(self, fqn: str) -> list[Change]:
        """Every cooldown, duration and charge a talent, passive or item changes"""
        out = []
        for m in self._talent_rows(fqn):
            if kind := CHANGES.get(m["talStatInfoStat"].lower()):
                out.append(Change(kind, m["talStatInfoKey"], float(m.get("talStatInfoStatValue") or 0),
                                  "Percent" in m.get("talStatInfoStatEnumType", ""), True))
        for effect in (_fields(self.node(fqn)).get("ablEffectIDs") or {}).get("list", []):
            f = _fields(self.node(effect.replace("/", "_")))
            parts = [_sub(s) for s in _items(f.get("effSubEffects"))]
            for part in parts:
                needs = tuple(_params(c)["effParam_AbilitySpec"] for p in (parts[0], part)
                              for c in (_sub(x["value"]) for x in _items(p.get("effConditions")))
                              if c.get("effConditionName") == "effCondition_HasAbility"
                              and not _params(c).get("effParam_Negated"))
                is_constant = bool(f.get("effIsPassive")) and not _items(part.get("effTriggers"))
                for a in (_sub(x) for x in _items(part.get("effActions"))):
                    p = _params(a)
                    keys = [str(t["key"]) for t in _items(a.get("effFunctionTags"))]
                    if a["effActionName"] in COOLDOWN_ACTIONS:
                        kind, is_percent, always = "cooldown", bool(p.get("effParam_IsPercentage")), False
                        keys = keys or [str(p.get("effParam_AbilitySpec"))]
                    elif a["effActionName"] == "effAction_ModifyMetaStat" and p.get("effParam_Stat") in CHANGES:
                        kind, is_percent = CHANGES[p["effParam_Stat"]], p.get("effParam_StatModType") == "2"
                        always = is_constant
                    else:
                        continue
                    out += [Change(kind, k, p["effParam_Amount"], is_percent, always, needs) for k in keys]
        return list(dict.fromkeys(out))

    def node(self, fqn: str) -> dict | None:
        path = self.root / Path(*fqn.split(".")).with_suffix(".json")
        return json.loads(path.read_text(encoding="utf-8")) if path.exists() else None

    # ─── Texts ─────────────────────────────────────────────────────────────

    def description(self, fqn: str) -> str:
        """The tooltip with the durations filled in. Amounts depend on the player's gear: the number is left out"""
        fields = _fields(self.node(fqn))
        text = self.tooltips.get(fqn) or self._node_text(fields)
        tokens = [_sub(t) for t in (fields.get("ablDescriptionTokens") or {}).get("list", [])]

        def fill(m: re.Match) -> str:
            i = int(m[1]) - 1
            secs = self._token_secs(fqn, tokens[i]) if i < len(tokens) else None
            if secs is None:
                return ""
            forms = (m[2] or "%d").split("/")
            return forms[min(1 if secs == 1 else 2, len(forms) - 1)].replace("%d", f"{secs:g}")

        return " ".join(TOKEN.sub(fill, text or "").split())

    def _node_text(self, fields: dict) -> str:
        for item in (fields.get("locTextRetrieverMap") or {}).get("loc_retriever", {}).get("list", []):
            if str(item["key"]) == TOOLTIP_KEY:
                sub = {str(x["id"]): x["value"] for x in item["value"]}
                return self.strings.resolve(sub.get(STR_BUCKET) or "str.tal", str(sub.get(STR_ID))) or ""
        return ""

    def _token_secs(self, fqn: str, token: dict) -> float | None:
        if token.get("ablDescriptionTokenType") != "ablDescriptionTokenTypeDuration":
            return None
        number = str(token.get("ablDescriptionTokenEffect"))
        secs = next((num(r["duration_secs"]) for r in self.effects.get(fqn, []) if r["effect_number"] == number), None)
        return secs and secs * float(token.get("ablDescriptionTokenMultiplier") or 1)

    # ─── Mirrors ───────────────────────────────────────────────────────────

    def ability_ids(self, fqn: str) -> list[int]:
        """Its own and its mirror's"""
        rows = [self.abilities.get(f) for f in (fqn, self.mirror(fqn))]
        return list(dict.fromkeys(int(r["global_combat_id"]) for r in rows if r))

    def mirror(self, fqn: str) -> str | None:
        return MORE_MIRRORS.get(fqn) or (self.abilities.get(fqn) or {}).get("mirror_fqn") or None

    def mirror_effect(self, row: dict) -> dict | None:
        rows = self.effects.get(self.mirror(row["ability_fqn"]), [])
        return next((r for r in rows if r["effect_number"] == row["effect_number"]), None)


def _rows(path: Path) -> list[dict]:
    with open(path, encoding="utf-8-sig") as f:
        return list(csv.DictReader(f))


def _discipline(f: dict) -> Discipline:
    asset = {it["key"]: it["value"] for it in f.get("disDisciplineUtilityBitToUnlockedAsset", [])}
    choices = {int(it["key"]): [asset[b] for b in it["value"]["list"]]
               for it in f.get("disDisciplineUnlockLevelToListOfUtilityChoices", [])}
    return Discipline(
        name=f["disDisciplinePackageName"].replace(" ", ""),
        class_name=f["disDisciplineTabName"],
        spec_packages=f["disDisciplinePackageIds"]["list"],
        mods_package=f["disDisciplineUtilityPackageId"],
        choices=dict(sorted(choices.items())),
        defaults={int(it["key"]): asset[it["value"]] for it in f.get("disDisciplineUnlockLevelToDefaultUtilityBit", [])},
    )
