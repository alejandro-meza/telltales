"""Console, colours and the one table the CLI draws.

The palette is telltales' own: `docs/colors.md` is the contract the statusline
renders against, and the CLI reuses it so a section described here looks like
the section on the line.
"""

from __future__ import annotations

import os

from rich.console import Console
from rich.table import Table
from rich.text import Text

import telltales

# soft_wrap: Rich must not hard-wrap our output. Paths and section lists are
# long, and a newline inserted mid-path is both ugly and unpasteable.
telltales.utf8_stdout()
console = Console(highlight=False, soft_wrap=True)

#: Set by the root callback. `--plain` drops colour and the interactive menu,
#: for agents and for terminals that mangle either.
PLAIN = False


def plain() -> bool:
    return PLAIN or os.environ.get("NO_COLOR") is not None


def say(message: str, style: str = "") -> None:
    # Messages quote paths and values from the project.
    message = "\n".join(map(telltales.one_line, message.split("\n")))
    console.print(Text(message, style="" if plain() else style))


def ok(message: str) -> None:
    say(f"✓ {message}", "green")


def warn(message: str) -> None:
    say(f"! {message}", "yellow")


def fail(message: str) -> None:
    say(f"✗ {message}", "red")


def table(*columns: str) -> Table:
    t = Table(box=None, pad_edge=False, show_edge=False)
    for column in columns:
        t.add_column(column, style="" if plain() else "dim")
    return t
