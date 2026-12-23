"""Check the catalogue against combat logs: what the local player really applied, for how long,
with how many stacks, and which talents the logs prove.

    python tools/catalogue/log_evidence.py <log folder or files...> [--out evidence.toml] [--disc Annihilation]

The report is printed; --out writes the per-effect numbers that generate.py --evidence reads.
Game data says how an effect works, logs say what can be seen: an effect missing from a log
is never evidence that it does not exist, and one that ends early may just have been spent.
Logs can only prove data too low (an effect living longer or stacking higher than expected).
Expectations include the talents the logs prove, else the game defaults.
"""

import argparse
import csv
import statistics
import tomllib
from collections import Counter, defaultdict
from pathlib import Path

from gamedata import REPO
from tomlw import table

CATALOGUE = REPO / "target" / "catalogue"
APPLY, REMOVE, CHARGES = "836045448945477", "836045448945478", "836045448953666"
AREA, DISC_CHANGED, ACTIVATE = "836045448953664", "836045448953665", "836045448945479"
DAMAGE, HEAL = "836045448945501", "836045448945500"  # logged as ApplyEffect, not effects


def groups(line: str) -> list[str] | None:
    """The five top-level [..] groups and the rest; names may hold their own brackets"""
    out, depth, start = [], 0, 0
    for i, ch in enumerate(line):
        if ch == "[":
            if depth == 0:
                start = i + 1
            depth += 1
        elif ch == "]" and depth:
            depth -= 1
            if depth == 0:
                out.append(line[start:i])
                if len(out) == 5:
                    return out + [line[i + 1:]]
    return None


def ids(segment: str) -> list[str]:
    out, i = [], 0
    while (a := segment.find("{", i)) != -1 and (b := segment.find("}", a)) != -1:
        out.append(segment[a + 1:b])
        i = b + 1
    return out


def secs(stamp: str) -> float:
    h, m, s = stamp.split(":")
    return int(h) * 3600 + int(m) * 60 + float(s)


def load_catalogue(catalogue: Path):
    effects, trees = [], []
    for p in sorted((catalogue / "effects").glob("*.toml")):
        effects += tomllib.loads(p.read_text(encoding="utf-8")).get("effect", [])
    for p in sorted((catalogue / "talents").glob("*.toml")):
        trees += tomllib.loads(p.read_text(encoding="utf-8")).get("tree", [])
    return effects, trees


def discipline_names(path: Path) -> dict[str, str]:
    with path.open(encoding="utf-8-sig") as f:
        return {r["guid"]: r["name"].replace(" ", "") for r in csv.DictReader(f)}


class Scan:
    def __init__(self):
        self.durations = defaultdict(list)  # (disc, effect id) → seconds
        self.stacks = defaultdict(int)  # (disc, effect id) → max charges
        self.count = Counter()  # (disc, effect id) → applications
        self.names = {}
        self.casts = Counter()  # (disc, ability id)
        self.last = {}  # (disc, "a"|"e", id) → (file number, seconds): newest sighting
        self.file_no = 0

    def file(self, path: Path, disc_of: dict[str, str]):
        self.file_no += 1
        local = disc = None
        active: dict[tuple, tuple[float, int]] = {}  # (target, effect) → (last refresh, stacks)
        last = 0.0
        day = 0.0
        for raw in path.read_bytes().split(b"\n"):
            line = raw.decode("cp1252", errors="replace").rstrip("\r")
            g = groups(line)
            if not g:
                continue
            stamp, source, target, ability, effect, details = g
            t = secs(stamp) + day
            if t < last - 3600:  # past midnight
                day += 86400
                t += 86400
            last = t
            who = source.split("|", 1)[0]
            eff_ids = ids(effect)
            if not eff_ids:
                continue
            kind = eff_ids[0]
            if kind == AREA and who.startswith("@"):
                local, active = who, {}
            elif kind == DISC_CHANGED and who == local and len(eff_ids) >= 3:
                disc = disc_of.get(eff_ids[-1])
            if who != local or disc is None:
                continue
            tgt = who if target.strip() == "=" else target.split("|", 1)[0]
            if kind == APPLY and len(eff_ids) >= 2:
                key = (disc, eff_ids[-1])
                self.count[key] += 1
                self.last[(disc, "e", eff_ids[-1])] = (self.file_no, t)
                self.names[eff_ids[-1]] = effect.split(":", 1)[-1].rsplit("{", 1)[0].strip()
                active[(tgt, eff_ids[-1])] = (t, self._charges(key, details) or 1)
            elif kind == CHARGES and len(eff_ids) >= 2:
                n = self._charges((disc, eff_ids[-1]), details)
                live = active.get((tgt, eff_ids[-1]))
                if live and n and n >= live[1]:  # a gained (or capped) stack refreshes the timer, a spent one does not
                    active[(tgt, eff_ids[-1])] = (t, n)
                elif live and n:
                    active[(tgt, eff_ids[-1])] = (live[0], n)
            elif kind == REMOVE and len(eff_ids) >= 2:
                live = active.pop((tgt, eff_ids[-1]), None)
                if live is not None:
                    self.durations[(disc, eff_ids[-1])].append(round(t - live[0], 1))
            elif len(eff_ids) >= 2 and eff_ids[-1] == ACTIVATE:
                if a := ids(ability):
                    self.casts[(disc, a[-1])] += 1
                    self.last[(disc, "a", a[-1])] = (self.file_no, t)

    def _charges(self, key, details: str) -> int | None:
        if "charges" not in details:
            return None
        try:
            n = int(details.strip().lstrip("(").split()[0])
        except ValueError:
            return None
        self.stacks[key] = max(self.stacks[key], n)
        return n


