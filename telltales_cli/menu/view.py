"""Draws each page as rows of `(style, text)`. No terminal access, so tests can read it."""

from __future__ import annotations

from rich.cells import cell_len
from rich.console import Console

import telltales
from telltales_cli import config, logo

from .state import BACKENDS, Menu, inspect, one_line, short

Row = list[tuple[str, str]]

#: Close to the logo's three colours, and readable on light and dark backgrounds.
STYLES = {
    "text": "",
    "strong": "bold",
    "focus": "bold fg:#6d66f0",
    "on": "fg:#0d9488",
    "on strong": "bold fg:#0d9488",
    "warn": "fg:#b7791f",
    "warn strong": "bold fg:#b7791f",
    "error": "fg:#e5484d",
    "error strong": "bold fg:#e5484d",
    "muted": "fg:#7a828e",
}

#: (name of the tool, short name, what it offers)
TOOLS = {
    "claude": ("Claude Code", "Status line", "Bars, plugins and skills"),
    "codex-native": (
        "Codex CLI · built-in items",
        "Built-in items",
        "Fixed preset, nothing to configure",
    ),
}
ABOUT = {
    "prompt": "user@host and the project path",
    "model": "the active model",
    "context": "how full the context window is",
    "rate_limits": "5-hour and weekly quota, on Pro and Max plans",
    "handoff": "whether the saved session state is still fresh",
    "skills": "skills available: global, local and from plugins",
    "duration": "how long the session has been open",
    "jev": "whether Jev can be asked, and its last decision",
}
JOB = "what the last delegated job did"
EFFECTS = {
    "auto": "Use as many rows as the terminal needs.",
    "single": "Keep everything on one row.",
    "project": "Keep the project root as you move between folders.",
    "cwd": "Follow the current folder.",
    "hide": "Leave out plugins that are disabled in this project.",
    "grey": "Show them in grey.",
}
LAYERS = {"sibling": "executable", "home": "global", "project": "project", "default": "default"}
HALF = 39


def cells(row: Row) -> int:
    return sum(cell_len(text) for _, text in row)


def pad(text: str, width: int) -> str:
    return text + " " * max(0, width - cell_len(text))


# ── preview ──────────────────────────────────────────────────────────────────

SAMPLE = {
    "model": {"display_name": "Opus 5"},
    "context_window": {"used_percentage": 17, "current_usage": {"input_tokens": 165_000}},
    "rate_limits": {"five_hour": {"used_percentage": 18}, "seven_day": {"used_percentage": 45}},
}
_REAL = {
    "model": telltales.render_model,
    "context": telltales.render_context,
    "rate_limits": telltales.render_rate_limits,
}
_LOOKS = {"codex": "cyan", "handoff": "cyan", "kimi": "bold yellow"}


def _sample_section(name: str, cfg: dict, focus: str) -> telltales.Segment | None:
    if name in _REAL:
        return _REAL[name](SAMPLE, cfg)
    part = telltales.Segment()
    if name == "prompt":
        part.append("dev@laptop", style="bold green").append(":")
        cwd = cfg["path"] == "cwd"
        return part.append("~/work/api/src" if cwd else "~/work/api", style="bold blue")
    if name == "skills":
        part.append("skills:G0 ", style="dim").append("L2", style="cyan")
        return part.append(" ", style="dim").append("+6", style="cyan")
    if name == "duration":
        return part.append("⏱ ", style="dim").append("8m", style="magenta")
    # The focused section shows even if the invented project has nothing to say about it.
    style = _LOOKS.get(name) or ("white" if name == focus else None)
    if style is None and cfg["disabled"] == "grey":
        style = "bright_black"
    return part.append(name, style=style) if style else None


