#!/usr/bin/env python3
"""Check a release changelog against the house voice.

Usage: python3 tools/changelog_check.py changelogs/v2026.12.30.md

The voice is "state of the app": every line says what is true now, in the third person and the
present tense. Fixes lead with the symptom. No line starts with a past-tense verb, the sections
come from a fixed list, and "Bugfixes" is last with every line prefixed by its area. The rules
live in the draft-release skill; this program is what makes them hold on a rushed release.

Exit code 1 lists every violation as path:line: message.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

# Sections a release file may use. Keep this list short: a new area needs a reason.
SECTIONS = [
    "Effects",
    "Analysis",
    "Overlays",
    "Timers",
    "Encounters",
    "History",
    "Settings",
    "Themes",
    "After updating",
    "For developers",
    "Bugfixes",
]
CATCH_ALL = "Bugfixes"
# What a Bugfixes line may say before its colon.
PREFIXES = [
    "Effects", "Analysis", "Overlays", "Timers", "Encounters", "History", "Settings", "Themes",
    "Class Kits", "Linux", "Windows", "macOS", "Parsely",
]

# Past-tense openings turn a line into a commit subject. This is the rule the voice exists for.
PAST_FIRST = {
    "added", "changed", "corrected", "fixed", "improved", "increased", "introduced", "kept",
    "made", "moved", "reduced", "removed", "renamed", "reordered", "replaced", "restored",
    "reverted", "reworked", "split", "stopped", "switched", "unhid", "updated",
}
# Naming the action instead of the thing: a warning, because nouns read the same way.
IMPERATIVE_FIRST = {
    "add", "change", "click", "disable", "drag", "enable", "enter", "filter", "fix", "give",
    "hide", "keep", "move", "open", "pick", "press", "remove", "select", "set", "show", "update",
    "use",
}

MARKETING = [
    r"\brobust\b", r"\bseamless(ly)?\b", r"\benhanced?\b", r"\bcomprehensive\b", r"\bpowerful\b",
    r"\bleverage\b", r"\bdelv(e|ing)\b", r"\belevat(e|ing)\b", r"\bunlock\b", r"\beffortless(ly)?\b",
    r"\bstreamlin(e|ed|es|ing)\b", r"\bcutting-edge\b", r"\bworld-class\b", r"\bbest-in-class\b",
    r"\bexciting\b", r"\bnow you can\b", r"\bvarious (bug )?fixes\b", r"\bmisc(ellaneous)? fixes\b",
    r"\bfixed (an? )?(issue|bug) (with|where|that)\b", r"\bbug fixes and performance improvements\b",
]
FIRST_PERSON = [r"\bwe\b", r"\bour\b", r"\bus\b", r"\busers\b", r"\bI\b"]

# Lower-case spellings of names the app and the game capitalize.
CASING = [
    (r"(?<!\.)\bparsely\b(?!\.io)", "Parsely"),
    (r"\bmeta build\b", "Meta Build"),
    (r"\bdark charge\b", "Dark Charge"),
    (r"\bpvp\b", "PvP"),
    (r"\bpve\b", "PvE"),
    (r"\bswtor\b", "SWTOR"),
    (r"\bbaras\b", "BARAS"),
    (r"\bnpc health\b", "NPC Health"),
    (r"\beffect uptime\b", "Effect Uptime"),
    (r"\bclass kits\b", "Class Kits"),
    (r"\boverlays follow analysis\b", "Overlays Follow Analysis"),
    (r"\bbar spacing\b", "Bar Spacing"),
    (r"\bshrink to fit\b", "Shrink to Fit"),
    (r"\bmax entries\b", "Max Entries"),
    (r"\bpull start times\b", "Pull Start Times"),
]

MAX_WORDS = 40
MAX_SENTENCES = 2
CREDIT = re.compile(r"\s*\(credit:[^)]*\)$", re.IGNORECASE)


def sentence_count(text: str) -> int:
    return len(re.split(r"(?<=[.!?])\s+(?=[A-Z])", text.strip()))


def wording_issues(text: str) -> list[str]:
    issues = []
    for pattern in MARKETING + FIRST_PERSON:
        found = re.search(pattern, text, re.IGNORECASE)
        if found:
            issues.append(f"wording to avoid: {found.group(0)!r}")
    for pattern, name in CASING:
        found = re.search(pattern, text, re.IGNORECASE)
        if found and found.group(0) != name:
            issues.append(f"capitalize {found.group(0)!r} as {name!r}")
    if re.search(r"\bHP\b", text):
        issues.append("'HP' is 'NPC Health' in the app")
    if "!" in text or "?" in text:
        issues.append("no exclamation or question marks")
    return issues


def check_bullet(number: int, section: str, bullet: str, fail, warn) -> None:
    body = CREDIT.sub("", bullet).strip()
    words = body.split()
    if not words:
        fail(number, "empty line")
        return
    if not body.endswith("."):
        fail(number, "no closing period")
    if not (words[0][0].isupper() or words[0][0].isdigit()):
        fail(number, "line starts lower case")

    first = words[0].strip("\"'([{").lower().rstrip(",.:;")
    if first in PAST_FIRST:
        fail(number, f"starts with a past-tense verb ({words[0]!r}); say what is true now")
    elif first in IMPERATIVE_FIRST:
        warn(number, f"starts with what may be a verb ({words[0]!r}); lead with the thing")

    for issue in wording_issues(body):
        (fail if issue.startswith(("wording", "'HP'", "no exclamation")) else warn)(number, issue)

    limit = 1 if section == CATCH_ALL else MAX_SENTENCES
    count = sentence_count(body)
    if count > limit:
        fail(number, f"{count} sentences; at most {limit} in {section}")
    if len(words) > MAX_WORDS:
        warn(number, f"{len(words)} words; over {MAX_WORDS}, split it or make it a feature")

    if section == CATCH_ALL:
        head, colon, _ = body.partition(": ")
        if not colon:
            fail(number, "a Bugfixes line starts with its area: 'Analysis: ...'")
        elif head not in PREFIXES:
            fail(number, f"unknown area {head!r}; allowed: {', '.join(PREFIXES)}")


def check(path: Path) -> int:
    errors: list[str] = []
    warnings: list[str] = []

    def fail(number: int, message: str) -> None:
        errors.append(f"{path}:{number}: {message}")

    def warn(number: int, message: str) -> None:
        warnings.append(f"{path}:{number}: {message}")

    lines = path.read_text(encoding="utf-8").splitlines()
    if not lines:
        print(f"{path}: empty file")
        return 1

    want = f"# v{path.stem.removeprefix('v')}"
    if lines[0] != want:
        fail(1, f"first line is {lines[0]!r}, want {want!r}")

    section = None
    seen: list[str] = []
    bullets = 0
    for number, raw in enumerate(lines[1:], start=2):
        line = raw.rstrip()
        if not line:
            continue

        if line.startswith("## "):
            name = line[3:].strip()
            if section is not None and bullets == 0:
                fail(number, f"section {section!r} has no lines")
            section, bullets = name, 0
            seen.append(name)
            if name not in SECTIONS:
                fail(number, f"unknown section {name!r}; allowed: {', '.join(SECTIONS)}")
            if seen.count(name) > 1:
                fail(number, f"section {name!r} appears twice")
            if name != CATCH_ALL and CATCH_ALL in seen:
                fail(number, f"{CATCH_ALL} is the last section; {name!r} comes after it")
            continue

        if section is None:
            # The intro paragraph: no bullet rules, but the same wording bans.
            for issue in wording_issues(line):
                warn(number, issue)
            continue

        if line.startswith("- "):
            bullets += 1
            check_bullet(number, section, line[2:].strip(), fail, warn)
            continue

        warn(number, "prose under a section; make it a line")

    if section is not None and bullets == 0:
        fail(len(lines), f"section {section!r} has no lines")
    if CATCH_ALL in seen and seen[-1] != CATCH_ALL:
        fail(len(lines), f"{CATCH_ALL} must be the last section")

    for line in errors + warnings:
        print(line)
    print(f"\n{path}: {len(errors)} errors, {len(warnings)} warnings")
    if errors:
        print("voice rules live in the draft-release skill")
        return 1
    print("house voice OK")
    return 0


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: python3 tools/changelog_check.py <changelogs/vVERSION.md>")
        return 2
    path = Path(argv[1])
    if not path.is_file():
        print(f"{path}: no such file")
        return 2
    return check(path)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
