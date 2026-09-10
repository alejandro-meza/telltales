"""Registering Telltales' native preset in Codex CLI's ``config.toml``.

Codex does not run an external status-line renderer.  Its TUI accepts an
ordered list of built-in item identifiers instead, so this backend owns one
small TOML value: ``tui.status_line``.  Everything around it is round-tripped
with tomlkit, and the same safety rules as the Claude backend apply:

- no write without an explicit ``--write`` at the command boundary;
- no replacement of a list we do not recognise without ``--force``;
- no removal of a list that is not exactly one of our presets;
- atomic replacement, preserving the existing file mode.
"""

from __future__ import annotations

import os
import tempfile
from collections.abc import MutableMapping, Sequence
from pathlib import Path

import tomlkit

PROJECT_CONFIG_REL = Path(".codex") / "config.toml"
TUI_KEY = "tui"
STATUS_LINE_KEY = "status_line"

# Closest native counterpart to Telltales' Claude line, in the same reading
# order: identity, model, context and account windows.  These identifiers were
# checked against Codex CLI 0.153.4; unknown identifiers are intentionally not
# included because Codex warns and drops them at startup.
NATIVE_ITEMS = (
    "hostname",
    "current-dir",
    "model-with-reasoning",
    "context-used",
    "five-hour-limit",
    "weekly-limit",
)

# Keep old presets here if a later release changes NATIVE_ITEMS.  That lets an
# upgrade replace its own previous value while still refusing a user's list.
MANAGED_PRESETS = (NATIVE_ITEMS,)


def home_config() -> Path:
    return Path.home() / ".codex" / "config.toml"


def config_path(project_dir: str | None = None) -> Path:
    return Path(project_dir) / PROJECT_CONFIG_REL if project_dir else home_config()


def read_config(path: Path):
    """Return a TOML document, or a blank one when the file is absent/empty."""
    if not path.exists():
        return tomlkit.document()
    text = path.read_text(encoding="utf-8")
    if not text.strip():
        return tomlkit.document()
    return tomlkit.parse(text)


def current_items(doc) -> tuple[str, ...] | None:
    tui = doc.get(TUI_KEY)
    if not isinstance(tui, MutableMapping) or STATUS_LINE_KEY not in tui:
        return None
    value = tui[STATUS_LINE_KEY]
    if (
        not isinstance(value, Sequence)
        or isinstance(value, (str, bytes))
        or not all(isinstance(item, str) for item in value)
    ):
        raise ValueError("tui.status_line is not an array of strings")
    return tuple(value)


def is_ours(items: object) -> bool:
    return isinstance(items, tuple) and items in MANAGED_PRESETS


def _set_items(doc, items: tuple[str, ...]) -> None:
    tui = doc.get(TUI_KEY)
    if not isinstance(tui, MutableMapping):
        if tui is not None:
            raise ValueError("tui is not a TOML table")
        tui = tomlkit.table()
        doc[TUI_KEY] = tui
    tui[STATUS_LINE_KEY] = list(items)


def plan_install(path: Path) -> tuple[str, object]:
    """``(outcome, document)`` without touching disk.

    Outcomes are ``already``, ``install``, ``update`` and ``foreign``.
    """
    doc = read_config(path)
    current = current_items(doc)
    if current == NATIVE_ITEMS:
        return "already", doc
    if current is not None and not is_ours(current):
        return "foreign", doc
    _set_items(doc, NATIVE_ITEMS)
    return ("update" if current is not None else "install"), doc


def force_install(path: Path):
    doc = read_config(path)
    _set_items(doc, NATIVE_ITEMS)
    return doc


def plan_uninstall(path: Path) -> tuple[str, object]:
    """``(outcome, document)``; outcomes: absent, remove, foreign."""
    doc = read_config(path)
    current = current_items(doc)
    if current is None:
        return "absent", doc
    if not is_ours(current):
        return "foreign", doc

    tui = doc[TUI_KEY]
    del tui[STATUS_LINE_KEY]
    if not tui:
        del doc[TUI_KEY]
    return "remove", doc


def write_atomic(path: Path, doc) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    mode = path.stat().st_mode & 0o777 if path.exists() else 0o600
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=".telltales-", suffix=".toml")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            stream.write(tomlkit.dumps(doc))
            stream.flush()
            os.fsync(stream.fileno())
        os.chmod(tmp, mode)
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise

    dir_fd = os.open(str(path.parent), os.O_RDONLY)
    try:
        os.fsync(dir_fd)
    finally:
        os.close(dir_fd)


def registered(path: Path) -> bool:
    try:
        return is_ours(current_items(read_config(path)))
    except (OSError, ValueError, tomlkit.exceptions.ParseError):
        return False
