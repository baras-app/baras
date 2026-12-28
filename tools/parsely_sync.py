"""Sync bundled encounter definitions with Parsely's metadata (dev only).

The app never downloads /api/metadata: this script reads a committed snapshot
(assets/game-data/parsely_metadata.json) and writes into the bundled TOMLs
  * `parsely_slug` on every boss whose entity IDs Parsely maps to one slug
  * `is_boss` (= boss damage) to match Parsely's primary targets, pinning
    `show_on_hp_overlay` / `triggers_encounter` so HP bars and encounter
    start don't change

Usage: python3 -I scripts/parsely_sync.py [--fetch] [--slugs] [--boss-damage] [--write]
Without --write only the report is printed. Legacy files and flashpoints are never touched.
"""

import argparse
import json
import pathlib
import re
import sys
import tomllib
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
SNAPSHOT = ROOT / "assets/game-data/parsely_metadata.json"
DEFS = ROOT / "definitions/encounters"
META_URL = "https://parsely.io/api/metadata"

KEY_RE = re.compile(r"^([A-Za-z_]+)\s*=\s*(.*)$")
BOSS_SELECTOR_RE = re.compile(r'(?<![\w.])"boss"')


# ─── Line model ──────────────────────────────────────────────────────────────


def blocks(lines):
    """(start, end) line ranges of each [[boss]] block"""
    starts = [i for i, l in enumerate(lines) if l.strip() == "[[boss]]"]
    return [(s, (starts[k + 1] if k + 1 < len(starts) else len(lines))) for k, s in enumerate(starts)]


def section_end(lines, start, end):
    """End of the key/value lines that follow a header at `start`"""
    i = start + 1
    while i < end and not lines[i].startswith("["):
        i += 1
    return i


def top_keys(lines, start, end):
    """Top-level key → (line index, line index of the value's last line)"""
    keys = {}
    i = start + 1
    while i < end:
        m = KEY_RE.match(lines[i])
        if m:
            last = i
            if m.group(2).strip().startswith("[") and "]" not in m.group(2):
                while last < end and "]" not in lines[last]:
                    last += 1
            keys[m.group(1)] = (i, last)
            i = last + 1
        else:
            i += 1
    return keys


def add_only(path):
    """Flashpoints only gain boss damage from Parsely: no slugs (their rating
    data is sparse and they aren't competitive the way operations are), and
    boss damage we count beyond Parsely's is kept"""
    return path.parent.name == "flashpoints"


def toml_bool(v):
    return "true" if v else "false"


# ─── Sync ────────────────────────────────────────────────────────────────────


def new_report():
    return {
        "slugs_written": [],
        "ambiguous": [],
        "slug_conflict": [],
        "flips": [],
        "boss_selector_review": [],
        "skipped": [],
    }


