"""What the menu knows and what each key does. Nothing here draws."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

import tomlkit.exceptions

import telltales
from telltales_cli import codex_settings, config, settings

from . import texts

#: In the order the page shows them.
BACKENDS = ("claude", "codex-native")

#: Two columns of sections by topic.
GROUPS = (
    (
        ("Identity", ("prompt", "model")),
        ("Session", ("context", "rate_limits")),
        ("Project", ("handoff", "skills")),
        ("Time", ("duration",)),
    ),
    (("Plugins", ("codex", "kimi", "kilo", "api", "cline", "lumo", "pi", "agy", "jev")),),
)


@dataclass(frozen=True)
class Plan:
    """What a tool's settings say about us, before anything changes."""

    path: Path
    #: `no`, `yes`, `outdated`, `foreign` or `error`.
    state: str
    adds: str = ""
    #: What another tool put there, or why the file cannot be read.
    detail: str = ""

    @property
    def registered(self) -> bool:
        return self.state in ("yes", "outdated")


_STATES = {"already": "yes", "install": "no", "update": "outdated", "foreign": "foreign"}
_ERRORS = (OSError, ValueError, tomlkit.exceptions.ParseError)


def _tool(backend: str):
    if backend == "claude":
        return settings, settings.settings_path()
    return codex_settings, codex_settings.config_path()


def inspect(backend: str) -> Plan:
    module, path = _tool(backend)
    claude = backend == "claude"
    adds = settings.command_for() if claude else ", ".join(codex_settings.NATIVE_ITEMS)
    try:
        outcome, _ = module.plan_install(path)
        detail = ""
        if outcome == "foreign" and claude:
            entry = settings.read_settings(path)[settings.STATUSLINE_KEY]
            detail = str(entry.get("command", entry) if isinstance(entry, dict) else entry)
        elif outcome == "foreign":
            items = codex_settings.current_items(codex_settings.read_config(path))
            detail = ", ".join(map(str, items or ()))
    except _ERRORS as exc:
        return Plan(path, "error", detail=f"{path}: {exc}")
    return Plan(path, _STATES[outcome], adds, detail)


def short(path: object) -> str:
    return telltales.abbreviate_home(str(path))


def one_line(text: str) -> str:
    """Errors can quote a file. Keep them on one row, free of control characters."""
    return " ".join("".join(c if c.isprintable() else " " for c in text).split())


