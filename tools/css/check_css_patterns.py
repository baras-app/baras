#!/usr/bin/env python3
"""Fail on CSS that sidesteps the shared patterns. See docs/ui-patterns.md.

Rules:
  raw-color    hex, rgb() or hsl() literal in a feature stylesheet: colors come
               from the theme tokens in themes/ (channel tints such as
               rgba(var(--fg-rgb), 0.06) are fine)
  base-family  a selector claims a class of a shared base family (btn-*, input-*,
               modal-*, ...): a new member, or a feature stylesheet restyling one

A rule right after a comment containing `pattern-ok: <reason>` is exempt from
raw-color. A new base-family member is approved by rerunning with --update.

Violations that already exist are listed in css_pattern_allowlist.txt and are
not reported; `--update` rewrites that list from the current stylesheets.

Usage: check_css_patterns.py [--update] [CSS_DIR]
"""

import re
import sys
from collections import Counter
from pathlib import Path

from check_css_classes import FIRST_CLASS, selectors
from check_css_sizing import declarations

ROOT = Path(__file__).resolve().parents[2]
ALLOWLIST = Path(__file__).with_name("css_pattern_allowlist.txt")

COLOR = re.compile(r"#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?)\((?![^)]*var\()[^)]*\)")
BASE_FAMILY = re.compile(
    r"^(?:(?:btn|input|modal|hint|tag|text|flex|gap|w|form-card|empty-state)(?:-[\w-]+)?"
    r"|panel|form-row|form-field|filter-pills)$"
)


def scan(css: str):
    """(line, rule_id, subject, detail) for every violation"""
    for line, selector, prop, value in declarations(css, "pattern-ok:"):
        if prop != "@":
            for color in COLOR.findall(value):
                yield line, "raw-color", f"{selector} {{ {prop} }}", color
    claimed = set()
    for selector, line in selectors(css):
        if (m := FIRST_CLASS.match(selector)) and BASE_FAMILY.match(m[1]) and m[1] not in claimed:
            claimed.add(m[1])
            yield line, "base-family", f".{m[1]}", ""


def main() -> int:
    args = [a for a in sys.argv[1:] if a != "--update"]
    css_dir = Path(args[0]) if args else ROOT / "app" / "assets"
    found = []
    for path in sorted(css_dir.glob("*.css")):
        for line, rule_id, subject, detail in scan(path.read_text()):
            # No line number: an unrelated edit above a rule must not make it new
            key = "|".join((path.name, rule_id, subject, detail))
            found.append((key, path.name, line, rule_id, subject, detail))

    if "--update" in sys.argv:
        keys = sorted(key for key, *_ in found)
        ALLOWLIST.write_text("".join(f"{k}\n" for k in keys))
        counts = Counter(rule_id for _, _, _, rule_id, *_ in found)
        print(f"{len(keys)} existing violations recorded: " + ", ".join(f"{r} {n}" for r, n in sorted(counts.items())))
        return 0

    allowed = Counter(ALLOWLIST.read_text().splitlines()) if ALLOWLIST.exists() else Counter()
    new = []
    for key, name, line, rule_id, subject, detail in found:
        if allowed[key] > 0:
            allowed[key] -= 1
        else:
            new.append(f"{name}:{line}  {rule_id}  {subject} {detail}".rstrip())
    fixed = sum(allowed.values())
    if fixed:
        print(f"{fixed} allowlisted violation(s) no longer exist: fixed, remove with --update")
    if new:
        print("\n".join(new))
        print(f"\n{len(new)} new pattern violation(s). Rules and alternatives: docs/ui-patterns.md")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
