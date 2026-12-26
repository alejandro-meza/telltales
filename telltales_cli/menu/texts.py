"""Texts of the menu in English and Spanish, and the language setting.

Only the menu is translated. Section names, option values and everything the
subcommands print stay in English: people type them and scripts read them.
"""

from __future__ import annotations

import json
import os
import tempfile
from functools import cache
from importlib.resources import files
from pathlib import Path

LANGUAGES = {"en": "English", "es": "Español"}
VARIABLE = "TELLTALES_LANG"


@cache
def spanish() -> dict[str, str]:
    """English text to Spanish, shared with the Rust menu."""
    table = files("telltales_cli") / "locales" / "es.json"
    return json.loads(table.read_text(encoding="utf-8"))


def translate(language: str, text: str, *values: object) -> str:
    """`text` in `language`. `{0}`, `{1}` stand for `values`."""
    if language == "es":
        text = spanish().get(text, text)
    for index, value in enumerate(values):
        text = text.replace(f"{{{index}}}", str(value))
    return text


def override() -> str | None:
    """`$TELLTALES_LANG`, when it names a known language."""
    code = os.environ.get(VARIABLE)
    return code if code in LANGUAGES else None


def settings_path() -> Path:
    base = Path(os.environ.get("XDG_CONFIG_HOME") or "")
    return (base if base.is_absolute() else Path.home() / ".config") / "telltales" / "config.json"


def current() -> str:
    code = override()
    if code is None:
        try:
            code = json.loads(settings_path().read_text(encoding="utf-8")).get("language")
        except (OSError, ValueError, AttributeError):
            code = None
    return code if code in LANGUAGES else "en"


def save(code: str) -> None:
    """Keep every other key, and refuse to replace a file we cannot read."""
    path = settings_path()
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        text = ""
    try:
        settings = json.loads(text) if text.strip() else {}
    except ValueError as exc:
        raise ValueError(f"{path}: {exc}") from exc
    if not isinstance(settings, dict):
        raise ValueError(f"{path} is not a JSON object")
    settings["language"] = code
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=".telltales-")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            stream.write(json.dumps(settings, indent=2, ensure_ascii=False) + "\n")
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise
