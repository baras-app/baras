#!/usr/bin/env python3
"""Generate main-window themes from compact palettes.

Each palette below becomes app/assets/themes/{id}.css, overriding the tokens of
dark.css. A palette is four surfaces (darkest panel to most raised for dark
themes; brightest well to darkest panel for light ones), two text colors, the
accent and gold, and the eight text hues. Every other token (surface tiers,
buttons, text ramp, chart series) is mixed from those. Text hues and the muted
color are nudged toward the text color where a palette's original is too dim
to read on the panel surface (see HUE_CONTRAST and MUTED_CONTRAST).

Hand-written files (dark, light, factions, color-vision) are not touched; factions.css
adds the structural touches of Republic, Empire and Mandalorian on top of their palettes. Register a new id
in app/src/theme.rs.

Usage: gen_themes.py
"""

from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "app" / "assets" / "themes"

HUES = ("red", "orange", "yellow", "green", "teal", "cyan", "blue", "violet")

# fmt: id: (label, light, surfaces bg0..bg3, fg, muted, accent, gold, hues in HUES order[, token overrides])
PALETTES = {
    # ─── BARAS ───────────────────────────────────────────────────────────────
    "high-contrast": ("High Contrast Dark", False, ("#000000", "#050505", "#0f0f0f", "#1c1c1c"), "#ffffff", "#cfcfcf",
                      "#ffd400", "#ffd400",
                      ("#ff7070", "#ffad5c", "#ffe066", "#6fe07f", "#3ee0b0", "#66ddee", "#7cc4ff", "#e08cff"),
                      # Full-strength accent and firm borders: separation by line, not by shade
                      {"accent-rgb": "255, 212, 0", "border-subtle": "rgba(255, 255, 255, 0.22)",
                       "border-light": "rgba(255, 255, 255, 0.38)", "border-medium": "rgba(255, 255, 255, 0.55)",
                       "border-strong": "#9a9a9a", "text-secondary": "#f0f0f0", "text-tertiary": "#e0e0e0"}),
    # Black on white; hues hand-picked for 7:1 on the panel surface (the generator only ensures 4.5)
    "high-contrast-light": ("High Contrast Light", True, ("#ffffff", "#ffffff", "#f4f4f4", "#e4e4e4"), "#000000",
                            "#3d3d3d", "#0038c8", "#6b4a00",
                            ("#9c0c1c", "#853a00", "#624c00", "#0f5c2a", "#005a55", "#005478", "#1640b0", "#6a1fb0"),
                            {"accent-rgb": "0, 56, 200", "border-subtle": "rgba(0, 0, 0, 0.25)",
                             "border-light": "rgba(0, 0, 0, 0.42)", "border-medium": "rgba(0, 0, 0, 0.6)",
                             "border-strong": "#5a5a5a", "text-secondary": "#1a1a1a", "text-tertiary": "#2b2b2b",
                             # Darker 16-player chart tail than the shared light one
                             **{f"series-{i + 9}": c for i, c in enumerate(
                                 ("#006878", "#4d6600", "#80258f", "#70401a", "#414e61", "#7a6400", "#8a1f47",
                                  "#1f6e52"))}}),
    # ─── Faction ──────────────────────────────────────────────────────────────
    # White field, the crest's steel blue as the accent
    "republic": ("Republic", True, ("#ffffff", "#f5f7f9", "#e8edf1", "#d9e1e8"), "#14202b", "#5b6b78",
                 "#2a6a93", "#1d4b6a",
                 ("#b03a35", "#b0561c", "#836609", "#2f7d4a", "#1d7a72", "#1572a0", "#2a6a93", "#6a4ca0")),
    "empire": ("Empire", False, ("#050505", "#0b0b0c", "#121213", "#1c1c1e"), "#ececec", "#8e8e92",
               "#d8303e", "#e05560",
               ("#ee8a86", "#e99f6a", "#d8b462", "#93c48a", "#74c2ae", "#7ab8d0", "#8eaae6", "#bb98dc")),
    # Worn armor green on dark iron, crimson trim, like a Mandalorian warrior's kit
    "mandalorian": ("Mandalorian", False, ("#111310", "#171a16", "#20241e", "#2b3029"), "#e4e2d6", "#9a9886",
                    "#86a05e", "#c04f40",
                    ("#e88a7c", "#e3a06a", "#d6bb6c", "#9cc27a", "#7fbfa4", "#82b6c0", "#93a8cc", "#b9a0c8")),
    # Blue skin, red eyes; the red hue leans orange so errors don't read as the accent
    "chiss": ("Chiss", False, ("#081220", "#0c182a", "#122238", "#1a2e4a"), "#dfe8f6", "#8296b4",
              "#ff4a5a", "#7fb4ff",
              ("#ff9070", "#f0b264", "#e6d070", "#8fd09a", "#70ccba", "#78c4e6", "#8cacf4", "#b89cec")),
    # ─── Soft ───────────────────────────────────────────────────────────────
    "ice": ("Ice", True, ("#ffffff", "#f2f6f9", "#e3ebf1", "#d3dee7"), "#1b2733", "#5f7182",
            "#2f7fb5", "#b05a1a",
            ("#b03a35", "#b0561c", "#836609", "#2f7d4a", "#1d7a72", "#1572a0", "#2c5fa8", "#6a4ca0")),
    "lavender": ("Lavender", True, ("#ffffff", "#f6f3fb", "#ece6f6", "#dfd6ee"), "#2d2640", "#6f6585",
                 "#7c4dcc", "#b4497a",
                 ("#b03a4a", "#b0561c", "#866409", "#2f7d4a", "#1d7a72", "#1572a0", "#3a5fb8", "#7c4dcc")),
    "amethyst": ("Amethyst", False, ("#15111d", "#1b1625", "#241d31", "#30273f"), "#ebe4f5", "#968cab",
                 "#b79cf0", "#f0b8d0",
                 ("#f08aa0", "#eba57c", "#dcc283", "#9fd0a8", "#8ad0c4", "#8cc6e0", "#9db0f0", "#c9a8f0")),
    # A magenta lightsaber in the dark: plum-charcoal surfaces, temple bronze as the gold; red leans
    # vermilion and violet leans blue so neither reads as the accent
    "kyber-rose": ("Kyber Rose", False, ("#140f14", "#1a141a", "#231b23", "#2f2530"), "#f4e6ee", "#a58d9c",
                   "#ff6fb1", "#e8c48f",
                   ("#ff8a70", "#f0a868", "#e2c878", "#9fd49a", "#7fd0bc", "#86c8e2", "#96aef0", "#b79cf0")),
    # Kyber Rose's recipe with a green blade; the green hue leans lime to stay apart from the accent
    "kyber-green": ("Kyber Green", False, ("#0e130f", "#131914", "#1a221c", "#243026"), "#e6f2e8", "#8ca092",
                    "#5fe07a", "#e8c48f",
                    ("#f08a80", "#f0a868", "#e2c878", "#b4d870", "#70d0c0", "#86c8e2", "#96aef0", "#c0a0f0")),
    # ...and a blue blade; the blue hue leans indigo
    "kyber-blue": ("Kyber Blue", False, ("#0c1016", "#10151d", "#171e29", "#202a38"), "#e4ecf6", "#8a98ac",
                   "#4fb0ff", "#e8c48f",
                   ("#f08a80", "#f0a868", "#e2c878", "#9fd49a", "#7fd0bc", "#78d2dc", "#929cf4", "#c0a0f0")),
    # Kyber Rose by daylight: blush paper, the blade deepened to a rose that reads on white
    "kyber-blush": ("Kyber Blush", True, ("#ffffff", "#fbf3f7", "#f5e6ee", "#ecd5e1"), "#3a2230", "#84687a",
                    "#c8347f", "#a3691a",
                    ("#b53a2a", "#b0561c", "#836609", "#2f7d4a", "#1d7a72", "#1572a0", "#3a5fb8", "#6250b0")),
    "rose-pine-dawn": ("Rosé Pine Dawn", True, ("#fffaf3", "#faf4ed", "#f2e9e1", "#e6ddd5"), "#575279",
                       "#797593", "#907aa9", "#b8721b",
                       ("#b4637a", "#c26a38", "#a66d10", "#5a8a5a", "#3f8a8a", "#56949f", "#286983", "#907aa9")),
    # ─── Editor classics ─────────────────────────────────────────────────────
    "gruvbox": ("Gruvbox", False, ("#1d2021", "#282828", "#32302f", "#3c3836"), "#ebdbb2", "#928374",
                "#fe8019", "#fabd2f",
                ("#fb4934", "#fe8019", "#fabd2f", "#b8bb26", "#8ec07c", "#89b8a2", "#83a598", "#d3869b")),
    "tokyo-night": ("Tokyo Night", False, ("#16161e", "#1a1b26", "#1f2335", "#292e42"), "#c0caf5", "#737aa2",
                    "#7aa2f7", "#e0af68",
                    ("#f7768e", "#ff9e64", "#e0af68", "#9ece6a", "#73daca", "#7dcfff", "#7aa2f7", "#bb9af7")),
    "nord": ("Nord", False, ("#272c36", "#2e3440", "#3b4252", "#434c5e"), "#e5e9f0", "#8590a6",
             "#88c0d0", "#ebcb8b",
             ("#bf616a", "#d08770", "#ebcb8b", "#a3be8c", "#8fbcbb", "#88c0d0", "#81a1c1", "#b48ead")),
    "dracula": ("Dracula", False, ("#21222c", "#282a36", "#343746", "#44475a"), "#f8f8f2", "#7a86b6",
                "#bd93f9", "#ffb86c",
                ("#ff5555", "#ffb86c", "#f1fa8c", "#50fa7b", "#6be5c0", "#8be9fd", "#8aa4f8", "#bd93f9")),
    "catppuccin-mocha": ("Catppuccin Mocha", False, ("#181825", "#1e1e2e", "#313244", "#45475a"), "#cdd6f4",
                         "#7f849c", "#cba6f7", "#f9e2af",
                         ("#f38ba8", "#fab387", "#f9e2af", "#a6e3a1", "#94e2d5", "#89dceb", "#89b4fa", "#cba6f7")),
    "catppuccin-latte": ("Catppuccin Latte", True, ("#ffffff", "#eff1f5", "#e6e9ef", "#dce0e8"), "#4c4f69",
                         "#6c6f85", "#8839ef", "#b6730f",
                         ("#d20f39", "#d55a10", "#b6730f", "#2f8a1f", "#137f86", "#0587b8", "#1e66f5", "#8839ef")),
    "rose-pine": ("Rosé Pine", False, ("#16141f", "#191724", "#1f1d2e", "#2a2740"), "#e0def4", "#908caa",
                  "#c4a7e7", "#f6c177",
                  ("#eb6f92", "#ea9a97", "#f6c177", "#95c4a0", "#8ccfc0", "#9ccfd8", "#7fa8d8", "#c4a7e7")),
    "one-dark": ("One Dark", False, ("#21252b", "#282c34", "#2c313a", "#3e4451"), "#abb2bf", "#7f848e",
                 "#61afef", "#e5c07b",
                 ("#e06c75", "#d19a66", "#e5c07b", "#98c379", "#77bca0", "#56b6c2", "#61afef", "#c678dd")),
    "solarized-dark": ("Solarized Dark", False, ("#00212b", "#002b36", "#073642", "#0d4250"), "#c9d1d1",
                       "#6f8790", "#268bd2", "#b58900",
                       ("#dc322f", "#cb4b16", "#b58900", "#859900", "#2aa198", "#35a7c4", "#268bd2", "#6c71c4")),
    "solarized-light": ("Solarized Light", True, ("#fffbef", "#fdf6e3", "#eee8d5", "#e4dcc4"), "#073642",
                        "#6c8288", "#268bd2", "#8f6c00",
                        ("#c22d2a", "#b8430f", "#8f6c00", "#6a7a00", "#1f7f78", "#1d7da3", "#1f6fa8", "#5b60b5")),
    "everforest": ("Everforest", False, ("#232a2e", "#2d353b", "#343f44", "#3d484d"), "#d3c6aa", "#859289",
                   "#a7c080", "#dbbc7f",
                   ("#e67e80", "#e69875", "#dbbc7f", "#a7c080", "#83c092", "#7fbbb3", "#8aa9c4", "#d699b6")),
    "kanagawa": ("Kanagawa", False, ("#16161d", "#1f1f28", "#2a2a37", "#363646"), "#dcd7ba", "#8a8980",
                 "#7e9cd8", "#e6c384",
                 ("#e46876", "#ffa066", "#e6c384", "#98bb6c", "#7aa89f", "#7fb4ca", "#7e9cd8", "#a58fd0")),
}


def rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def hexc(c):
    return "#%02x%02x%02x" % tuple(round(v) for v in c)


def mix(a, b, t):
    """a moved t of the way toward b"""
    return hexc(x + (y - x) * t for x, y in zip(rgb(a), rgb(b)))


def ch(h):
    return ", ".join(map(str, rgb(h)))


def luminance(h):
    c = [v / 255 for v in rgb(h)]
    c = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def contrast(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def readable(color, surfaces, fg, target, steps=20):
    """color, moved toward fg just far enough to reach the WCAG target on every surface"""
    if isinstance(surfaces, str):
        surfaces = (surfaces,)
    for step in range(steps + 1):
        c = mix(color, fg, step / steps)
        if min(contrast(c, s) for s in surfaces) >= target:
            return c
    return fg


# Minimum contrast on the panel surface (bg-mid): hues are read as data text
HUE_CONTRAST = 4.5
# Muted text is small: WCAG AA on every page surface (body, dark, mid, light)
MUTED_CONTRAST = 4.5


# Series 9-16 (16-player charts) aren't palette hues; dark themes inherit dark.css's,
# light themes need light.css's darker set to stay readable on a pale plot
LIGHT_SERIES_TAIL = {
    f"series-{i + 9}": c for i, c in enumerate(
        ("#0f8fa3", "#6a8a00", "#a23bb3", "#8f5a2e", "#5e6f85", "#b39b00", "#9a2a52", "#3f9e7c"))
}


def tokens(light, bg, fg, muted, accent, gold, hues, extras):
    b0, b1, b2, b3 = bg
    surface = b2 if light else mix(b1, b2, 0.4)
    h = {k: readable(v, surface, fg, HUE_CONTRAST) for k, v in zip(HUES, hues)}
    surfaces = (b1, b3, b2, mix(b1, b2, 0.3)) if light else (b1, b0, mix(b1, b2, 0.4), b2)
    muted = readable(muted, surfaces, fg, MUTED_CONTRAST, steps=100)
    common = {
        # Borders, hovers and selections: the accent half-greyed, so a strong
        # accent marks what's active without washing every panel in its hue
        "accent-rgb": ch(mix(accent, muted, 0.5)),
        "swtor-blue": accent,
        "swtor-gold": gold,
        "accent-gold": gold,
        "swtor-red": h["red"],
        "swtor-orange": h["orange"],
        "color-success": h["green"],
        "color-error": h["red"],
        "color-warning": h["yellow"],
        "text-primary": fg,
        "text-secondary": mix(fg, muted, 0.35),
        "text-tertiary": mix(fg, muted, 0.65),
        "text-muted": muted,
        **{f"text-{k}": v for k, v in h.items()},
        "fg-rgb": ch(fg),
        **{f"series-{i + 1}": h[k] for i, k in enumerate(
            ("blue", "orange", "green", "red", "violet", "yellow", "cyan", "teal"))},
        **{f"usage-{i + 1}": h[k] for i, k in enumerate(
            ("yellow", "cyan", "red", "green", "violet", "orange"))},
    }
    if not light:
        deep = mix(b0, "#000000", 0.2)
        mid = mix(b1, b2, 0.4)
        return {
            **common,
            "swtor-blue-bright": mix(accent, fg, 0.3),
            "swtor-blue-dim": mix(accent, b1, 0.55),
            "swtor-gold-dim": mix(gold, b1, 0.45),
            "text-gold": mix(gold, fg, 0.15),
            "text-accent": mix(accent, fg, 0.3),
            "text-heading": mix(accent, b1, 0.45),
            "text-disabled": mix(muted, b1, 0.45),
            "bg-body": b1,
            "bg-dark": b0,
            "bg-mid": mid,
            "bg-light": b2,
            "bg-input": mix(b0, b1, 0.5),
            "bg-elevated": f"rgba({ch(b2)}, 0.96)",
            "bg-drawer": b0,
            "bg-card": mid,
            "bg-card-header": mid,
            "bg-card-input": deep,
            "bg-deep": deep,
            "bg-raised": b3,
            "btn-top": mix(b2, b3, 0.5),
            "btn-bottom": b2,
            "btn-hover-top": b3,
            "btn-hover-bottom": mix(b2, b3, 0.5),
            "border-strong": mix(b3, fg, 0.12),
            **extras,
        }
    return {
        **common,
        "swtor-blue-bright": mix(accent, fg, 0.2),
        "swtor-blue-dim": mix(accent, b0, 0.55),
        "swtor-gold-dim": mix(gold, b0, 0.4),
        "text-gold": gold,
        "text-accent": mix(accent, fg, 0.15),
        "text-heading": mix(accent, fg, 0.3),
        "text-disabled": mix(muted, b1, 0.4),
        **LIGHT_SERIES_TAIL,
        "phase-l": "78%",
        "chart-bg": mix(b0, b1, 0.3),
        "bg-body": b1,
        "bg-dark": b3,
        "bg-mid": b2,
        "bg-light": mix(b1, b2, 0.3),
        "bg-input": b0,
        "bg-elevated": f"rgba({ch(b0)}, 0.96)",
        "bg-drawer": b2,
        "bg-card": mix(b1, b2, 0.3),
        "bg-card-header": mix(b1, b2, 0.6),
        "bg-card-input": b0,
        "bg-deep": mix(b3, fg, 0.05),
        "bg-raised": b0,
        "btn-top": b0,
        "btn-bottom": mix(b0, b2, 0.5),
        "btn-hover-top": b0,
        "btn-hover-bottom": mix(b0, b2, 0.7),
        "recess-k": "0.4",
        "well-bg": f"linear-gradient(180deg, {b0} 0%, {mix(b0, b1, 0.5)} 100%)",
        "border-strong": mix(b3, fg, 0.12),
        "border-accent": "rgba(var(--accent-rgb), 0.18)",
        "border-accent-medium": "rgba(var(--accent-rgb), 0.28)",
        "border-accent-strong": "rgba(var(--accent-rgb), 0.38)",
        "border-accent-heavy": "rgba(var(--accent-rgb), 0.5)",
        "blue-alpha-15": "rgba(var(--accent-rgb), 0.14)",
        "blue-alpha-20": "rgba(var(--accent-rgb), 0.18)",
        "blue-alpha-25": "rgba(var(--accent-rgb), 0.22)",
        "shadow-sm": "0 1px 3px rgba(0, 0, 0, 0.08)",
        "shadow-md": "0 3px 10px rgba(0, 0, 0, 0.1)",
        "shadow-lg": "0 4px 18px rgba(0, 0, 0, 0.14)",
        **extras,
    }


def main():
    for tid, (label, light, bg, fg, muted, accent, gold, hues, *extras) in PALETTES.items():
        toks = tokens(light, bg, fg, muted, accent, gold, hues, extras[0] if extras else {})
        body = "\n".join(f"  --{k}: {v};" for k, v in toks.items())
        scheme = "light" if light else "dark"
        css = (
            f"/* {label.upper()} — generated by scripts/gen_themes.py; edit the palette there */\n\n"
            f':root[data-theme="{tid}"] {{\n  color-scheme: {scheme};\n\n{body}\n}}\n'
        )
        (OUT / f"{tid}.css").write_text(css)
    print(f"wrote {len(PALETTES)} themes to {OUT}")


if __name__ == "__main__":
    main()
