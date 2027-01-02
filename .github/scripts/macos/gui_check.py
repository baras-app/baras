#!/usr/bin/env python3
"""Runs BARAS over a stand-in for the game on a real macOS desktop and writes down what happens (macos-gui.yml).

gui_check.py run <BARAS.app> <folder with standin and desktop> <results folder>
gui_check.py judge <case file>...      decides again on the window order saved in a case file; needs no Mac
gui_check.py summary <results folder>  the table for the job's page; needs no Mac
"""

import json
import os
import plistlib
import re
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

import gui_logic as logic
import gui_seed as seed

KEY_H, KEY_W, KEY_SPACE = "4", "13", "49"
# A spot no overlay comes near: shows the stand-in's plain color
EMPTY_SPOT = {"x": 600, "y": 100, "width": 20, "height": 20}
# How far inside the corner a resize takes hold; BARAS's corner handle is 20 px
GRIP = 6
CPU_SECONDS = 60


class Failed(Exception):
    """BARAS did the wrong thing."""


class Blocked(Exception):
    """The case could not be tried."""


def call(*command, timeout: float = 30) -> str:
    name = Path(command[0]).name
    try:
        done = subprocess.run([str(part) for part in command], capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        raise Blocked(f"{name} hung") from None
    if done.returncode:
        raise Blocked(f"{name} failed: {(done.stderr or done.stdout).strip()[:300]}")
    return done.stdout


def wait_until(check, seconds: float):
    """The first truthy answer, or the last one when time runs out."""
    end = time.monotonic() + seconds
    while not (answer := check()) and time.monotonic() < end:
        time.sleep(0.25)
    return answer


def is_running(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def stop(pid: int) -> None:
    for how in (signal.SIGTERM, signal.SIGKILL):
        if is_running(pid):
            os.kill(pid, how)
            wait_until(lambda: not is_running(pid), 5)


class Game:
    """The stand-in (standin.swift) in one of its modes, active and taking keys."""

    def __init__(self, bundle: Path, mode: str, log: Path, desktop) -> None:
        self.bundle, self.log, self.desktop = bundle, log, desktop
        call("open", "-n", "-a", bundle, "--args", mode, log)
        started = self.wait_for("started", 0, 20)
        self.pid, self.window = started["pid"], started["window"]
        if mode == "space" and not self.wait_for("fullscreen", 0, 20)["ok"]:
            raise Blocked("the stand-in did not get a fullscreen Space")
        if not wait_until(lambda: self.desktop("windows")["active_pid"] == self.pid, 10):
            raise Blocked("the stand-in did not become the active app")
        time.sleep(1)

    def events(self) -> list:
        if not self.log.exists():
            return []
        return [json.loads(line) for line in self.log.read_text().splitlines(keepends=True) if line.endswith("\n")]

    def since(self, mark: int, kind: str) -> list:
        return [event for event in self.events()[mark:] if event["event"] == kind]

    def wait_for(self, kind: str, mark: int, seconds: float) -> dict:
        found = wait_until(lambda: self.since(mark, kind), seconds)
        if not found:
            raise Blocked(f"the stand-in never reported '{kind}'")
        return found[0]

    def takes_keys(self) -> bool:
        mark = len(self.events())
        self.desktop("key", KEY_SPACE)
        return bool(wait_until(lambda: self.since(mark, "keyDown"), 3))

    def activate(self) -> None:
        call("open", "-a", self.bundle)
        if not wait_until(lambda: self.desktop("windows")["active_pid"] == self.pid, 10):
            raise Blocked("the stand-in did not come back to the front")
        time.sleep(1.5)


class Check:
    def __init__(self, app: Path, helpers: Path, results: Path) -> None:
        self.app, self.helpers, self.results = app.resolve(), helpers.resolve(), results.resolve()
        self.results.mkdir(parents=True, exist_ok=True)
        self.work = self.results.parent / f"{self.results.name}-work"
        self.config = self.work / "config"
        self.log = seed.CombatLog(self.work / "logs")
        seed.write_config(self.config, self.log.path.parent)
        info = plistlib.loads((self.app / "Contents/Info.plist").read_bytes())
        self.bundle_id, self.version = info["CFBundleIdentifier"], info["CFBundleShortVersionString"]
        self.pid = 0
        self.game: Game | None = None
        self.no_game = ""
        self.count = 0
        self.unlocked = False
        # Where the overlay the cases work on is now
        self.dps_at = seed.OVERLAYS["dps"][:2]
        self.old_reports = set(self.crash_reports())

    # ─── Looking and touching ───

    def desktop(self, *arguments):
        answer = call(self.helpers / "desktop", *arguments)
        return json.loads(answer) if answer else None

    def windows(self) -> list:
        return self.desktop("windows")["windows"]

    def main_window(self, windows: list) -> dict | None:
        found = [w for w in windows if w["pid"] == self.pid and w["layer"] == 0 and w["frame"]["width"] >= 600]
        return max(found, default=None, key=lambda w: w["on_screen"])

    def dps(self, windows: list | None = None) -> dict:
        found = logic.nearest(logic.overlays_of(windows or self.windows(), self.pid), *self.dps_at)
        if not found:
            raise Failed("the damage overlay has no window")
        return found

    def picture(self, frame: dict) -> logic.Picture:
        file = self.work / "region.png"
        area = ",".join(str(round(frame[key])) for key in ("x", "y", "width", "height"))
        call("screencapture", "-x", "-t", "png", "-R", area, file)
        return logic.Picture(file.read_bytes())

    def crash_reports(self) -> list:
        folders = (Path.home() / "Library/Logs/DiagnosticReports", Path("/Library/Logs/DiagnosticReports"))
        return [path for folder in folders if folder.is_dir() for path in folder.glob("[Bb][Aa][Rr][Aa][Ss]*")]

    def new_crash_reports(self) -> list:
        return [path for path in self.crash_reports() if path not in self.old_reports]

    # ─── BARAS ───

    def launch(self) -> None:
        call(
            "open", "-n", "-a", self.app,
            "--env", f"BARAS_CONFIG_DIR={self.config}", "--env", "DEBUG_LOGGING=1",
            "--stdout", self.work / "stdout.txt", "--stderr", self.work / "stderr.txt",
        )  # fmt: skip
        instance = wait_until(self.instances, 30)
        if not instance:
            raise Failed("BARAS did not start")
        self.pid = instance[0]["pid"]
        self.unlocked = False

    def instances(self) -> list:
        return [app for app in self.desktop("windows")["apps"] if app["bundle"] == self.bundle_id]

    def activate(self) -> None:
        call("open", "-a", self.app)
        if not wait_until(lambda: self.desktop("windows")["active_pid"] == self.pid, 10):
            raise Failed("BARAS did not come to the front when opened")
        time.sleep(1.5)

    def expect_overlays(self, game: Game | None) -> None:
        """All on screen and, with a game, in front of it. Gives them a moment to get there."""
        problems = None

        def in_order() -> bool:
            nonlocal problems
            window = game.window if game else None
            problems = logic.order_problems(self.windows(), self.pid, window, len(seed.OVERLAYS))
            return not problems

        if not wait_until(in_order, 5):
            raise Failed("; ".join(problems))

    def set_unlocked(self, unlocked: bool) -> None:
        """Move mode, by its hotkey. An unlocked overlay fills with sample data, which is how it shows."""
        if self.unlocked == unlocked:
            return
        frame = self.dps()["frame"]
        before = self.picture(frame)
        self.desktop("key", *seed.MOVE_MODE_KEY)
        if not wait_until(lambda: logic.share_changed(before, self.picture(frame)) > 0.01, 5):
            raise Failed("the move mode hotkey changed nothing")
        self.unlocked = unlocked
        time.sleep(0.5)

    # ─── Running cases ───

    def case(self, name: str, body, record: bool = False) -> None:
        """`body(details)` returns what was seen, and may leave figures in `details`."""
        self.count += 1
        stem = f"{self.count:02d}-{re.sub('[^a-z0-9]+', '-', name.lower()).strip('-')}"
        details: dict = {}
        mark = len(self.game.events()) if self.game else 0
        try:
            if self.pid and not is_running(self.pid):
                self.launch()
                time.sleep(10)
            status, seen = logic.PASS, body(details)
        except Failed as problem:
            status, seen = logic.FAIL, str(problem)
        except Exception as problem:  # One broken case must not take the others with it
            status, seen = logic.BLOCKED, str(problem) or type(problem).__name__
        if self.pid and not is_running(self.pid):
            status, seen = logic.FAIL, f"BARAS stopped running. {seen}"
        if record:
            seen = seen if status == logic.PASS else f"{status}: {seen}"
            status = logic.RECORD
        result = {
            "case": name, "status": status, "seen": seen, "details": details, "baras_pid": self.pid,
            "game_window": self.game.window if self.game else None, "overlays": len(seed.OVERLAYS),
            "game_events": self.game.events()[mark:] if self.game else [],
        }  # fmt: skip
        try:
            result |= self.desktop("windows")
            call("screencapture", "-x", "-t", "png", self.results / f"{stem}.png")
        except Blocked as problem:
            result["no_evidence"] = str(problem)
        (self.results / f"{stem}.json").write_text(json.dumps(result, indent=1) + "\n")
        print(f"[{status}] {name}: {seen}", flush=True)

    def with_game(self, mode: str, cases: list) -> None:
        """Cases are (name, body) or (name, body, True) for one that is only recorded."""
        try:
            self.game = Game(self.stand_in, mode, self.work / f"{mode}.jsonl", self.desktop)
        except Blocked as problem:
            self.no_game = str(problem)
        for name, body, *record in cases:
            self.case(f"{mode}: {name}", self.needs_game(body), *record)
        if self.game:
            stop(self.game.pid)
        self.game, self.no_game = None, ""
        time.sleep(2)

    def needs_game(self, body):
        def run(details: dict) -> str:
            if not self.game:
                raise Blocked(self.no_game)
            return body(details)

        return run

    def pack_stand_in(self) -> None:
        """BARAS looks for a program called swtor.exe, as Wine starts it."""
        self.stand_in = self.work / "Stand-in.app"
        program = self.stand_in / "Contents/MacOS/swtor.exe"
        program.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(self.helpers / "standin", program)
        info = {
            "CFBundleIdentifier": "baras.ci.standin", "CFBundleName": "Stand-in", "CFBundlePackageType": "APPL",
            "CFBundleExecutable": program.name, "CFBundleVersion": "1", "NSHighResolutionCapable": True,
        }  # fmt: skip
        (self.stand_in / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        call("codesign", "--force", "--sign", "-", self.stand_in)

    # ─── Cases without a game ───

    def starts(self, details: dict) -> str:
        self.launch()
        began = time.monotonic()
        wait_until(lambda: len(logic.overlays_of(self.windows(), self.pid)) == len(seed.OVERLAYS), 30)
        details["overlays_after_seconds"] = round(time.monotonic() - began, 1)
        self.expect_overlays(None)
        time.sleep(30)
        if not is_running(self.pid):
            raise Failed("it quit within 30 seconds")
        main = self.main_window(self.windows())
        if not main or not main["on_screen"]:
            raise Failed("its main window is not on screen")
        page = self.results / "main-window.png"
        call("screencapture", "-x", "-o", "-t", "png", "-l", main["id"], page)
        details["page_colors"] = logic.Picture(page.read_bytes()).page_colors()
        if details["page_colors"] < 30:
            raise Failed("its page is blank")
        return f"up for 30 s, {len(seed.OVERLAYS)} overlays and the page drawn"

    def closes_and_reopens(self, details: dict) -> str:
        self.activate()
        main = self.main_window(self.windows())
        if not main:
            raise Failed("no main window to close")

        def is_open() -> bool:
            window = self.main_window(self.windows())
            return window is not None and window["on_screen"]

        details["closed_by"] = "Cmd+W"
        self.desktop("key", KEY_W, "cmd")
        if not wait_until(lambda: not is_open(), 4):
            details["closed_by"] = "the red button"
            self.desktop("click", main["frame"]["x"] + 20, main["frame"]["y"] + 14)
            if not wait_until(lambda: not is_open(), 4):
                raise Failed("neither Cmd+W nor the red button closed the main window")
        time.sleep(1)
        if not is_running(self.pid):
            raise Failed("closing the window quit BARAS")
        self.expect_overlays(None)
        call("open", "-a", self.app)
        if not wait_until(is_open, 10):
            raise Failed("opening BARAS again did not bring its window back")
        if len(self.instances()) != 1:
            raise Failed("opening BARAS again started a second one")
        return f"closed with {details['closed_by']}, overlays stayed, open -a brought the window back"

    # ─── Cases over a game ───

    def stays_above(self, details: dict) -> str:
        self.expect_overlays(self.game)
        color = self.picture(EMPTY_SPOT).average()
        # Empty ones out of combat may draw nothing, so only the damage overlay is held to it
        details["share_drawn"] = {
            overlay["id"]: round(logic.share_unlike(self.picture(overlay["frame"]), color), 3)
            for overlay in logic.overlays_of(self.windows(), self.pid)
        }
        share = details["share_drawn"][self.dps()["id"]]
        if share < 0.5:
            raise Failed(f"in front by the window list, yet only {share:.0%} of the damage overlay can be seen")
        return f"all {len(seed.OVERLAYS)} in front, the damage overlay seen on {share:.0%} of its area"

    def has_own_space(self, details: dict) -> str:
        main = self.main_window(self.windows())
        if not main:
            raise Blocked("BARAS's main window is gone, so the Space cannot be told from the desktop")
        if main["on_screen"]:
            raise Blocked("BARAS's main window shares the stand-in's Space")
        return self.stays_above(details)

    def survives_switching(self, details: dict) -> str:
        self.activate()
        try:
            self.expect_overlays(None)
        finally:
            self.game.activate()
        self.expect_overlays(self.game)
        return "on screen while BARAS was active, in front again after the return"

    def lets_clicks_through(self, details: dict) -> str:
        frame = self.dps()["frame"]
        x, y = frame["x"] + frame["width"] / 2, frame["y"] + frame["height"] / 2
        mark = len(self.game.events())
        self.desktop("click", x, y)
        if not wait_until(lambda: self.game.since(mark, "mouseDown"), 3):
            # Is it the overlay, or do clicks not arrive at all?
            self.desktop("click", EMPTY_SPOT["x"], EMPTY_SPOT["y"])
            if not wait_until(lambda: self.game.since(mark, "mouseDown"), 3):
                raise Blocked("no click reaches the stand-in, over an overlay or beside one")
            raise Failed("a locked overlay swallowed the click")
        click = self.game.since(mark, "mouseDown")[0]
        details["click"] = {"sent": [x, y], "received": [click["x"], click["y"]]}
        if max(abs(click["x"] - x), abs(click["y"] - y)) > 2:
            raise Failed(f"the click arrived at {click['x']}, {click['y']} instead of {x}, {y}")
        if self.game.since(mark, "inactive"):
            raise Failed("the click took the focus from the game")
        return "the stand-in got the click on the damage overlay"

    def hotkey_works(self, details: dict) -> str:
        if not self.game.takes_keys():
            raise Blocked("keys do not reach the stand-in")
        self.set_unlocked(True)
        self.set_unlocked(False)
        return f"{seed.MOVE_MODE_HOTKEY} unlocked and locked the overlays with the game active"

    def drags(self, dx: int, dy: int):
        def body(details: dict) -> str:
            self.set_unlocked(True)
            try:
                mark = len(self.game.events())
                window = self.dps()
                old = window["frame"]
                x, y = old["x"] + old["width"] / 2, old["y"] + old["height"] / 2
                details["samples"] = self.desktop("drag", x, y, x + dx, y + dy, window["id"])
                time.sleep(0.5)
                after = self.desktop("windows")
                new = (logic.window_by_id(after["windows"], window["id"]) or window)["frame"]
                self.dps_at = (new["x"], new["y"])
                moved = (new["x"] - old["x"], new["y"] - old["y"])
                details["moved"] = moved
                if after["active_pid"] != self.game.pid or self.game.since(mark, "inactive"):
                    raise Failed("dragging took the focus from the game")
                if self.game.since(mark, "mouseDown"):
                    raise Failed("the click went to the game as well")
                # It snaps to a 10 px grid
                if max(abs(moved[0] - dx), abs(moved[1] - dy)) > 10:
                    raise Failed(f"dragged by {dx}, {dy} but moved by {moved[0]:g}, {moved[1]:g}")
                if not self.game.takes_keys():
                    raise Failed("after the drag the game gets no keys")
                return f"moved by {moved[0]:g}, {moved[1]:g} on the first click, the game kept focus and keys"
            finally:
                self.set_unlocked(False)

        return body

    def resizes(self, details: dict) -> str:
        dx, dy = 90, 70
        self.set_unlocked(True)
        try:
            window = self.dps()
            old = window["frame"]
            x, y = old["x"] + old["width"] - GRIP, old["y"] + old["height"] - GRIP
            samples = self.desktop("drag", x, y, x + dx, y + dy, window["id"])
            time.sleep(0.5)
            new = self.dps()["frame"]
            details |= {"samples": samples, "before": old, "after": new}
            error = logic.resize_error(samples, GRIP)
            if max(abs(new["x"] - old["x"]), abs(new["y"] - old["y"])) > 1:
                raise Failed(f"the top left corner moved to {new['x']:g}, {new['y']:g}")
            # Sizes snap to a 10 px grid as well
            if error > 15:
                raise Failed(f"the corner was up to {error:g} px away from the pointer")
            grown = (new["width"] - old["width"], new["height"] - old["height"])
            if max(abs(grown[0] - dx), abs(grown[1] - dy)) > 15:
                raise Failed(f"the pointer went {dx}, {dy} but the size changed by {grown[0]:g}, {grown[1]:g}")
            return f"grew by {grown[0]:g}, {grown[1]:g}, never more than {error:g} px from the pointer"
        finally:
            self.set_unlocked(False)

    def survives_hiding(self, details: dict) -> str:
        self.activate()
        try:
            self.desktop("key", KEY_H, "cmd")
            if not wait_until(lambda: any(app["hidden"] for app in self.instances()), 5):
                raise Blocked("Cmd+H did not hide BARAS")
            self.expect_overlays(self.game)
            return "BARAS hidden, overlays still in front"
        finally:
            # Opening it also brings it out of hiding
            self.activate()
            self.game.activate()

    def follows_the_log(self, details: dict) -> str:
        frame = self.dps()["frame"]
        before = self.picture(frame)
        time.sleep(1.5)
        if logic.share_changed(before, self.picture(frame)) > 0.002:
            raise Blocked("the overlay changes without any log line")
        self.log.enter_combat()
        began = time.monotonic()

        def has_changed() -> bool:
            self.log.hit(3000)
            return logic.share_changed(before, self.picture(frame)) > 0.02

        changed = wait_until(has_changed, 10)
        details["seconds"] = round(time.monotonic() - began, 1)
        self.log.exit_combat()
        if not changed:
            raise Failed("10 seconds of log lines changed nothing on the damage overlay")
        return f"new lines showed on the damage overlay after {details['seconds']} s"

    def uses_cpu(self, fighting: bool):
        def body(details: dict) -> str:
            if fighting:
                self.log.enter_combat()
            before, began = self.usage(), time.monotonic()
            while time.monotonic() - began < CPU_SECONDS:
                if fighting:
                    self.log.hit(2500)
                time.sleep(0.25)
            elapsed, after = time.monotonic() - began, self.usage()
            if fighting:
                self.log.exit_combat()
            for name, (seconds, memory) in after.items():
                share = (seconds - before.get(name, (0, 0))[0]) / elapsed
                details[name] = {"percent_of_a_core": round(100 * share, 1), "memory_mb": round(memory)}
            return ", ".join(f"{name} {d['percent_of_a_core']}% {d['memory_mb']} MB" for name, d in details.items())

        return body

    def usage(self) -> dict:
        """Processor seconds and resident MB. The runner has no other WebKit app. Names only: a command line may hold
        account details on a player's Mac."""
        used: dict = {}
        for line in call("ps", "-axo", "pid=,time=,rss=,comm=").splitlines():
            pid, clock, memory, program = line.split(None, 3)
            name = Path(program).name
            if int(pid) == self.pid:
                name = "BARAS"
            elif name.startswith("com.apple.WebKit"):
                name = "its page (WebKit)"
            elif name != "WindowServer":
                continue
            seconds, megabytes = used.get(name, (0.0, 0.0))
            used[name] = (seconds + logic.cpu_seconds(clock), megabytes + int(memory) / 1024)
        return used

    def notices_game(self, details: dict) -> str:
        found = wait_until(lambda: "Game process detected" in self.read_log(), 15)
        return "its log says the game was detected" if found else "nothing in its log about a detected game"

    # ─── All of it ───

    def read_log(self) -> str:
        text = ""
        for path in (self.config / "baras.log", self.work / "stderr.txt"):
            if path.exists():
                text += path.read_text(errors="replace")
        return text

    def no_crashes(self, details: dict) -> str:
        details["reports"] = [path.name for path in self.new_crash_reports()]
        crashes = ("panicked", "web page process died")
        panics = [line for line in self.read_log().splitlines() if any(c in line.lower() for c in crashes)]
        details["panics"] = panics[:20]
        if details["reports"] or panics:
            raise Failed(f"{len(details['reports'])} crash reports, {len(panics)} panics in the log")
        return "no crash report, no panic in the log"

    def run(self) -> None:
        environment = {
            "macos": call("sw_vers", "-productVersion").strip(),
            "machine": call("uname", "-m").strip(),
            "cores": int(call("sysctl", "-n", "hw.physicalcpu_max")),
            "baras": self.version,
            "may_send_input": self.desktop("windows")["may_send_input"],
            "display": self.desktop("display"),
        }
        (self.results / "environment.json").write_text(json.dumps(environment, indent=1) + "\n")
        print(json.dumps({**environment, "display": environment["display"]["now"]}), flush=True)
        self.pack_stand_in()

        self.case("starts and stays up", self.starts)
        self.case("window closes and comes back", self.closes_and_reopens)
        self.with_game("level0", [
            ("overlays in front", self.stays_above),
            ("game detected", self.notices_game, True),
            ("switch away and back", self.survives_switching),
            ("locked overlay lets clicks through", self.lets_clicks_through),
            ("move mode hotkey", self.hotkey_works),
            ("drag on the first click", self.drags(130, 90)),
            ("resize by the corner", self.resizes),
            ("Cmd+H in BARAS", self.survives_hiding),
            ("log lines reach an overlay", self.follows_the_log),
            ("CPU at rest", self.uses_cpu(fighting=False), True),
            ("CPU in a fight", self.uses_cpu(fighting=True), True),
        ])  # fmt: skip
        self.with_game("level26", [
            ("overlays in front", self.stays_above),
            ("switch away and back", self.survives_switching),
        ])  # fmt: skip
        self.with_game("space", [
            ("overlays in front", self.has_own_space),
            ("switch away and back", self.survives_switching),
            ("drag on the first click", self.drags(-110, -60)),
        ])  # fmt: skip
        # Last: nothing is known to show over a captured display, and it may leave the desktop in a state
        self.with_game("captured", [("overlays in front", self.stays_above, True)])
        self.case("no crashes", self.no_crashes)

    def finish(self) -> None:
        """Leaves nothing running, and the files that explain a failure beside the results."""
        if self.game:
            stop(self.game.pid)
        if self.pid:
            stop(self.pid)
        kept = self.results / "files"
        kept.mkdir(exist_ok=True)
        sources = [self.config / "baras.log", self.config / "config.toml", self.log.path]
        sources += [*self.work.glob("std*.txt"), *self.work.glob("*.jsonl"), *self.new_crash_reports()]
        for path in sources:
            if path.exists():
                shutil.copy(path, kept)


def judge(files: list) -> int:
    bad = 0
    for file in files:
        case = json.loads(Path(file).read_text())
        problems = logic.order_problems(case["windows"], case["baras_pid"], case["game_window"], case["overlays"])
        print(f"{Path(file).name}: {'; '.join(problems) or 'every overlay on screen and in front'}")
        bad += bool(problems)
    return 1 if bad else 0


def write_summary(folder: Path) -> int:
    if not (folder / "environment.json").exists():
        print("The check ended before its first case; its log says why.")
        return 1
    environment = json.loads((folder / "environment.json").read_text())
    results = logic.read_results(folder)
    print(logic.summary(f"macOS {environment['macos']}, BARAS {environment['baras']}", results))
    return 1 if logic.is_red(results) else 0


def main(arguments: list) -> int:
    match arguments:
        case ["run", app, helpers, results]:
            check = Check(Path(app), Path(helpers), Path(results))
            try:
                check.run()
            finally:
                check.finish()
            return 1 if logic.is_red(logic.read_results(check.results)) else 0
        case ["judge", *files] if files:
            return judge(files)
        case ["summary", folder]:
            return write_summary(Path(folder))
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
