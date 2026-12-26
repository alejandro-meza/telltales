"""The terminal side of the menu: fitting the rows, colours and keys."""

from __future__ import annotations

import os
import unicodedata

from prompt_toolkit.application import Application, get_app
from prompt_toolkit.key_binding import KeyBindings
from prompt_toolkit.layout import Layout, Window
from prompt_toolkit.layout.controls import FormattedTextControl
from prompt_toolkit.output import ColorDepth
from rich.cells import cell_len

from .state import Menu
from .view import STYLES, Row, cells, draw

KEYS = ("up", "down", "left", "right", "home", "end", "tab", "enter", "space", "escape", "c-c")
LETTERS = "hjklLq"
_ASCII = str.maketrans(
    {
        **dict.fromkeys("─╌·", "-"),
        **dict.fromkeys("━█▀▄", "#"),
        **dict.fromkeys("❯→", ">"),
        **dict.fromkeys("✗▲", "!"),
        "●": "*",
        "○": "o",
        "✓": "x",
        "…": "~",
        "↑": "^",
        "↓": "v",
        "←": "<",
    }
)


def fit(rows: list[Row], focus: int, height: int) -> list[Row]:
    """Make the rows fit: first drop the blank ones, then keep the part around the
    focus. The last row, with the keys, always stays."""
    rows = list(rows)
    while len(rows) > height and [] in rows:
        blank = max(i for i, row in enumerate(rows) if not row)
        del rows[blank]
        focus -= blank < focus
    if len(rows) > height:
        *rows, keys = rows
        room = max(height - 1, 1)
        top = min(max(focus - room // 2, 0), len(rows) - room)
        rows = [*rows[top : top + room], keys]
    return rows


def clip(row: Row, width: int) -> Row:
    if cells(row) <= width:
        return row
    out, room = [], width - 1
    for style, text in row:
        end = 0
        while end < len(text) and cell_len(text[end]) <= room:
            room -= cell_len(text[end])
            end += 1
        if end < len(text):
            out.append((style, text[:end] + "…"))
            break
        out.append((style, text))
    return out


def to_ascii(text: str) -> str:
    text = unicodedata.normalize("NFD", text.translate(_ASCII))
    return "".join(c if c.isascii() else " " for c in text if not unicodedata.combining(c))


def ascii_only() -> bool:
    if os.environ.get("TERM") == "linux":
        return True
    names = ("LC_ALL", "LC_CTYPE", "LANG")
    locale = next((os.environ[name] for name in names if os.environ.get(name)), "utf-8")
    return "utf-8" not in locale.lower() and "utf8" not in locale.lower()


def application(menu: Menu, **options) -> Application:
    plain = ascii_only()

    def text() -> Row:
        size = get_app().output.get_size()
        rows, focus = draw(menu, size.columns)
        out: Row = []
        for index, row in enumerate(fit(rows, focus, size.rows)):
            out += [("", "\n")] * (index > 0)
            # The last column stays free: some terminals wrap as soon as it is written.
            for style, words in clip(row, size.columns - 1):
                out.append((STYLES.get(style, style), to_ascii(words) if plain else words))
        return out

    keys = KeyBindings()

    def bind(key: str) -> None:
        @keys.add(key, eager=key == "escape")
        def _(event) -> None:
            menu.press(key)
            if menu.done:
                event.app.exit()

    for key in (*KEYS, *LETTERS):
        bind(key)

    window = Window(FormattedTextControl(text, show_cursor=False), always_hide_cursor=True)
    # None lets prompt_toolkit pick what the terminal supports.
    depth = ColorDepth.DEPTH_1_BIT if "NO_COLOR" in os.environ else None
    if depth is None and os.environ.get("COLORTERM") in ("truecolor", "24bit"):
        depth = ColorDepth.TRUE_COLOR
    app: Application = Application(
        Layout(window), key_bindings=keys, full_screen=True, color_depth=depth, **options
    )
    app.ttimeoutlen = app.timeoutlen = 0.05
    return app
