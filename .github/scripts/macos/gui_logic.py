"""What gui_check.py decides from what it saw. Nothing here needs a Mac."""

import json
import struct
import zlib
from pathlib import Path

PASS, FAIL = "pass", "fail"
# Something the case needs did not work, which says nothing about BARAS. Red all the same, or it would go unnoticed
BLOCKED = "blocked"
# Written down, never red
RECORD = "record"

MIN_OVERLAY_SIZE = 50

# ─── Windows ───


def overlays_of(windows: list, pid: int) -> list:
    """BARAS's windows above the normal level. The menu bar icon is one as well, but smaller than any overlay."""
    return [
        window
        for window in windows
        if window["pid"] == pid
        and window["layer"] > 0
        and min(window["frame"]["width"], window["frame"]["height"]) >= MIN_OVERLAY_SIZE
    ]


def window_by_id(windows: list, window_id: int) -> dict | None:
    return next((window for window in windows if window["id"] == window_id), None)


def nearest(windows: list, x: float, y: float) -> dict | None:
    """The window whose top left corner is closest to a point."""
    return min(windows, default=None, key=lambda w: abs(w["frame"]["x"] - x) + abs(w["frame"]["y"] - y))


def order_problems(windows: list, pid: int, game_id: int | None, expected: int) -> list:
    """Why the overlays are not all on screen and in front of the game's window. Empty when they are."""
    overlays = overlays_of(windows, pid)
    problems = []
    if len(overlays) != expected:
        problems.append(f"{len(overlays)} overlay windows instead of {expected}")
    if hidden := sum(not overlay["on_screen"] for overlay in overlays):
        problems.append(f"{hidden} overlays are not on screen")
    if clear := sum(overlay["alpha"] <= 0 for overlay in overlays):
        problems.append(f"{clear} overlays are fully transparent")
    if game_id is None:
        return problems
    game = window_by_id(windows, game_id)
    if game is None or not game["on_screen"]:
        problems.append("the stand-in's window is not on screen")
        return problems
    behind = [overlay for overlay in overlays if overlay["on_screen"] and overlay["order"] > game["order"]]
    if behind:
        layers = ", ".join(sorted({str(overlay["layer"]) for overlay in behind}))
        problems.append(f"{len(behind)} overlays (layer {layers}) are behind the stand-in (layer {game['layer']})")
    return problems


def resize_error(samples: list, grip: float) -> float:
    """How far the window's bottom right corner was from the pointer holding it, at worst. `grip` is how far inside the
    corner it took hold."""
    errors = [
        max(
            abs(sample["frame"]["x"] + sample["frame"]["width"] - grip - sample["x"]),
            abs(sample["frame"]["y"] + sample["frame"]["height"] - grip - sample["y"]),
        )
        for sample in samples
        if "frame" in sample
    ]
    return max(errors, default=float("inf"))


# ─── Pictures ───


class Picture:
    """An 8-bit RGB or RGBA PNG, as screencapture writes them. Alpha is dropped."""

    def __init__(self, data: bytes) -> None:
        if data[:8] != b"\x89PNG\r\n\x1a\n":
            raise ValueError("not a PNG")
        self.width, self.height, depth, color, _, _, interlaced = struct.unpack(">IIBBBBB", data[16:29])
        if depth != 8 or color not in (2, 6) or interlaced:
            raise ValueError(f"PNG with depth {depth}, color type {color}, interlacing {interlaced}")
        packed, at = b"", 8
        while at < len(data):
            length = int.from_bytes(data[at : at + 4], "big")
            if data[at + 4 : at + 8] == b"IDAT":
                packed += data[at + 8 : at + 8 + length]
            at += length + 12
        size = 4 if color == 6 else 3
        self.pixels = [
            tuple(row[x : x + 3])
            for row in _rows(zlib.decompress(packed), self.width * size, size)
            for x in range(0, self.width * size, size)
        ]

    def page_colors(self) -> int:
        """Of a picture of the main window. Its title bar has enough colors to hide an empty page."""
        return len(set(self.pixels[len(self.pixels) // 4 :]))

    def average(self) -> tuple:
        return tuple(sum(pixel[i] for pixel in self.pixels) / len(self.pixels) for i in range(3))


def _rows(data: bytes, stride: int, size: int):
    """Undoes the PNG row filters."""
    above = bytearray(stride)
    for start in range(0, len(data), stride + 1):
        kind, row = data[start], bytearray(data[start + 1 : start + 1 + stride])
        for i in range(stride):
            left = row[i - size] if i >= size else 0
            up, corner = above[i], above[i - size] if i >= size else 0
            if kind == 1:
                row[i] = (row[i] + left) & 255
            elif kind == 2:
                row[i] = (row[i] + up) & 255
            elif kind == 3:
                row[i] = (row[i] + (left + up) // 2) & 255
            elif kind == 4:
                guess = left + up - corner
                near = min((left, up, corner), key=lambda value: abs(guess - value))
                row[i] = (row[i] + near) & 255
        yield row
        above = row


def _differs(a: tuple, b: tuple) -> bool:
    return max(abs(a[i] - b[i]) for i in range(3)) > 12


def share_unlike(picture: Picture, color: tuple) -> float:
    """Share of the pixels that are not of that color."""
    return sum(_differs(pixel, color) for pixel in picture.pixels) / len(picture.pixels)


def share_changed(before: Picture, after: Picture) -> float:
    if (before.width, before.height) != (after.width, after.height):
        return 1.0
    return sum(map(_differs, before.pixels, after.pixels)) / len(before.pixels)


# ─── Processor time ───


def cpu_seconds(text: str) -> float:
    """From the TIME column of ps: [[days-]hours:]minutes:seconds."""
    days, _, clock = text.rpartition("-")
    seconds = 0.0
    for part in clock.split(":"):
        seconds = seconds * 60 + float(part)
    return seconds + int(days or 0) * 86400


# ─── Summary ───


def read_results(folder: Path) -> list:
    return [json.loads(path.read_text()) for path in sorted(folder.glob("[0-9][0-9]-*.json"))]


def summary(title: str, results: list) -> str:
    marks = {PASS: "✅ pass", FAIL: "❌ fail", BLOCKED: "⚠️ blocked", RECORD: "📝 recorded"}
    lines = [f"### {title}", "", "| Case | Result | What was seen |", "|---|---|---|"]
    for result in results:
        seen = result["seen"].replace("|", "\\|").replace("\n", " ")
        lines.append(f"| {result['case']} | {marks[result['status']]} | {seen} |")
    if any(result["status"] == BLOCKED for result in results):
        lines += ["", "Blocked: a step the case needs did not work, so it says nothing about BARAS."]
    return "\n".join(lines) + "\n"


def is_red(results: list) -> bool:
    return not results or any(result["status"] in (FAIL, BLOCKED) for result in results)
