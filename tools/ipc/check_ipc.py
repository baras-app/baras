#!/usr/bin/env python3
"""Check what the page and the backend say to each other, which no compiler looks at.

- Every command the page calls exists, and gets exactly the arguments it takes (an `Option` may be left out)
- Every #[tauri::command] is registered in lib.rs
- Every event of crates/baras-types/src/events.rs is sent by the backend and listened to by the page, by its constant
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Given by Tauri, not by the page
INJECTED = r"\b(State|AppHandle|WebviewWindow|Window|Channel)\b"
CALL = re.compile(r"\b(?:invoke|try_invoke|invoke_query|call_backend)\(\s*")
FN = re.compile(r"^(?:pub(?:\([^)]*\))? )?(?:async )?fn (\w+)", re.M)


def camel(name):
    first, *rest = name.split("_")
    return first + "".join(part.capitalize() for part in rest)


def closing(text, start):
    """Index of the bracket that closes the one before `start`"""
    depth = 1
    for i in range(start, len(text)):
        depth += {"(": 1, ")": -1}.get(text[i], 0)
        if depth == 0:
            return i
    raise ValueError("unbalanced parentheses")


def split_top(text):
    """At the commas outside of brackets"""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c in "<([{":
            depth += 1
        elif c in ">)]}":
            depth -= 1
        elif c == "," and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    return [p.strip() for p in parts + [text[start:]] if p.strip()]


def without_comments(text):
    return re.sub(r"(?m)^\s*//.*$|(?<=[,;{] )//.*$", "", text)


def commands(sources):
    """name -> {argument: whether it may be left out}"""
    text = "\n".join(without_comments(s) for s in sources)
    injected = INJECTED
    for alias in re.findall(r"^(?:pub )?type (\w+)(?:<[^>]*>)? =[^;]*\bState<", text, re.M):
        injected += rf"|\b{alias}\b"
    found = {}
    for attr in re.finditer(r"#\[(?:tauri::)?command([^\]]*)\]", text):
        head = re.compile(r"fn\s+(\w+)\s*(?:<[^(]*>)?\(").search(text, attr.end())
        case = str if "snake_case" in attr[1] else camel
        args = {}
        for arg in split_top(text[head.end() : closing(text, head.end())]):
            name, kind = (part.strip() for part in arg.split(":", 1))
            if not re.search(injected, kind):
                args[case(name.removeprefix("mut ").removeprefix("_"))] = kind.startswith("Option<")
        found[head[1]] = args
    return found


def registered(lib):
    without_attributes = re.sub(r"#\[[^\]]*\]", "", without_comments(lib))
    handlers = re.search(r"generate_handler!\s*\[(.*?)\]", without_attributes, re.S)[1]
    return {path.split("::")[-1].strip() for path in split_top(handlers)}


def calls(api):
    """(function, command or None when it is not a literal, arguments) of each call in api.rs"""
    api = without_comments(api)
    starts = [m.start() for m in FN.finditer(api)] + [len(api)]
    found = []
    for start, end in zip(starts, starts[1:]):
        body = api[start:end]
        name = FN.match(body)[1]
        # The helpers pass on what they were given
        if re.search(r"\(\s*cmd: &str", body):
            continue
        keys = set(re.findall(r'\bjs_set\(\s*&?\w+,\s*"(\w+)"', body))
        keys |= set(re.findall(r'\bbuild_args\(\s*"(\w+)"', body))
        if "js_set_entity_id(" in body:
            keys.add("entityId")
        for call in CALL.finditer(body):
            literal = re.compile(r'"(\w+)"').match(body, call.end())
            found.append((name, literal[1] if literal else None, keys))
    return found


def script_calls(script):
    found = []
    for name, keys in re.findall(r"\.invoke\(\s*'(\w+)'(?:,\s*\{([^}]*)\})?", script):
        found.append(("script", name, {key.split(":")[0].strip() for key in keys.split(",") if key.strip()}))
    return found


def command_problems(known, names, called):
    for name in sorted(set(known) - names):
        yield f"command {name} is not in generate_handler"
    for function, name, keys in called:
        if name is None:
            yield f"{function}: the command is not written out, so it can't be checked"
        elif name not in known:
            yield f"{function}: no command {name}"
        else:
            args = known[name]
            for key in sorted(keys - set(args)):
                yield f"{function}: {name} takes no argument {key}"
            for key in sorted(key for key, optional in args.items() if not optional and key not in keys):
                yield f"{function}: {name} is missing {key}"
    for name in sorted(set(known) - {name for _, name, _ in called}):
        yield f"command {name} is never called"


def event_problems(events, backend, page):
    for name, value in re.findall(r'pub const (\w+): &str = "([^"]+)"', events):
        for side, text in (("sent by the backend", backend), ("listened to by the page", page)):
            if not re.search(rf"\bevents::{name}\b", text):
                yield f"event {name} is not {side}"
            if f'"{value}"' in text:
                yield f'"{value}" is written out. Use events::{name}'
    for text in (backend, page):
        for sent in re.findall(r'(?:\.emit\(|Emitter::emit\(\s*\w+,|use_tauri_(?:event|payload)\()\s*"([^"]+)"', text):
            yield f'event "{sent}" has no constant in events.rs'


def read(folder, pattern="*.rs"):
    return [p.read_text(encoding="utf-8") for p in sorted((ROOT / folder).rglob(pattern))]


def main():
    backend, page = read("app/src-tauri/src"), read("app/src")
    api = (ROOT / "app/src/api.rs").read_text(encoding="utf-8")
    called = calls(api) + [call for script in read("app/src-tauri/src", "*.js") for call in script_calls(script)]
    lib = (ROOT / "app/src-tauri/src/lib.rs").read_text(encoding="utf-8")
    events = (ROOT / "crates/baras-types/src/events.rs").read_text(encoding="utf-8")
    known = commands(backend)
    problems = list(command_problems(known, registered(lib), called))
    problems += event_problems(events, "\n".join(backend), "\n".join(page))
    for problem in problems:
        print(f"ipc: {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"ipc: {len(known)} commands and {events.count('pub const ')} events match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