def sample(resolved: dict, shown: list[str], width: int, focus: str) -> list[Row]:
    """The line with invented data, laid out by the status line's own functions."""
    cfg = {name: value for name, (value, _) in resolved.items()}

    def blocks(bar: int) -> list[telltales.Segment]:
        drawn = []
        for _, names in telltales.BLOCKS:
            wanted = [n for n in names if cfg[n] and n in shown]
            parts = [_sample_section(n, {**cfg, "_bar_width": bar}, focus) for n in wanted]
            drawn.append(telltales.join([part for part in parts if part is not None]))
        return [block for block in drawn if len(block)]

    full = blocks(telltales.BAR_WIDTH)
    if cfg["layout"] == telltales.LAYOUT_SINGLE:
        rows = [telltales.join(full)]
    else:
        rows = telltales.pack(full, width)
        spare = [(row.cell_len - width, telltales.bars_in(row)) for row in rows]
        cut = max([-(-over // bars) for over, bars in spare if over > 0 and bars], default=0)
        if cut:
            narrow = max(telltales.MIN_BAR_WIDTH, telltales.BAR_WIDTH - cut)
            rows = telltales.pack(blocks(narrow), width)
    return [_fragments(row) for row in rows]


def _fragments(line: telltales.Segment) -> Row:
    """The line's own colours, as prompt_toolkit names them."""
    out: Row = []
    for text, style, _ in line.render(Console(width=9999)):
        words = []
        if style and style.bold:
            words.append("bold")
        if style and style.color:
            name = style.color.name.replace("_", "")
            words.append("ansigray" if name == "white" else f"ansi{name}")
        elif style and style.dim:
            words.append("ansibrightblack")
        out.append((" ".join(words), text))
    return out


# ── pages ────────────────────────────────────────────────────────────────────


def draw(menu: Menu, columns: int) -> tuple[list[Row], int]:
    """The rows of the current page, and the one that has the focus."""
    rows = getattr(View(menu, columns), menu.page)()
    focus = next((i for i, row in enumerate(rows) if any("❯" in text for _, text in row)), 0)
    return rows, focus


class View:
    def __init__(self, menu: Menu, columns: int) -> None:
        self.menu = menu
        self.t = menu.t
        self.width = min(columns, 100) - 1
        self.resolved = menu.settings()

    # ── pieces ───────────────────────────────────────────────────────────

    def rule(self, title: str = "") -> Row:
        head = f"── {self.t(title)} " if title else ""
        return [("muted", f" {head}" + "─" * max(0, self.width - 1 - cell_len(head)))]

    def row(self, key: str, label: str, value: str = "") -> Row:
        on = key == self.menu.focus
        return [
            ("focus", " ❯ ") if on else ("text", "   "),
            ("focus" if on else "text", pad(self.t(label), 21)),
            ("muted", value),
        ]

    def help(self, *keys: tuple[str, str]) -> Row:
        row = [("text", " ")]
        for key, text in keys:
            row += [("strong", key), ("muted", f" {text}   ")]
        return row

    def keys(self, enter: str, back: str = "back") -> Row:
        return self.help(("↑↓", self.t("move")), ("Enter", self.t(enter)), ("Esc", self.t(back)))

    def title(self, name: str) -> Row:
        tool = self.t(TOOLS[self.menu.backend][0])
        return [("strong", f" {self.t(name)}"), ("muted", f"  ·  {tool}")]

    def editor_title(self, name: str) -> Row:
        """The title and, at the right, where the changes go."""
        left, right = self.title(name), [("muted", self.t("Save to") + " ")]
        for scope, label in (("project", "project"), ("home", "global")):
            text = self.t(label)
            chosen = scope == self.menu.scope
            right.append(("focus", f"[{text}]") if chosen else ("muted", f" {text} "))
        gap = max(2, self.width - cells(left) - cells(right))
        return [*left, ("text", " " * gap), *right]

    def notices(self) -> list[Row]:
        return [[(style, f" {text}")] for style, text in self.menu.notice]

    def preview(self) -> list[Row]:
        if self.menu.backend == "claude":
            rows = sample(self.resolved, self.menu.shown, self.width - 1, self.menu.focus)
            # Keep the page still while sections come and go.
            blank: list[Row] = [[] for _ in range(3 - len(rows))]
            lines = [[("text", " "), *row] for row in rows]
            return [self.rule("Preview · sample data"), *lines, *blank]
        items = " laptop · ~/work/api · gpt high · 17% used · 5h 18% · weekly 45%"
        return [self.rule("Preview · Codex decides the final look"), [("text", items)]]

    def state(self) -> Row:
        state = self.menu.plan.state
        if state == "error":
            return [("error strong", "✗ " + self.t("Cannot read the settings"))]
        if state == "yes":
            where = short(self.menu.plan.path)
            return [("on strong", "● " + self.t("Registered")), ("muted", f"  {where}")]
        text = {
            "no": "Not registered yet",
            "foreign": "Another tool is registered",
            "outdated": "Registered by another version",
        }[state]
        return [("warn strong", "▲ " + self.t(text))]

    def header(self) -> list[Row]:
        side: list[Row] = [
            [
                ("strong", self.t(TOOLS[self.menu.backend][0])),
                ("muted", f"  {telltales.__version__}"),
            ],
            self.state(),
            [
                ("muted", self.t("Project") + "  "),
                ("text", one_line(short(self.menu.project))),
            ],
        ]
        if self.width < 72:
            # No room for the state beside the logo.
            return [[("text", " "), *row] for row in side]
        rows = []
        for line, info in zip(logo.display_logo().splitlines(), side, strict=False):
            last = max(len(line) - 1, 1)
            colors = [logo._ramp_at(logo.COLORS, i / last) for i in range(len(line))]
            art = [(f"bold fg:{color}", c) for color, c in zip(colors, line, strict=True)]
            rows.append([("text", " "), *art, ("text", "  "), *info])
        return rows

    # ── home ─────────────────────────────────────────────────────────────

    def home(self) -> list[Row]:
        menu, items = self.menu, self.menu.items()
        host = "Claude Code" if menu.backend == "claude" else "Codex"
        on = sum(self.resolved[name][0] is True for name in menu.shown)
        update = menu.plan.registered
        entries = {
            "install": (
                "Update" if update else "Install",
                self.t("Point {0} to this copy" if update else "Show telltales in {0}", host),
            ),
            "sections": ("Sections", self.t("{0} of {1} on", on, len(menu.shown))),
            "options": ("Options", " · ".join(self.resolved[key][0] for key in config.OPTIONS)),
            "files": ("Status and files", self.t("Which file decides each value")),
            "tool": ("Switch tool", self.t(TOOLS[menu.backend][0])),
            "language": ("Language", {"en": "English", "es": "Español"}[menu.language]),
            "uninstall": ("Uninstall", self.t("Take it out of {0}", short(menu.plan.path))),
            "quit": ("Quit", ""),
        }
        rows: list[Row] = [[], *self.header(), [], *self.preview(), []]
        if menu.notice:
            rows += [*self.notices(), []]
        for title, keys in (
            ("Start here", ["install"]),
            ("Customize", ["sections", "options"]),
            ("Setup", ["files", "tool", "language", "uninstall"]),
            ("", ["quit"]),
        ):
            shown = [key for key in keys if key in items]
            if shown:
                rows.append(self.rule(title))
                rows += [self.row(key, *entries[key]) for key in shown]
        other = {"en": "English", "es": "Español"}[menu.other_language()]
        keys = self.help(
            ("↑↓", self.t("move")),
            ("Enter", self.t("open")),
            ("L", other),
            ("Esc", self.t("quit")),
        )
        return [*rows, [], keys]

    # ── editors ──────────────────────────────────────────────────────────

    def source(self, layer: str) -> str:
        return self.t(LAYERS[layer]) if layer in LAYERS else "$TELLTALES_CONFIG"

    def mark(self, key: str) -> str:
        return "*" if key in self.menu.pending else " "

    def section(self, key: str) -> Row:
        on, focused = self.menu.wanted(key, self.resolved), key == self.menu.focus
        effective, layer = self.resolved[key]
        if on == effective:
            note = ("muted", f" {self.source(layer)}")
        else:
            note = ("warn", " " + self.t("still on" if effective else "still off"))
        return [
            ("focus", " ❯ ") if focused else ("text", "   "),
            ("on", "[✓]") if on else ("muted", "[ ]"),
            ("focus" if focused else "text" if on else "muted", f" {key:<12}"),
            ("warn strong", self.mark(key)),
            note,
        ]

    def sections(self) -> list[Row]:
        columns: list[list[Row]] = []
        for column in self.menu.groups():
            rows = []
            for title, names in column:
                name = self.t(title)
                rows.append([("muted", f"   ── {name} " + "─" * (26 - cell_len(name)))])
                rows += [self.section(key) for key in names]
            columns.append(rows)
        left, right = columns
        body = left + right
        if self.width >= 2 * HALF - 1:
            body = []
            for i in range(max(len(left), len(right))):
                row = left[i] if i < len(left) else []
                gap = ("text", " " * (HALF - cells(row)))
                body.append([*row, gap, *(right[i] if i < len(right) else [])])
        focus = self.menu.focus
        return [
            [],
            self.editor_title("Sections"),
            [],
            *self.preview(),
            [],
            *body,
            *self.footer(focus, ABOUT.get(focus, JOB)),
            self.edit_help(("↑↓←→", "move"), (self.t("Space"), "on/off")),
        ]

    def footer(self, name: str, text: str) -> list[Row]:
        """A line about the focused item, and any news."""
        about = [("strong", f" {name}"), ("muted", f"  {self.t(text)}")]
        return [self.rule(), about, *(self.notices() or [[]])]

    def edit_help(self, *first: tuple[str, str]) -> Row:
        n = len(self.menu.pending)
        return self.help(
            *((key, self.t(text)) for key, text in first),
            ("Tab", self.t("project/global")),
            ("Enter", self.t("save {0}", n) if n else self.t("save")),
            ("Esc", self.t("back")),
        )

    def options(self) -> list[Row]:
        rows = [[], self.editor_title("Options"), [], *self.preview(), []]
        rows.append(self.rule("Choose with ← →"))
        for key, values in config.OPTIONS.items():
            wanted = self.menu.wanted(key, self.resolved)
            effective, layer = self.resolved[key]
            row = [
                ("focus", " ❯ ") if key == self.menu.focus else ("text", "   "),
                ("focus" if key == self.menu.focus else "text", pad(key, 11)),
            ]
            for value in values:
                chosen = value == wanted
                text = pad(f"{'●' if chosen else '○'} {value}", 14)
                row.append(("on strong" if chosen else "muted", text))
            row.append(("warn strong", self.mark(key) + " "))
            row.append(("muted" if effective == wanted else "warn", self.source(layer)))
            rows.append(row)
        value = self.menu.wanted(self.menu.focus, self.resolved)
        rows += self.footer(value, EFFECTS[value])
        return [*rows, self.edit_help(("↑↓", "move"), ("←→", "change"))]

    # ── files and tools ──────────────────────────────────────────────────

    def files(self) -> list[Row]:
        rows = [[], self.title("Status and files"), [], self.rule("Registration")]
        rows.append([("text", "   "), *self.state()])
        if self.menu.plan.state == "error":
            rows.append([("text", f"     {one_line(self.menu.plan.detail)}")])
        if self.menu.backend == "claude":
            built_in = [("text", pad(self.t("default"), 19)), ("muted", self.t("built in"))]
            rows += [[], self.rule("Configuration · the lower one wins")]
            rows.append([("muted", "   ○ "), *built_in])
            for layer in config.layers(self.menu.project):
                rows += self.layer(layer)
        back = self.help(("Enter", self.t("back")))
        return [*rows, self.rule(), self.row("back", "Back"), [], back]

    def layer(self, layer: config.Layer) -> list[Row]:
        broken = layer.exists and not layer.readable
        mark = ("error", "✗") if broken else ("on", "●") if layer.exists else ("muted", "○")
        path = one_line(short(layer.path))
        name = pad(self.source(layer.scope), 19)
        rows = [[(mark[0], f"   {mark[1]} "), ("text", name), ("muted", path)]]
        declares = sorted([*map(str, layer.sections), *layer.options])
        if broken:
            rows.append([("error", " " * 24 + self.t("cannot be read, ignored"))])
        elif declares:
            rows.append([("text", " " * 24 + one_line(", ".join(declares)))])
        return rows

    def tool(self) -> list[Row]:
        question = self.t("which one do you want to configure?")
        rows = [[], [("strong", " " + self.t("Switch tool")), ("muted", f"  ·  {question}")], []]
        for title, backend in zip(("Claude Code", "Codex CLI"), BACKENDS, strict=True):
            _, name, offers = TOOLS[backend]
            row = self.row(backend, name, pad(self.t(offers), 38))
            if inspect(backend).registered:
                row.append(("on", "● " + self.t("registered")))
            else:
                row.append(("muted", "○ " + self.t("not registered")))
            rows += [self.rule(title), row]
        return [*rows, [], self.keys("choose")]

    # ── confirmations ────────────────────────────────────────────────────

    def field(self, label: str, style: str, text: str) -> Row:
        return [("muted", "   " + pad(self.t(label), 10)), (style, text)]

    def install(self) -> list[Row]:
        plan = self.menu.plan
        label = "Update" if plan.registered else "Install"
        rows = [[], self.title(label), [], self.rule("What will change")]
        if plan.state == "error":
            fix = self.t("Fix the file and try again. Nothing was changed.")
            rows += [[("error", f" ✗ {one_line(plan.detail)}")], [("text", f"   {fix}")]]
            rows += [[], self.rule(), self.row("back", "Back")]
        elif plan.state == "foreign":
            text = self.t("Another tool owns this status line. Nothing will be changed.")
            command = f"tell install --backend {self.menu.backend} --force --write"
            rows += [
                self.field("File", "text", short(plan.path)),
                self.field("Now", "text", one_line(plan.detail)),
                [],
                [("warn strong", f" ▲ {text}")],
                [("muted", "   " + self.t("To replace it on purpose:"))],
                [("text", f"   {command}")],
                [],
                self.rule(),
                self.row("back", "Back"),
            ]
        else:
            rows += [
                self.field("File", "text", short(plan.path)),
                self.field("Adds", "on", f"+ {one_line(short(plan.adds))}"),
                self.field("Keeps", "text", self.t("every other setting in the file")),
                [],
                self.rule("Nothing is written until you confirm"),
                self.row("apply", label),
                self.row("cancel", "Cancel"),
            ]
        return [*rows, [], *self.notices(), self.keys("confirm")]

    def uninstall(self) -> list[Row]:
        return [
            [],
            self.title("Uninstall"),
            [],
            self.rule("What will change"),
            self.field("File", "text", short(self.menu.plan.path)),
            self.field("Removes", "error", "- telltales"),
            self.field("Keeps", "text", self.t("your sections and options")),
            [],
            self.rule("Nothing is written until you confirm"),
            self.row("cancel", "Cancel"),
            self.row("apply", "Uninstall"),
            [],
            *self.notices(),
            self.keys("confirm"),
        ]

    def discard(self) -> list[Row]:
        n = len(self.menu.pending)
        text = "You have 1 unsaved change" if n == 1 else "You have {0} unsaved changes"
        return [
            [],
            [("strong", " " + self.t(text, n))],
            [],
            self.rule(),
            self.row("keep", "Keep editing"),
            self.row("drop", "Discard"),
            [],
            self.help(("↑↓", self.t("move")), ("Enter", self.t("choose"))),
        ]