def natural(durations: list[float]) -> float | None:
    """Longest lifetime that recurs (a whole-second bin with >= 5% of samples, at least 2);
    shorter ones are procs spent or effects removed early, single outliers are log gaps"""
    if not durations:
        return None
    bins = Counter(round(d) for d in durations)
    floor = max(2, len(durations) // 20)
    common = [b for b, n in bins.items() if n >= floor] or [max(bins, key=lambda b: (bins[b], b))]
    top = max(common)
    return round(statistics.median([d for d in durations if round(d) == top]), 1)


def verdict(seen, want, slack: float) -> str:
    """Logs can prove data too low, never too high: a shorter life may just be a spent proc"""
    if seen is None or not want:
        return "ok"
    if seen > want + slack:
        return "exceeds"
    if seen < want - slack:
        return "unconfirmed"
    return "ok"


def taken_talents(tree: dict, last: dict[str, tuple]) -> list[dict]:
    """Granted talents plus, per row, the pick seen last (the last log's last fight), else the default"""
    talents = tree.get("talent", [])
    out = [t for t in talents if t["kind"] != "choice"]
    for level in sorted({t["level"] for t in talents if t["kind"] == "choice"}):
        row = [t for t in talents if t["kind"] == "choice" and t["level"] == level]
        seen = [t for t in row if t["id"] in last]
        out.append(max(seen, key=lambda t: last[t["id"]]) if seen
                   else next((t for t in row if t.get("default")), row[0]))
    return out


def expected(entry: dict, taken: list[dict]) -> tuple[float | None, int | None, list[str]]:
    """Duration and stacks after the taken talents' patches (same rules as patch.rs)"""
    dur = entry.get("duration_secs")
    stacks = entry.get("catalogue", {}).get("max_stacks")
    why = []
    for t in taken:
        for m in t.get("modifies", []):
            if m["effect"] != entry["id"]:
                continue
            s, a = m.get("set", {}), m.get("add", {})
            sc, ac = s.get("catalogue", {}), a.get("catalogue", {})
            before = (dur, stacks)
            dur = s.get("duration_secs", dur)
            if dur is not None and "duration_secs" in a:
                dur = round(dur + a["duration_secs"], 1)
            stacks = sc.get("max_stacks", stacks)
            if "max_stacks" in ac:
                stacks = (stacks or 1) + ac["max_stacks"]
            if (dur, stacks) != before:
                why.append(t["name"])
    return dur, stacks, why


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("logs", nargs="+", help="log folder(s) or combat_*.txt files")
    ap.add_argument("--out", help="write per-effect evidence TOML for generate.py --evidence")
    ap.add_argument("--disc", help="only this discipline (enum name, e.g. Annihilation)")
    ap.add_argument("--catalogue", type=Path, default=CATALOGUE, help="intermediate catalogue TOML directory")
    ap.add_argument("--discipline-ids", type=Path, required=True, help="path to the discipline IDs CSV used by BARAS")
    args = ap.parse_args()

    files = []
    for arg in args.logs:
        p = Path(arg).expanduser()
        files += sorted(p.glob("combat_*.txt")) if p.is_dir() else [p]
    effects, trees = load_catalogue(args.catalogue)
    scan, disc_of = Scan(), discipline_names(args.discipline_ids)
    for f in files:
        scan.file(f, disc_of)
    print(f"read {len(files)} log files\n")

    evidence = []
    for disc in sorted({d for d, _ in scan.count} | {d for d, _ in scan.casts}):
        if args.disc and disc != args.disc:
            continue
        print(f"== {disc}")
        tree = next((t for t in trees if t["discipline"] == disc), None) or {}
        last = {}
        for t in tree.get("talent", []):
            n = sum(scan.casts[(disc, str(r["ability"]))] for r in t.get("detect", []) if "ability" in r)
            n += sum(scan.count[(disc, str(r["effect"]))] for r in t.get("detect", []) if "effect" in r)
            times = [scan.last[k] for r in t.get("detect", [])
                     for k in [(disc, "a", str(r["ability"])) if "ability" in r else None,
                               (disc, "e", str(r["effect"])) if "effect" in r else None]
                     if k in scan.last]
            if times:
                last[t["id"]] = max(times)
            if n:
                print(f"   talent {t['level']:>2} {t['name']}: proven by {n} log lines")
        taken = taken_talents(tree, last)
        listed = set()
        for e in effects:
            if disc not in e.get("disciplines", []) or e["trigger"]["type"] != "effect_applied":
                continue
            want_dur, want_stacks, why = expected(e, taken)
            for eid in map(str, e["trigger"].get("effects", [])):
                listed.add(eid)
                n = scan.count[(disc, eid)]
                if not n:
                    continue
                samples = scan.durations[(disc, eid)]
                dur, stacks = natural(samples), scan.stacks.get((disc, eid))
                v_dur, v_stk = verdict(dur, want_dur, 1.0), verdict(stacks, want_stacks, 0)
                notes = []
                if v_dur != "ok":
                    notes.append(f"lives {dur} s vs expected {want_dur} s ({len(samples)} samples)")
                if v_stk != "ok":
                    notes.append(f"max stacks {stacks} vs expected {want_stacks}")
                worst = "exceeds" if "exceeds" in (v_dur, v_stk) else "unconfirmed" if notes else "ok"
                mark = {"ok": "ok", "exceeds": "!!", "unconfirmed": ".."}[worst]
                note = f" [talents: {', '.join(why)}]" if why else ""
                print(f"   {mark} {e['name']} ({n}x){note}" + (": " + "; ".join(notes) if notes else ""))
                row = {"id": e["id"], "discipline": disc, "effect": int(eid), "seen": n,
                       "log_duration_secs": dur, "log_max_stacks": stacks or None, "verdict": worst}
                # What the base value would be with the talents taken back out (generate.py --prefer-log)
                base_dur, base_stk = e.get("duration_secs"), e.get("catalogue", {}).get("max_stacks")
                if v_dur == "exceeds" and base_dur is not None:
                    row["base_duration_secs"] = round(dur - (want_dur - base_dur), 1)
                if v_stk == "exceeds":
                    row["base_max_stacks"] = stacks - (want_stacks - (base_stk or 1))
                evidence.append(row)
        missing = [(n, eid) for (d, eid), n in scan.count.items()
                   if d == disc and eid not in listed and eid not in (DAMAGE, HEAL)]
        for n, eid in sorted(missing, reverse=True)[:10]:
            print(f"   ?? not in catalogue: {scan.names.get(eid, eid)} {{{eid}}} ({n}x)")
        print()
    print("ok agrees · !! log exceeds the data (data or talent rules wrong) · .. never reached (spent early, not wrong)")

    if args.out:
        body = ["# Written by tools/catalogue/log_evidence.py\n", "version = 1\n"]
        body += [table("[[evidence]]", e) for e in evidence]
        Path(args.out).write_text("\n".join(body), encoding="utf-8", newline="\n")
        print(f"wrote {len(evidence)} evidence rows to {args.out}")


if __name__ == "__main__":
    main()
