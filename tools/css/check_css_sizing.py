#!/usr/bin/env python3
"""Fail on CSS that breaks on small windows or shrinks text below readable sizes.

The app is fully supported from 1280x650 CSS pixels (a 1080p monitor at 150%
display scaling) and must stay usable down to 960x600. See docs/ui-sizing.md.

Rules:
  font-px        font-size in px (ignores text scaling); :root is exempt
  font-viewport  font-size tied to vh/vw
  font-tiny      font-size under 0.6875rem / 0.6875em / 11px, icons aside
  fixed-wide     width or min-width of 12rem / 12em / 192px or more as a bare
                 length (cap it: min(20rem, 100%))
  media-width    @media width query (use a container query: what matters is
                 the element's own width, not the window's)
  popover-vh     max-height as a bare vh value (ignores what sits above it)

A rule right after a comment containing `sizing-ok: <reason>` is exempt.

Violations that already exist are listed in css_sizing_allowlist.txt and are
not reported; `--update` rewrites that list from the current stylesheets.

Usage: check_css_sizing.py [--update] [CSS_DIR]
"""

import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ALLOWLIST = Path(__file__).with_name("css_sizing_allowlist.txt")

COMMENT = re.compile(r"/\*.*?\*/", re.S)
LENGTH = re.compile(r"^(\d*\.?\d+)(rem|em|px)$")
PX = re.compile(r"(?<![\w.#-])\d*\.?\d+px\b")
VIEWPORT = re.compile(r"\d(?:vh|vw)\b")
BARE_VH = re.compile(r"^\d*\.?\d+vh$")
MEDIA_WIDTH = re.compile(r"\b(?:max|min)-width\b")
ICON = re.compile(r"^i$|::?(?:before|after)|\.[\w-]*(?:icon|caret)")

FONT_FLOOR = {"rem": 0.6875, "em": 0.6875, "px": 11}
WIDE_FROM = {"rem": 12, "em": 12, "px": 192}


def is_icon(selector: str) -> bool:
    """Every comma-separated part targets an icon element or pseudo-element"""
    return all(ICON.search(re.split(r"[\s>+~]+", part.strip())[-1]) for part in selector.split(","))


def declaration(selector: str, prop: str, value: str):
    """Rule ids one declaration breaks, in a fixed order"""
    value = value.replace("!important", "").strip()
    length = LENGTH.match(value)
    if prop == "font-size" and selector != ":root":
        if PX.search(value):
            yield "font-px"
        if VIEWPORT.search(value):
            yield "font-viewport"
        if length and float(length[1]) < FONT_FLOOR[length[2]] and not is_icon(selector):
            yield "font-tiny"
    elif prop in ("width", "min-width"):
        if length and float(length[1]) >= WIDE_FROM[length[2]]:
            yield "fixed-wide"
    elif prop == "max-height" and BARE_VH.match(value):
        yield "popover-vh"


def declarations(css: str, marker: str):
    """(line, selector, property, value) for every declaration of a style rule,
    and (line, prelude, "@", prelude) for every at-rule; a rule right after a
    comment containing `marker` is skipped"""
    exempt = [m.end() for m in COMMENT.finditer(css) if marker in m.group()]
    css = COMMENT.sub(lambda m: re.sub(r"[^\n]", " ", m.group()), css)
    # Open blocks: the selector of a style rule, None for an at-rule or an exempt rule
    stack = []
    start = 0
    for token in re.finditer(r"[{};]", css):
        text = css[start : token.start()]
        line = css.count("\n", 0, token.start() - len(text.lstrip())) + 1
        if token.group() == "{":
            prelude = " ".join(text.split())
            is_exempt = any(start <= end <= token.start() for end in exempt)
            if prelude.startswith("@"):
                if not is_exempt:
                    yield line, prelude, "@", prelude
                stack.append(None)
            else:
                stack.append(None if is_exempt else prelude)
        else:
            selector = stack[-1] if stack else None
            if selector and ":" in text:
                prop, value = (part.strip() for part in text.split(":", 1))
                yield line, selector, prop.lower(), " ".join(value.split())
            if token.group() == "}" and stack:
                stack.pop()
        start = token.end()


def scan(css: str):
    """(line, rule_id, selector, property, value) for every violation"""
    for line, selector, prop, value in declarations(css, "sizing-ok:"):
        if prop == "@":
            if value.startswith("@media") and MEDIA_WIDTH.search(value):
                yield line, "media-width", value, "@media", value
        else:
            for rule_id in declaration(selector, prop, value):
                yield line, rule_id, selector, prop, value


def violations(css: str):
    return [v[1:] for v in scan(css)]


def allow_key(file: str, violation) -> str:
    """No line number: an unrelated edit above a rule must not make it new"""
    return "|".join((file, *violation))


def main() -> int:
    args = [a for a in sys.argv[1:] if a != "--update"]
    css_dir = Path(args[0]) if args else ROOT / "app" / "assets"
    found = []
    for path in sorted(css_dir.glob("*.css")):
        for line, *violation in scan(path.read_text()):
            found.append((allow_key(path.name, violation), path.name, line, violation))

    if "--update" in sys.argv:
        keys = sorted(key for key, *_ in found)
        ALLOWLIST.write_text("".join(f"{k}\n" for k in keys))
        counts = Counter(v[0] for *_, v in found)
        print(f"{len(keys)} existing violations recorded: " + ", ".join(f"{r} {n}" for r, n in sorted(counts.items())))
        return 0

    allowed = Counter(ALLOWLIST.read_text().splitlines()) if ALLOWLIST.exists() else Counter()
    new = []
    for key, name, line, (rule_id, selector, prop, value) in found:
        if allowed[key] > 0:
            allowed[key] -= 1
        else:
            shown = selector if prop == "@media" else f"{selector} {{ {prop}: {value} }}"
            new.append(f"{name}:{line}  {rule_id}  {shown}")
    fixed = sum(allowed.values())
    if fixed:
        print(f"{fixed} allowlisted violation(s) no longer exist: fixed, remove with --update")
    if new:
        print("\n".join(new))
        print(f"\n{len(new)} new sizing violation(s). Rules and alternatives: docs/ui-sizing.md")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