class Menu:
    def __init__(self, project: str) -> None:
        self.project = project
        self.backend = "claude"
        self.language = texts.current()
        self.scope = "project"
        self.pending: dict[str, bool | str] = {}
        #: `(style, text)` rows of news.
        self.notice: list[tuple[str, str]] = []
        #: Told again in the normal screen when the menu closes.
        self.written: list[str] = []
        self.done = False
        #: The sections of tools that are installed. The rest stay out of the menu.
        self.shown = config.installed_sections(project)
        self.home_focus: str | None = None
        self.back_to = "home"
        self.go("home")

    def t(self, text: str, *values: object) -> str:
        return texts.translate(self.language, text, *values)

    # ── what is on disk ──────────────────────────────────────────────────

    def settings(self, draft: bool = True) -> dict[str, tuple[bool | str, str]]:
        """`{name: (value, layer)}`, by default as if the changes were saved."""
        changes = (self.scope, self.pending) if draft and self.pending else None
        return {
            **config.provenance(self.project, changes),
            **config.option_provenance(self.project, changes),
        }

    def config_path(self) -> Path:
        return config.target_path(self.scope, self.project)

    def wanted(self, key: str, resolved: dict) -> bool | str:
        """What the person asked for, even if another file wins in the end."""
        return self.pending.get(key, resolved[key][0])

    def change(self, key: str, value: bool | str) -> None:
        self.notice = []
        self.pending.pop(key, None)
        if value != self.settings(draft=False)[key][0]:
            self.pending[key] = value

    def save(self) -> None:
        if not self.pending:
            self.notice = [("muted", self.t("Nothing to save."))]
            return
        path = self.config_path()
        try:
            changed, _ = config.set_many(
                path, self.pending, self.project if self.scope == "project" else None
            )
        except (OSError, ValueError) as exc:
            self.notice = [
                ("error", f"✗ {one_line(str(exc))}"),
                ("text", self.t("Nothing was saved. Your changes are still here.")),
            ]
            return
        if changed:
            text = "Saved 1 change to {0}" if changed == 1 else "Saved {1} changes to {0}"
            done = self.t(text, short(path), changed)
            self.written.append(done)
            self.notice = [("on", f"✓ {done}")]
        else:
            self.notice = [("muted", self.t("Nothing to save."))]
        pending, self.pending = self.pending, {}
        resolved = self.settings()
        for key, value in pending.items():
            actual, layer = resolved[key]
            if actual != value:
                word = self.t("on" if actual else "off") if isinstance(actual, bool) else actual
                winner = config.LAYER_LABELS.get(layer, layer)
                text = self.t("{0} is still {1}: {2} wins over this file", key, word, winner)
                self.notice.append(("warn", f"! {text}"))

    # ── moving around ────────────────────────────────────────────────────

    def groups(self) -> list[list[tuple[str, list[str]]]]:
        """`GROUPS` without the sections, or the titles, that have nothing installed."""
        columns = []
        for column in GROUPS:
            groups = [(title, [n for n in names if n in self.shown]) for title, names in column]
            columns.append([(title, names) for title, names in groups if names])
        return columns

    def columns(self) -> list[list[str]]:
        return [[name for _, names in column for name in names] for column in self.groups()]

    def go(self, page: str) -> None:
        self.page = page
        if page in ("home", "files", "install", "uninstall"):
            self.plan = inspect(self.backend)
        items = self.items()
        self.focus = items[0]
        if page == "home":
            first = "sections" if self.plan.registered else "install"
            self.focus = next((k for k in (self.home_focus, first) if k in items), items[0])
        elif page == "tool":
            self.focus = self.backend

    def items(self) -> list[str]:
        if self.page == "home":
            items = [] if self.plan.state == "yes" else ["install"]
            if self.backend == "claude":
                items += ["sections", "options"]
            items += ["files", "tool", "language"]
            if self.plan.registered:
                items.append("uninstall")
            return [*items, "quit"]
        if self.page == "sections":
            left, right = self.columns()
            return left + right
        if self.page == "install" and self.plan.state in ("foreign", "error"):
            return ["back"]
        return {
            "options": list(config.OPTIONS),
            "tool": list(BACKENDS),
            "install": ["apply", "cancel"],
            "uninstall": ["cancel", "apply"],
            "discard": ["keep", "drop"],
        }.get(self.page, ["back"])

    def step(self, by: int) -> None:
        items = self.items()
        self.focus = items[(items.index(self.focus) + by) % len(items)]

    def side(self, by: int) -> None:
        if self.page == "options":
            values = config.OPTIONS[self.focus]
            current = values.index(self.wanted(self.focus, self.settings()))
            self.change(self.focus, values[(current + by) % len(values)])
        elif self.page == "sections":
            columns = self.columns()
            here = 0 if self.focus in columns[0] else 1
            if other := columns[1 - here]:
                self.focus = other[min(columns[here].index(self.focus), len(other) - 1)]

    # ── keys ─────────────────────────────────────────────────────────────

    def press(self, key: str) -> None:
        if key == "c-c":
            self.done = True
        elif key in ("up", "k"):
            self.step(-1)
        elif key in ("down", "j"):
            self.step(1)
        elif key in ("left", "h"):
            self.side(-1)
        elif key in ("l", "L") and self.page == "home":
            self.switch_language()
        elif key in ("right", "l"):
            self.side(1)
        elif key == "home":
            self.focus = self.items()[0]
        elif key == "end":
            self.focus = self.items()[-1]
        elif key == "tab" and self.page in ("sections", "options"):
            self.scope = "home" if self.scope == "project" else "project"
            self.notice = []
        elif key == "space" and self.page == "sections":
            self.change(self.focus, not self.wanted(self.focus, self.settings()))
        elif key == "space" and self.page == "options":
            self.side(1)
        elif key in ("enter", "space"):
            self.enter()
        elif key in ("escape", "q"):
            self.back()

    def enter(self) -> None:
        page, focus = self.page, self.focus
        if page == "home":
            self.home_focus, self.notice = focus, []
            if focus == "quit":
                self.done = True
            elif focus == "language":
                self.switch_language()
            else:
                self.go(focus)
        elif page in ("sections", "options"):
            self.save()
        elif page == "tool":
            self.backend, self.home_focus = focus, None
            self.go("home")
        elif page in ("install", "uninstall") and focus == "apply":
            self.register(page == "install")
        elif page == "discard" and focus == "keep":
            self.go(self.back_to)
        else:
            self.pending = {}
            self.go("home")

    def back(self) -> None:
        if self.page == "home":
            self.done = True
        elif self.page == "discard":
            self.go(self.back_to)
        elif self.pending:
            self.back_to = self.page
            self.go("discard")
        else:
            self.notice = []
            self.go("home")

    def switch_language(self) -> None:
        self.language = self.other_language()
        self.notice = []
        # With TELLTALES_LANG set the choice lasts until the menu closes.
        if texts.override() is None:
            try:
                texts.save(self.language)
            except (OSError, ValueError) as exc:
                self.notice = [("warn", f"! {one_line(str(exc))}")]

    def other_language(self) -> str:
        return "en" if self.language == "es" else "es"

    def register(self, install: bool) -> None:
        module, path = _tool(self.backend)
        try:
            outcome, doc = (module.plan_install if install else module.plan_uninstall)(path)
            # Someone may have changed the file since the plan was drawn.
            if outcome in ("install", "update", "remove"):
                module.write_atomic(path, doc)
        except _ERRORS as exc:
            self.go("install" if install else "uninstall")
            self.notice = [("error", f"✗ {one_line(f'{path}: {exc}')}")]
            return
        if outcome == "foreign":
            self.go("install")
            return
        done = self.t("Registered in {0}" if install else "Removed from {0}", short(path))
        self.written.append(done)
        self.notice = [("on", f"✓ {done}")]
        self.home_focus = None
        self.go("home")