def sync_text(text, meta, *, slugs, boss_damage, add_only=False):
    """Return (new text, report). `meta` holds npcBosses / primaryTargets keyed by ID string."""
    npc_bosses = {int(k): v for k, v in meta["npcBosses"].items()}
    primary = {int(k) for k in meta["primaryTargets"]}
    report = new_report()
    parsed = tomllib.loads(text).get("boss", [])
    lines = text.split("\n")
    # (line index, text) to insert, and (line index, text) to replace; applied bottom-up
    inserts, replaces = [], []
    expected = json.loads(json.dumps(parsed))

    for b_idx, (bs, be) in enumerate(blocks(lines)):
        boss = parsed[b_idx]
        bid = boss["id"]
        entity_heads = [i for i in range(bs, be) if lines[i].strip() == "[[boss.entities]]"]
        entities = boss.get("entities", [])
        if len(entity_heads) != len(entities):
            report["skipped"].append((bid, "entities not in [[boss.entities]] form"))
            continue
        all_ids = {i for e in entities for i in e.get("ids", [])}
        known = sorted({npc_bosses[i] for i in all_ids if i in npc_bosses})
        if not known and not (add_only and all_ids & primary):
            continue

        if slugs and known:
            head = top_keys(lines, bs, section_end(lines, bs, be))
            current = boss.get("parsely_slug")
            if len(known) > 1:
                report["ambiguous"].append((bid, known))
            elif current is None:
                inserts.append((head["id"][1] + 1, f'parsely_slug = "{known[0]}"'))
                expected[b_idx]["parsely_slug"] = known[0]
                report["slugs_written"].append(known[0])
            elif current != known[0]:
                report["slug_conflict"].append((bid, current, known[0]))

        if boss_damage:
            flipped = False
            for head_i, ent, exp in zip(entity_heads, entities, expected[b_idx]["entities"]):
                want = any(i in primary for i in ent.get("ids", []))
                was = ent.get("is_boss", False)
                if want == was or (add_only and not want):
                    continue
                keys = top_keys(lines, head_i, section_end(lines, head_i, be))
                new_lines = [f"is_boss = {toml_bool(want)}"]
                for pin in ("show_on_hp_overlay", "triggers_encounter"):
                    if pin not in ent:
                        new_lines.append(f"{pin} = {toml_bool(was)}")
                        exp[pin] = was
                exp["is_boss"] = want
                if "is_boss" in keys:
                    replaces.append((keys["is_boss"][0], "\n".join(new_lines)))
                else:
                    anchor = keys.get("ids", keys.get("name"))[1]
                    inserts.append((anchor + 1, "\n".join(new_lines)))
                report["flips"].append((bid, ent["name"], want))
                flipped = True
            if flipped and BOSS_SELECTOR_RE.search("\n".join(lines[bs:be])):
                report["boss_selector_review"].append(bid)

    for i, new in replaces:
        lines[i] = new
    for i, new in sorted(inserts, key=lambda x: -x[0]):
        lines.insert(i, new)
    out = "\n".join(lines)

    # Safety: nothing but the intended keys may change
    if tomllib.loads(out).get("boss", []) != expected:
        raise ValueError("unexpected semantic change")
    return out, report


# ─── CLI ─────────────────────────────────────────────────────────────────────


def fetch():
    req = urllib.request.Request(META_URL, headers={"User-Agent": "baras-dev-sync"})
    with urllib.request.urlopen(req, timeout=30) as r:
        data = json.loads(r.read())
    SNAPSHOT.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n")
    print(f"snapshot written: {SNAPSHOT.relative_to(ROOT)}")


def challenge_diff(meta):
    """Our challenges with a `parsely` key next to Parsely's target list"""
    by_slug = {c["challenge"]: c for c in meta.get("challengeDefinitions", [])}
    for f in sorted(DEFS.rglob("*.toml")):
        if f.name.endswith(".legacy.toml"):
            continue
        for boss in tomllib.loads(f.read_text()).get("boss", []):
            for c in boss.get("challenges", []) + boss.get("challenge", []):
                key = c.get("parsely")
                if not key:
                    continue
                theirs = by_slug.get(key.removesuffix("-total"))
                if theirs is None:
                    print(f"  {c['id']}: unknown Parsely challenge {key!r}")
                    continue
                ours = [cond.get("match") for cond in c.get("conditions", []) if cond.get("type") == "target"]
                print(f"  {c['id']} → {key}: ours {ours or 'any target'} | Parsely {sorted(set((theirs.get('targets') or {}).values())) or 'any'}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fetch", action="store_true")
    ap.add_argument("--slugs", action="store_true")
    ap.add_argument("--boss-damage", action="store_true")
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()

    if args.fetch:
        fetch()
    meta = json.loads(SNAPSHOT.read_text())
    total = new_report()
    for f in sorted(DEFS.rglob("*.toml")):
        if f.name.endswith(".legacy.toml"):
            continue
        text = f.read_text()
        fp = add_only(f)
        try:
            out, report = sync_text(
                text, meta, slugs=args.slugs and not fp, boss_damage=args.boss_damage, add_only=fp
            )
        except ValueError as e:
            print(f"ABORTED {f.relative_to(ROOT)}: {e}")
            continue
        for k, v in report.items():
            total[k].extend((f.name, *x) if isinstance(x, tuple) else (f.name, x) for x in v)
        if args.write and out != text:
            f.write_text(out)

    for k, v in total.items():
        print(f"\n{k.upper().replace('_', ' ')} ({len(v)})")
        for x in v:
            print("  ", *x)
    print("\nCHALLENGE TARGET DIFF")
    challenge_diff(meta)
    if not args.write:
        print("\n(dry run: pass --write to apply)")


if __name__ == "__main__":
    sys.exit(main())
