"""The numbered menu, for `tell` with no subcommand and no full-screen terminal.

A pipe, an agent, `--plain` or a very small window get this one. The full-screen
menu is in `telltales_cli.menu`.
"""

from __future__ import annotations

import contextlib
from pathlib import Path

import typer

import telltales

from . import _ui, config
from . import menu as full_screen

#: The same middle dot the statusline draws between sections and `status` puts in front
#: of a layer that is not on disk — a marker the reader has already seen,
#: rather than punctuation asking a second question.
QMARK = "·"

ACTIONS = [
    ("status", "Status — what is on, and which layer decided it"),
    ("sections", "Sections — turn them on and off"),
    ("options", "Options — the layout, and which path the prompt draws"),
    ("install", "Install — register with Claude Code or Codex"),
    ("uninstall", "Uninstall — remove the registration"),
    ("quit", "Quit"),
]


def _choose(prompt: str, options: list[tuple[str, str]]) -> str | None:
    """A numbered prompt. `None` when the answer is not one of the options."""
    _ui.console.print(f"{QMARK} {prompt}")
    for i, (_, label) in enumerate(options, 1):
        _ui.console.print(f"  {i}. {label}")
    try:
        raw = input("> ").strip()
    except (EOFError, KeyboardInterrupt):
        return None
    if not raw.isdigit() or not 1 <= int(raw) <= len(options):
        return None
    return options[int(raw) - 1][0]


def _sections_menu(project: str) -> None:
    resolved = config.provenance(project)
    options = [
        (
            name,
            f"{'on ' if value else 'off'}  {name:12s} ({config.LAYER_LABELS.get(source, source)})",
        )
        for name in config.installed_sections(project)
        for value, source in [resolved[name]]
    ]
    options.append(("__back", "← back"))
    choice = _choose("Toggle which section?", options)
    if choice in (None, "__back"):
        return

    scope = _choose(
        f"Where should {choice} be written?",
        [
            ("project", f"this project ({project})"),
            ("home", "global (~/.claude)"),
            ("__back", "← back"),
        ],
    )
    if scope in (None, "__back"):
        return

    value = not resolved[choice][0]
    owner = project if scope == "project" else None
    path = config.target_path(scope, owner)
    try:
        changed, _ = config.set_section(path, choice, value, owner)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        return
    word = "on" if value else "off"
    _ui.ok(f"{choice} → {word}  ({path})") if changed else _ui.say(
        f"{choice} already {word}", "dim"
    )


def _options_menu(project: str) -> None:
    """The same three steps as `_sections_menu`, over a value instead of a flag."""
    resolved = config.option_provenance(project)
    choices = [
        (name, f"{value:8s} {name:8s} ({config.LAYER_LABELS.get(source, source)})")
        for name, (value, source) in resolved.items()
    ]
    choices.append(("__back", "← back"))
    key = _choose("Which option?", choices)
    if key in (None, "__back"):
        return

    value = _choose(
        f"Set {key} to?",
        [(v, v) for v in config.OPTIONS[key]] + [("__back", "← back")],
    )
    if value in (None, "__back"):
        return

    scope = _choose(
        f"Where should {key} be written?",
        [
            ("project", f"this project ({project})"),
            ("home", "global (~/.claude)"),
            ("__back", "← back"),
        ],
    )
    if scope in (None, "__back"):
        return

    owner = project if scope == "project" else None
    path = config.target_path(scope, owner)
    try:
        changed, _ = config.set_option(path, key, value, owner)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        return
    _ui.ok(f"{key} → {value}  ({path})") if changed else _ui.say(f"{key} already {value}", "dim")


def menu(plain: bool = False) -> int:
    _ui.PLAIN = plain
    project = str(Path.cwd())
    if full_screen.available():
        return full_screen.run(project)
    _ui.console.print(f"telltales {telltales.__version__}")

    while True:
        choice = _choose("What do you want to do?", ACTIONS)
        if choice in (None, "quit"):
            return 0

        if choice == "status":
            from .cli import status

            # `status` reports through its exit code; in the menu we only
            # want its output. `typer.Exit` derives from RuntimeError, not
            # SystemExit — suppressing only the latter let the exit escape the
            # loop, and click ended the session right after the first status.
            with contextlib.suppress(typer.Exit, SystemExit):
                status(json=False, project_path=project, backend="claude")
        elif choice == "sections":
            _sections_menu(project)
        elif choice == "options":
            _options_menu(project)
        elif choice in ("install", "uninstall"):
            _ui.say(
                f"Run `tell {choice} --write` for Claude Code, or add "
                "`--backend codex-native` for Codex — writing configuration is "
                "deliberately not a menu action.",
                "dim",
            )
        _ui.console.print()
