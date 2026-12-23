"""Tactical, legendary implant and relic effects, from the item ability nodes the extractor dumps
(abl/itm/tactical/sow, abl/itm/legendary, abl/itm/relic).

The folders say who can wear an item: class pair, then advanced class pair, then discipline
pair (`war_kni/mar_sen/ani_watch` = Annihilation/Watchman), or `generic` (by role for implants).
Relics fit every discipline.
An item's name string id is the id its unnamed effects log under; the Republic variant logs
under its class-conditional name instead. Effect rows come from the extractor's own reader, so
every field means what it means in effect_data.csv.
"""

import csv
import json
import tempfile
from pathlib import Path

from gamedata import BASE_PAIRS, DISC_MIRROR, NAME_KEY, PAIR_FILES, STR_BUCKET, STR_ID, TOOLTIP_KEY, GameData, clean_text

ROOTS = {"tactical": ("abl", "itm", "tactical", "sow"), "implant": ("abl", "itm", "legendary"),
         "relic": ("abl", "itm", "relic")}

CLASS_SEG = {"age_smu": "agent_smuggler", "bh_tr": "bounty_hunter_trooper", "bou_tro": "bounty_hunter_trooper",
             "inq_con": "inquisitor_consular", "war_kni": "warrior_knight"}
AC_SEG = {"op_sco": "operative_scoundrel", "ope_sco": "operative_scoundrel", "sni_gun": "sniper_gunslinger",
          "merc_com": "mercenary_commando", "mer_com": "mercenary_commando", "pow_vang": "powertech_vanguard",
          "powertech": "powertech_vanguard", "sin_shad": "assassin_shadow", "sorc_sage": "sorcerer_sage",
          "jug_guar": "juggernaut_guardian", "jug_gua": "juggernaut_guardian", "mar_sen": "marauder_sentinel"}
DISC_SEG = {"con_scr": "Concealment", "let_ruf": "Lethality", "med_saw": "Medicine", "eng_sab": "Engineering",
            "mark_sharp": "Marksmanship", "vir_dir": "Virulence", "ars_gun": "Arsenal", "body_med": "Bodyguard",
            "io_aspec": "InnovativeOrdnance", "ap_tact": "AdvancedPrototype", "pyro_plas": "Pyrotech",
            "stech_sspec": "ShieldTech", "dark_combat": "Darkness", "dec_inf": "Deception", "hat_sen": "Hatred",
            "cor_seer": "Corruption", "lig_tel": "Lightning", "mad_bal": "Madness", "imm_def": "Immortal",
            "rag_foc": "Rage", "ven_vig": "Vengeance", "ani_watch": "Annihilation", "car_comb": "Carnage",
            "fury_con": "Fury"}
ROLES = {"dps": "chrRoleDPS", "healer": "chrRoleHealer", "tank": "chrRoleTank"}


def _both(imperial: list[str]) -> list[str]:
    return sorted({*imperial, *(DISC_MIRROR[d] for d in imperial)})


def scope(gd: GameData, parts: list[str]) -> tuple[str, list[str]] | None:
    """Folders below the item root → (catalogue file, disciplines)"""
    imperial = [gd.disciplines[d] for d in DISC_MIRROR if d in gd.disciplines]
    if not parts:
        return None
    if parts[0] == "generic":
        role = ROLES.get(parts[1]) if len(parts) > 1 else None
        return "generic", sorted(d.name for d in gd.disciplines.values() if role in (None, d.role))
    file = CLASS_SEG.get(parts[0])
    if not file:
        return None
    discs = [d.name for d in imperial if BASE_PAIRS.get(d.spec_packages[0].split(".")[1]) == file]
    if len(parts) > 1 and parts[1] in AC_SEG:
        file = AC_SEG[parts[1]]
        discs = [d.name for d in imperial if PAIR_FILES.get(d.class_name) == file]
        if len(parts) > 2 and parts[2] in DISC_SEG:
            discs = [DISC_SEG[parts[2]]]
    return file, _both(discs)


def texts(gd: GameData, fields: list[dict]) -> dict:
    """Name, tooltip and log ids of an item ability (`ids`: name id, then the conditional one)"""
    by_name = {f["name"]: f["value"] for f in fields}
    entries = {}
    for item in (by_name.get("locTextRetrieverMap") or {}).get("loc_retriever", {}).get("list", []):
        sub = {str(x["id"]): x["value"] for x in item["value"]}
        entries[str(item["key"])] = (sub.get(STR_BUCKET) or "str.abl", str(sub.get(STR_ID) or ""))
    out = {"name": "", "tooltip": None, "ids": []}
    if NAME_KEY in entries:
        out["name"] = gd.strings.get(*entries[NAME_KEY])
        out["ids"].append(entries[NAME_KEY][1])
    if TOOLTIP_KEY in entries:
        out["tooltip"] = clean_text(gd.strings.get(*entries[TOOLTIP_KEY]))
    for cond in by_name.get("ablNameConditionalIds") or []:
        if (sid := entries.get(str(cond.get("value")), ("", ""))[1]) and sid not in out["ids"]:
            out["ids"].append(sid)
    return out


def effect_rows(gd: GameData, root: tuple[str, ...]) -> tuple[list[dict], dict[str, dict]]:
    """effect_data.csv rows for every effect of the items under `root`, and each item's texts"""
    from effects import export_effect_data_csv  # the extractor's, on the path through Strings

    abilities, effects, items = [], [], {}
    for path in sorted(gd.root.joinpath(*root).rglob("*.json")):
        node = json.loads(path.read_text(encoding="utf-8"))
        if node.get("base_class_name") == "effEffect":
            effects.append(node["fields"])
        elif node.get("base_class_name") == "ablAbility":
            t = items[node["fqn"]] = texts(gd, node["fields"])
            icon = next((f["value"] for f in node["fields"] if f["name"] == "ablIconSpec"), "")
            abilities.append({"fqn": node["fqn"], "global_combat_id": (t["ids"] or [""])[0],
                              "name": t["name"], "icon": icon})
    with tempfile.TemporaryDirectory() as tmp:
        ab_csv, eff_csv = Path(tmp, "abilities.csv"), Path(tmp, "effects.csv")
        with ab_csv.open("w", newline="", encoding="utf-8-sig") as f:
            w = csv.DictWriter(f, fieldnames=["fqn", "global_combat_id", "name", "icon"])
            w.writeheader()
            w.writerows(abilities)
        export_effect_data_csv(effects, ab_csv, lambda sid: gd.strings.get("str.abl", sid), frozenset(), eff_csv)
        with eff_csv.open(encoding="utf-8-sig") as f:
            return list(csv.DictReader(f)), items


def add_items(cat, gd: GameData) -> dict[str, int]:
    """Add every named tactical and implant effect; returns entries added per kind"""
    added = {}
    for kind, root in ROOTS.items():
        n = 0
        prefix = ".".join(root) + "."
        rows, items = effect_rows(gd, root)
        for r in rows:
            item = items.get(r["ability_fqn"], {})
            # Unnamed effects log under the item's ids (one per faction)
            ids = [int(r["effect_id"])] if r["has_own_name"] == "True" else [int(i) for i in item.get("ids", [])]
            parts = r["ability_fqn"].removeprefix(prefix).split(".")[:-1]
            where = scope(gd, ["generic"] if kind == "relic" else parts)
            if ids and where and cat.add_item_effect(where[0], r, ids, where[1], kind, item):
                n += 1
        added[kind] = n
    return added
