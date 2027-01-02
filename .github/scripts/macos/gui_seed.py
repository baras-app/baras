"""What gui_check.py gives BARAS to start with: a config with a few overlays on, and a made-up combat log."""

from datetime import datetime
from pathlib import Path

# Overlay windows by config key: x, y, width, height. They fit a 1024x768 display, keep clear of each other while "dps"
# is dragged about, and sit on BARAS's 10 px grid, as dragging snaps to it
OVERLAYS = {
    "dps": (40, 80, 280, 240),
    "hps": (620, 430, 280, 240),
    "personal": (760, 80, 200, 170),
    "combat_time": (760, 290, 160, 80),
}

# Move mode has no switch outside the page but its hotkey. Key code 46 is M on a US keyboard
MOVE_MODE_HOTKEY = "Command+Control+Alt+M"
MOVE_MODE_KEY = ("46", "cmd,ctrl,alt")

PLAYER = "@Testa Runner#689000000000001|(1.00,2.00,3.00,4.00)|(400000/400000)"
TARGET = "Practice Target {{1}}:222000000001|(5.00,2.00,3.00,4.00)|({health}/9000000)"
EVENT = "Event {836045448945472}"


def write_config(folder: Path, log_folder: Path) -> None:
    folder.mkdir(parents=True, exist_ok=True)
    lines = [
        f'log_directory = "{log_folder}"',
        "auto_scan_history = false",
        # Closing the window keeps BARAS running
        "minimize_to_tray = true",
        "",
        "[hotkeys]",
        f'toggle_move_mode = "{MOVE_MODE_HOTKEY}"',
        "",
        "[overlay_behavior]",
        "overlays_visible = true",
        "",
        "[overlay_settings.enabled]",
        *(f"{key} = true" for key in OVERLAYS),
    ]
    for key, (x, y, width, height) in OVERLAYS.items():
        lines += ["", f"[overlay_settings.positions.{key}]", f"x = {x}", f"y = {y}"]
        lines += [f"width = {width}", f"height = {height}"]
    (folder / "config.toml").write_text("\n".join(lines) + "\n")


class CombatLog:
    """Writes lines as the game does: stamped with the time of day, Windows-1252, CRLF."""

    def __init__(self, folder: Path) -> None:
        folder.mkdir(parents=True, exist_ok=True)
        self.path = folder / datetime.now().strftime("combat_%Y-%m-%d_%H_%M_%S_%f.txt")
        self.health = 9_000_000
        self.write(
            f"[{PLAYER}] [] [] [AreaEntered {{836045448953664}}: Practice Range {{1}}] (he3000) <v7.0.0b>",
            f"[{PLAYER}] [] [] [DisciplineChanged {{836045448953665}}: Assassin {{16141163438392504574}}"
            "/Darkness {2031339142381582}]",
        )

    def write(self, *lines: str) -> None:
        stamp = datetime.now().strftime("%H:%M:%S.%f")[:-3]
        with self.path.open("ab") as file:
            file.write("".join(f"[{stamp}] {line}\r\n" for line in lines).encode("cp1252"))

    def enter_combat(self) -> None:
        self.write(f"[{PLAYER}] [] [] [{EVENT}: EnterCombat {{836045448945489}}] ()")

    def exit_combat(self) -> None:
        self.write(f"[{PLAYER}] [] [] [{EVENT}: ExitCombat {{836045448945490}}] ()")

    def hit(self, amount: int) -> None:
        """One hit on the target and one heal on the player."""
        self.health = max(self.health - amount, 1)
        target = TARGET.format(health=self.health)
        self.write(
            f"[{PLAYER}] [{target}] [Slash {{812105301229568}}] [ApplyEffect {{836045448945477}}: Damage "
            f"{{836045448945501}}] ({amount} energy {{836045448940874}}) <{amount}>",
            f"[{PLAYER}] [=] [Dark Heal {{808252715565056}}] [ApplyEffect {{836045448945477}}: Heal "
            f"{{836045448945500}}] ({amount // 4}) <{amount // 8}>",
        )
