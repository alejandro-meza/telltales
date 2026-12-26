"""The full-screen menu. The Rust executable has the same one, with more tools."""

from __future__ import annotations

import os
import shutil
import sys

from telltales_cli import _ui

#: Below this the numbered menu is easier to use.
MIN_WIDTH = 50
MIN_HEIGHT = 12


def available() -> bool:
    """`NO_COLOR` alone keeps this menu. `--plain` does not."""
    if _ui.PLAIN or os.environ.get("TERM") == "dumb":
        return False
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        return False
    columns, rows = shutil.get_terminal_size()
    return columns >= MIN_WIDTH and rows >= MIN_HEIGHT


def run(project: str) -> int:
    from . import screen
    from .state import Menu

    menu = Menu(project)
    screen.application(menu).run()
    for line in menu.written:
        _ui.ok(line)
    return 0
