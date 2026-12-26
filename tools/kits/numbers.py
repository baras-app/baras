"""Lengths and alacrity flags of shipped effects that differ from the game data. See README.md."""

import argparse
import csv
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "assets" / "game-data"
EFFECTS = ROOT / "definitions" / "effects"
ACCEPTED = Path(__file__).with_name("accepted_numbers.csv")
FIELDS = ["effect", "check", "ours", "data", "why"]
COOLDOWN_OVERLAYS = {"cooldowns", "cooldowns_b"}


def rows(name: str, key: str) -> dict[int, dict]:
    with open(DATA / name, encoding="utf-8-sig", newline="") as f:
        out: dict[int, dict] = {}
        for row in csv.DictReader(f):
            out.setdefault(int(row[key]), row)
        return out


def num(text: str) -> float | None:
    try:
        return float(text)
    except (TypeError, ValueError):
        return None


def branches(trigger: dict):
    if trigger.get("type") == "any_of":
        for inner in trigger.get("conditions", []):
            yield from branches(inner)
    else:
        yield trigger


def ids(trigger: dict, kind: str, key: str) -> list[int]:
    return [i for t in branches(trigger) if t.get("type") == kind for i in t.get(key, []) if isinstance(i, int)]


def shown(values) -> str:
    return "/".join(f"{v:g}" for v in sorted(values))


def differences() -> list[dict]:
    abilities = rows("ability_data.csv", "global_combat_id")
    effects = rows("effect_data.csv", "effect_id")
    out = []

    def differs(effect: str, check: str, ours, data):
        out.append({"effect": effect, "check": check, "ours": str(ours), "data": str(data)})

    for path in sorted(EFFECTS.glob("*.toml")):
        for entry in tomllib.loads(path.read_text(encoding="utf-8")).get("effect", []):
            trigger = entry.get("trigger", {})
            length = entry.get("duration_secs")
            is_cooldown = bool(COOLDOWN_OVERLAYS & set(entry.get("display_targets", [])))
            cast = [abilities[i] for i in ids(trigger, "ability_cast", "abilities") if i in abilities]
            if is_cooldown and cast:
                # The bar starts when the cast does, so one that counts the cast in is right too
                lengths = set()
                for ability in cast:
                    cooldown = num(ability["cooldown"])
                    if cooldown is None:
                        continue
                    busy = (num(ability["cast_time"]) or 0.0) + (num(ability["channel_time"]) or 0.0)
                    lengths |= {cooldown, cooldown + busy}
                if length is not None and lengths and length not in lengths:
                    differs(entry["id"], "cooldown", f"{length:g}", shown(lengths))
                ignores = {ability["ignore_alacrity"] == "True" for ability in cast}
                ours = entry.get("is_affected_by_alacrity", False)
                if len(ignores) == 1 and ours == ignores.pop():
                    differs(entry["id"], "alacrity", ours, not ours)
            applied = [effects[i] for i in ids(trigger, "effect_applied", "effects") if i in effects]
            lengths = {n for e in applied if (n := num(e["duration_secs"])) is not None}
            if not is_cooldown and length is not None and lengths and length not in lengths:
                differs(entry["id"], "length", f"{length:g}", shown(lengths))
    return out


def read_accepted() -> list[dict]:
    if not ACCEPTED.exists():
        return []
    with open(ACCEPTED, encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def key(row: dict) -> tuple:
    return (row["effect"], row["check"], row["ours"], row["data"])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--accept", action="store_true", help="write what differs now to accepted_numbers.csv")
    args = parser.parse_args()

    found = differences()
    accepted = read_accepted()
    why = {key(row): row.get("why", "") for row in accepted}

    if args.accept:
        with open(ACCEPTED, "w", encoding="utf-8", newline="") as f:
            writer = csv.DictWriter(f, FIELDS, lineterminator="\n")
            writer.writeheader()
            for row in found:
                writer.writerow({**row, "why": why.get(key(row), "")})
        print(f"{len(found)} accepted in {ACCEPTED.name}: fill in the why column for the new ones")
        return 0

    still = {key(row) for row in found}
    new = [row for row in found if key(row) not in why]
    gone = [row for row in accepted if key(row) not in still]
    for row in new:
        print(f"{row['effect']}: {row['check']} is {row['ours']}, the game data has {row['data']}")
    for row in gone:
        print(f"{row['effect']}: accepted {row['check']} {row['ours']} against {row['data']} no longer holds")
    print(f"{len(new)} to look at, {len(found) - len(new)} accepted, {len(gone)} accepted that no longer hold")
    return 1 if new or gone else 0


if __name__ == "__main__":
    sys.exit(main())
