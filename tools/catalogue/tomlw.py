"""Minimal TOML writer: inline tables, multi-line arrays of tables, key order kept."""

import json
from pathlib import Path


def value(v) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return repr(round(v, 3))
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{key(k)} = {value(x)}" for k, x in v.items()) + " }"
    if isinstance(v, (list, tuple)):
        if any(isinstance(x, dict) for x in v):
            return "[\n" + "".join(f"  {value(x)},\n" for x in v) + "]"
        return "[" + ", ".join(value(x) for x in v) + "]"
    raise TypeError(f"unsupported TOML value {v!r}")


def key(k) -> str:
    k = str(k)
    return k if k.replace("_", "").replace("-", "").isalnum() else json.dumps(k)


def table(header: str, entry: dict) -> str:
    lines = [header]
    lines += [f"{key(k)} = {value(v)}" for k, v in entry.items() if v is not None]
    return "\n".join(lines) + "\n"


def write_all(root: Path, files: dict[Path, str]):
    """Write the files and drop the effect and talent files of an earlier run"""
    for path, text in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
    for path in root.glob("*/*.toml"):
        if path not in files:
            path.unlink()
