#!/usr/bin/env python3
"""telltales — a Claude Code statusline for your project's rig.

A tell-tale is "an indicator of malfunction or operation of a system, indicated
by a binary (on/off) illuminated light, symbol or text legend" (FMVSS 101).
That is exactly what the `codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`,
`agy`, `jev` and `handoff` sections are: a fixed label whose entire meaning is carried by its
colour. No width is spent on status text, icons or job types.

Reads the session JSON on stdin, writes the styled line on stdout — as one
row, or reflowed into several when the terminal is too narrow for one.
"""

from __future__ import annotations

import contextlib
import getpass
import hashlib
import json
import os
import platform
import re
import stat
import subprocess
import sys
from datetime import datetime, timezone
from functools import lru_cache
from io import BytesIO, TextIOWrapper
from itertools import islice
from pathlib import Path
from typing import NamedTuple

from rich.console import Console
from rich.text import Text

try:
    import yaml

    _YAML_OK = True
except ImportError:  # pragma: no cover - exercised by the no-yaml install path
    _YAML_OK = False

__version__ = "0.5.0"


# ── Configuration ─────────────────────────────────────────────────────────────

DEFAULTS: dict = {
    "sections": {
        "prompt": True,
        "model": True,
        "context": True,
        "rate_limits": True,
        "codex": True,
        "kimi": True,
        "kilo": True,
        "api": True,
        "cline": True,
        "lumo": True,
        "pi": True,
        "agy": True,
        "jev": True,
        "handoff": True,
        "skills": True,
        "duration": True,
    },
    #: `auto` reflows the blocks into as many rows as the terminal needs.
    #: `single` keeps everything on one row, which is what every version before
    #: this one did, whatever the width.
    "layout": "auto",
    #: Which path the prompt draws. `project` is the session root, which does
    #: not move when the cwd descends into a subdirectory or steps outside the
    #: tree — the same anchor the three rig sections already key off, so the
    #: whole line answers for one place. `cwd` follows the working directory,
    #: which is what 0.2.x drew.
    "path": "project",
    #: What an installed plugin that is not enabled for this project looks like:
    #: absent from the line (`hide`) or a grey label (`grey`).
    "disabled": "hide",
}

#: The options that are not sections, and the values each accepts. The first
#: value is the default and must agree with `DEFAULTS`. The management CLI
#: reads this to validate what it writes rather than keeping its own copy, so
#: a new option becomes editable there by appearing here.
OPTIONS: dict[str, tuple[str, ...]] = {
    "layout": ("auto", "single"),
    "path": ("project", "cwd"),
    "disabled": ("hide", "grey"),
}

#: The path mode that follows the working directory instead of pinning the
#: prompt to the session root.
PATH_CWD = "cwd"


def option(cfg: dict, key: str) -> str:
    """The value in force for a non-section option.

    An unrecognised value reads as the default rather than as an error. A
    config file is not a place this script is allowed to fail from: the whole
    layer chain is skipped on a parse error, and a single bad word must not be
    stricter than that.
    """
    allowed = OPTIONS[key]
    value = cfg.get(key)
    return value if value in allowed else allowed[0]


#: Config layers, lowest priority first. Each layer overrides only the keys it
#: declares, so a project that turns one section off keeps the user's global
#: preferences for the other eight. This is the same shape as `SETTINGS_CHAIN`
#: below, and it is merged the same way — telltales resolves its own config
#: exactly as it resolves Claude Code's.
#:
#: The script is a single file that may be dropped anywhere, so the sibling file
#: is the bottom layer, not the primary location.
CONFIG_ENV_VAR = "TELLTALES_CONFIG"


class Harness(NamedTuple):
    """Project settings and HANDOFF registration for one host."""

    name: str
    hook_files: tuple[str, ...]
    home_env: str | None = None

    @property
    def directory(self) -> Path:
        return Path(f".{self.name}")

    def config_home(self) -> Path:
        override = os.environ.get(self.home_env) if self.home_env else None
        return Path(override) if override else Path.home() / self.directory


CLAUDE = Harness("claude", ("settings.local.json", "settings.json"))
CODEX = Harness("codex", ("hooks.json",), "CODEX_HOME")
CONFIG_REL = CLAUDE.directory / "telltales.yaml"

#: A config file is nine booleans. Anything larger is not one, and the project
#: layer is read from a tree that is not trusted merely because it is open in
#: the editor. The cap bounds what a clone can make the render path parse.
MAX_CONFIG_BYTES = 64 * 1024

#: The same idea for the settings files of Claude Code, Codex and the plugins.
MAX_SETTINGS_BYTES = 4 * 1024 * 1024
#: The mark of a handoff is in its first lines.
HANDOFF_HEAD_BYTES = 64 * 1024


def read_file(path: Path, limit: int, *, head: bool = False) -> bytes:
    """A regular file of at most `limit` bytes, or its first ones with `head`.

    A project can hold a pipe, a device or a link to one, and `stat` says 0 for
    the endless files of /proc. None of them may hang the line or fill the memory.
    """
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_BINARY", 0))
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise OSError(f"{path} is not a regular file")
        with open(fd, "rb", closefd=False) as f:
            data = f.read(limit + 1)
    finally:
        os.close(fd)
    if len(data) > limit and not head:
        raise OSError(f"{path} is larger than {limit} bytes")
    return data[:limit]


def one_line(text: str) -> str:
    """Names come from the project: no terminal codes, line breaks or invisible marks."""
    return "".join(c if c.isprintable() else " " for c in text)


def find_program(name: str) -> str | None:
    """`name` in an absolute PATH entry, so that a project cannot provide it."""
    if os.name == "nt":
        name += ".exe"
    for folder in os.environ.get("PATH", os.defpath).split(os.pathsep):
        program = os.path.join(folder, name)
        if os.path.isabs(folder) and os.path.isfile(program) and os.access(program, os.X_OK):
            return program
    return None


if _YAML_OK:

    class _ConfigLoader(yaml.SafeLoader):
        """PyYAML before 6.0.4 lets a few nested merges grow into billions of keys."""

        aliases = 0

        def compose_node(self, parent, index):
            self.aliases += self.check_event(yaml.AliasEvent)
            if self.aliases > 100:
                raise yaml.YAMLError("too many aliases")
            return super().compose_node(parent, index)

        def flatten_mapping(self, node):
            super().flatten_mapping(node)
            if len(node.value) > 1000:
                raise yaml.YAMLError("too many keys")


def _config_candidates(project_dir: str | None = None, *, harness: Harness = CLAUDE) -> list[Path]:
    """Lowest priority first."""
    paths = [Path(__file__).resolve().parent / CONFIG_REL.name]
    paths.append(harness.config_home() / CONFIG_REL.name)
    if project_dir:
        paths.append(Path(project_dir) / harness.directory / CONFIG_REL.name)
    override = os.environ.get(CONFIG_ENV_VAR)
    if override:
        paths.append(Path(override))
    return paths


def _deep_merge(base: dict, override: dict) -> dict:
    result = base.copy()
    for key, val in override.items():
        if isinstance(val, dict) and isinstance(result.get(key), dict):
            result[key] = _deep_merge(result[key], val)
        else:
            result[key] = val
    return result


def _read_config(path: Path) -> dict | None:
    """One layer, or None when there is nothing usable at `path`.

    A layer that is missing, oversized, unreadable or malformed is skipped
    rather than fatal: one bad project file must not cost the user the line.

    The `_YAML_OK` guard is here and not only in `load_config` because the
    management CLI reaches this function directly.
    """
    if not _YAML_OK:
        return None
    try:
        text = read_file(path, MAX_CONFIG_BYTES).decode("utf-8")
        loaded = yaml.load(text, _ConfigLoader)
    except Exception:
        # PyYAML also raises KeyError, IndexError or AttributeError on a bad tag.
        return None
    return loaded if isinstance(loaded, dict) else None


def load_config(project_dir: str | None = None, *, harness: Harness = CLAUDE) -> dict:
    if not _YAML_OK:
        return DEFAULTS
    cfg = DEFAULTS
    for path in _config_candidates(project_dir, harness=harness):
        layer = _read_config(path)
        if layer:
            cfg = _deep_merge(cfg, layer)
    return cfg


def enabled_sections(cfg: dict) -> dict:
    """`sections:` present but empty yields None, not {}. Normalise it."""
    sections = cfg.get("sections")
    return sections if isinstance(sections, dict) else {}


# ── Render primitives ─────────────────────────────────────────────────────────
# All Rich usage is confined to this block. Swapping to hand-rolled ANSI means
# reimplementing `Segment`/`bar`/`emit` and nothing else.

Segment = Text

SEPARATOR = Text(" | ", style="dim")

#: Distinct glyphs, so the bar stays readable with NO_COLOR, in high-contrast
#: themes, and when the line is copied as plain text.
BAR_FILLED = "━"
BAR_EMPTY = "╌"

#: The bar at full size. Anything narrower is a compression a narrow terminal
#: forced, never a preference: the bars are the only part of the line whose
#: width is negotiable, since every other character is a value or a label.
BAR_WIDTH = 12

#: The narrowest bar still worth drawing. Four cells is 25% per cell, which
#: still separates "just started" from "half" from "nearly full" at a glance.
#: Below that the bar has stopped carrying the reading and the percentage
#: beside it is doing all the work alone.
MIN_BAR_WIDTH = 4


def bar_width(cfg: dict) -> int:
    """The bar width for this render.

    `BAR_WIDTH` unless the layout had to compress to fit the terminal, in which
    case it passes the narrowed value down through a copy of the config — the
    renderers stay pure functions of `(data, cfg)` and nothing reaches for
    global state mid-render.
    """
    width = cfg.get("_bar_width", BAR_WIDTH)
    if not isinstance(width, int) or isinstance(width, bool):
        return BAR_WIDTH
    return max(MIN_BAR_WIDTH, min(BAR_WIDTH, width))


def bar_glyphs(pct: float, width: int = BAR_WIDTH) -> tuple[str, str]:
    """Return the filled and empty runs shared by both renderers."""
    pct = max(0.0, min(100.0, pct))
    filled = round(pct * width / 100)
    return BAR_FILLED * filled, BAR_EMPTY * (width - filled)


def bar(pct: float, width: int = BAR_WIDTH, color: str = "white") -> Segment:
    filled, empty = bar_glyphs(pct, width)
    t = Segment()
    t.append(filled, style=color)
    t.append(empty, style="dim")
    return t


def level_color(pct: float) -> str:
    if pct < 40:
        return "green"
    if pct < 60:
        return "yellow"
    return "red"


def utf8_stdout() -> None:
    """The bars are box-drawing glyphs, which a Windows code page such as cp1252
    cannot encode: Rich would raise mid-row and the line would stop at `ctx:`.
    Write UTF-8 whatever the console's code page is. The CLI shares this: its
    `✓` crashes the same way when its output is piped."""
    reconfigure = getattr(sys.stdout, "reconfigure", None)
    if reconfigure is None:
        return
    with contextlib.suppress(ValueError, OSError):
        reconfigure(encoding="utf-8")


def _console() -> Console:
    utf8_stdout()
    #: `width=9999` so Rich never wraps or truncates on our behalf: the only
    #: thing allowed to decide where a row ends is `pack`, which measures the
    #: real terminal. Rich would otherwise fall back to 80 columns, having been
    #: handed a pipe rather than a terminal.
    #:
    #: `legacy_windows=False` because a pipe has no Windows console behind it:
    #: Rich would detect a legacy console and colour through Win32 calls that
    #: never reach the reader, leaving the line without a single ANSI code.
    return Console(
        highlight=False,
        markup=False,
        width=9999,
        force_terminal=os.environ.get("NO_COLOR") is None,
        legacy_windows=False,
    )


def emit(line: Segment) -> None:
    emit_lines([line])


def emit_lines(lines: list[Segment]) -> None:
    """One row per segment.

    Claude Code splits the command's stdout on newlines and renders a row for
    each — but it also trims every row and drops the empty ones, so a row
    cannot be indented and a blank row cannot be used as a spacer.
    """
    console = _console()
    last = len(lines) - 1
    for i, line in enumerate(lines):
        console.print(line, end="" if i == last else "\n")


# ── Formatting helpers ────────────────────────────────────────────────────────


def fmt_tokens(n: int) -> str:
    if n >= 1_000_000:
        return f"{n / 1_000_000:.1f}M"
    if n >= 10_000:
        return f"{n / 1_000:.0f}k"
    if n >= 1_000:
        return f"{n / 1_000:.1f}k"
    return str(n)


def fmt_duration(seconds: int) -> str:
    if seconds < 60:
        return f"{seconds}s"
    minutes, _ = divmod(seconds, 60)
    if minutes < 60:
        return f"{minutes}m"
    hours, minutes = divmod(minutes, 60)
    return f"{hours}h{minutes:02d}m"


def abbreviate_home(path: str) -> str:
    """Abbreviate $HOME to `~`, by path component — not by string prefix.

    `/rootkit` must not become `~kit` when $HOME is `/root`.
    """
    home = Path.home()
    try:
        return "~" if Path(path) == home else f"~/{Path(path).relative_to(home)}"
    except ValueError:
        return path


def session_paths(data: dict) -> tuple[str, str]:
    """`(cwd, project_dir)`.

    `project_dir` is the session root and does not move when the cwd descends
    into a subdirectory. Every section that answers "what is true of this
    project" must key off it, never off the cwd.
    """
    workspace = data.get("workspace")
    if not isinstance(workspace, dict):
        # `main()` resolves the config through this, outside the per-section
        # guard: a payload with a non-dict `workspace` must cost a field, not
        # the whole line.
        workspace = {}
    cwd = data.get("cwd") or workspace.get("current_dir") or "."
    project_dir = workspace.get("project_dir") or cwd
    return cwd, project_dir


# ── Section: prompt ───────────────────────────────────────────────────────────


def render_prompt(data: dict, cfg: dict) -> Segment | None:
    try:
        user = os.environ.get("USER") or getpass.getuser()
    except Exception:
        user = ""
    host = platform.node().split(".")[0]
    cwd, project_dir = session_paths(data)
    shown = cwd if option(cfg, "path") == PATH_CWD else project_dir
    t = Segment()
    t.append(one_line(f"{user}@{host}"), style="bold green")
    t.append(":")
    t.append(one_line(abbreviate_home(shown)), style="bold blue")
    return t


# ── Section: model ────────────────────────────────────────────────────────────


def render_model(data: dict, _cfg: dict) -> Segment | None:
    model = data.get("model") or {}
    display = model.get("display_name") or model.get("id") or ""
    if not display:
        return None
    short = re.sub(r"^Claude\s+", "", display).strip() or display
    t = Segment()
    t.append(one_line(short), style="bold cyan")
    return t


# ── Section: context ──────────────────────────────────────────────────────────

CONTEXT_TOKEN_KEYS = (
    "input_tokens",
    "output_tokens",
    "cache_creation_input_tokens",
    "cache_read_input_tokens",
)


def render_context(data: dict, cfg: dict) -> Segment | None:
    ctx = data.get("context_window") or {}
    if not ctx:
        return None

    usage = ctx.get("current_usage") or {}
    used_tokens = sum(int(usage.get(k, 0) or 0) for k in CONTEXT_TOKEN_KEYS)

    # `used_percentage` is what Claude Code itself reports and what `/context`
    # shows; it accounts for the autocompact buffer. Recomputing from
    # `context_window_size` yields a different, systematically lower number, so
    # the reported value wins whenever it exists. Tokens only feed the `· Nk`.
    reported = ctx.get("used_percentage")
    window = int(ctx.get("context_window_size") or 0)
    if reported is not None:
        pct = float(reported)
    elif window > 0 and used_tokens > 0:
        pct = used_tokens * 100 / window
    else:
        return None

    pct_int = round(pct)
    color = level_color(pct_int)
    t = Segment()
    t.append("ctx:", style="dim")
    t.append_text(bar(pct_int, bar_width(cfg), color))
    t.append(f" {min(pct_int, 999)}%", style=color)
    if used_tokens:
        t.append(" · ", style="dim")
        t.append(fmt_tokens(used_tokens), style=color)
    return t


# ── Section: rate limits ──────────────────────────────────────────────────────


def render_rate_limits(data: dict, cfg: dict) -> Segment | None:
    rl = data.get("rate_limits") or {}
    windows = [
        ("5h", (rl.get("five_hour") or {}).get("used_percentage")),
        ("7d", (rl.get("seven_day") or {}).get("used_percentage")),
    ]
    present = [(label, pct) for label, pct in windows if pct is not None]
    if not present:
        return None

    t = Segment()
    for index, (label, pct) in enumerate(present):
        value = round(float(pct))
        color = level_color(value)
        if index:
            t.append(" ")
        t.append(f"{label}:", style="dim")
        t.append_text(bar(value, bar_width(cfg), color))
        t.append(f" {value}%", style=color)
    return t


# ── Shared: plugin enablement ─────────────────────────────────────────────────

#: Settings files in ascending priority. A plugin is normally enabled per
#: project, so reading only the global file gives the wrong answer.
SETTINGS_CHAIN = (
    ("home", ".claude/settings.json"),
    ("project", ".claude/settings.json"),
    ("project", ".claude/settings.local.json"),
    ("absolute", "/etc/claude-code/managed-settings.json"),
)


def _settings_paths(project_dir: str) -> list[Path]:
    paths = []
    for scope, rel in SETTINGS_CHAIN:
        if scope == "home":
            paths.append(Path.home() / rel)
        elif scope == "project":
            paths.append(Path(project_dir) / rel)
        else:
            paths.append(Path(rel))
    return paths


@lru_cache(maxsize=4)
def enabled_plugins(project_dir: str) -> dict[str, bool]:
    """Merged `enabledPlugins`, lowest priority first."""
    merged: dict[str, bool] = {}
    for path in _settings_paths(project_dir):
        try:
            settings = json.loads(read_file(path, MAX_SETTINGS_BYTES))
            merged.update(settings.get("enabledPlugins") or {})
        except (OSError, ValueError, AttributeError, TypeError, RecursionError):
            continue
    return merged


def is_plugin_enabled(project_dir: str, plugin_name: str) -> bool:
    """Keys are `<plugin>@<marketplace>`; only the plugin half is stable."""
    return any(
        key.split("@", 1)[0] == plugin_name and value
        for key, value in enabled_plugins(project_dir).items()
    )


def _plugin_registry() -> dict | None:
    """Claude Code's record of installed plugins, or None if it cannot be read."""
    try:
        path = Path.home() / ".claude" / "plugins" / "installed_plugins.json"
        plugins = json.loads(read_file(path, MAX_SETTINGS_BYTES)).get("plugins")
    except (OSError, ValueError, AttributeError, RecursionError):
        return None
    return plugins if isinstance(plugins, dict) else None


@lru_cache(maxsize=4)
def installed_plugins(project_dir: str) -> frozenset[str]:
    """Names of the plugins installed on this machine.

    Without a readable registry, a plugin named in the settings counts.
    """
    registry = _plugin_registry()
    if registry is None:
        keys = list(enabled_plugins(project_dir))
    else:
        keys = [key for key, entries in registry.items() if entries]
    return frozenset(key.split("@", 1)[0] for key in keys)


# ── Shared: workspace identity ────────────────────────────────────────────────


@lru_cache(maxsize=4)
def _resolve_workspace_root(cwd: str, project_dir: str) -> str:
    """The `git rev-parse` behind `workspace_root`, memoised.

    `codex` and `kimi` both ask for the same root on every render, and a
    statusline renders on every keystroke: without the cache that is two
    subprocess spawns per render. The dict payload is unhashable, so the cache
    keys off the two strings it actually depends on.
    """
    root = project_dir
    git = find_program("git")
    if git is None:
        return root
    try:
        r = subprocess.run(
            [git, "rev-parse", "--show-toplevel"],
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=1,
        )
        if r.returncode == 0 and r.stdout.strip():
            root = r.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    return root


def workspace_root(data: dict) -> str:
    """Root the delegation plugins key their state directory on, as resolved.

    Not canonicalised here: `state_dir_name` needs the path as the plugins see
    it, and canonicalises only the half that the plugins canonicalise.
    """
    return _resolve_workspace_root(*session_paths(data))


def state_dir_name(workspace_root: str) -> str:
    """Reproduce `workspaceStateSegment` from the plugins' state.mjs.

    The slug comes from the root *as given* and the hash from its `realpath`,
    exactly as every plugin in the fleet does it. Canonicalising both halves
    looks tidier and is wrong: through a symlinked path the plugin writes under
    the alias's name, and telltales would look under the target's.
    """
    try:
        canonical = os.path.realpath(workspace_root)
    except OSError:
        canonical = workspace_root
    base = os.path.basename(workspace_root) or "workspace"
    slug = re.sub(r"[^a-zA-Z0-9._-]+", "-", base).strip("-") or "workspace"
    digest = hashlib.sha256(canonical.encode()).hexdigest()[:16]
    return f"{slug}-{digest}"


# ── Sections: codex / kimi (delegation plugins) ───────────────────────────────

#: Last job status → label style. The job type (rescue / review / adversarial)
#: is deliberately not shown: the colour is the whole vocabulary.
STATUS_STYLES: dict[str, str] = {
    "queued": "bold yellow",
    "running": "bold yellow",
    "completed": "cyan",
    "failed": "bold red",
    "cancelled": "magenta",
    # agy: a cancel request that has not landed yet is still work in flight, and
    # a timeout is a failure of the job itself.
    "cancelling": "bold yellow",
    "timeout": "bold red",
    # agy `interrupted` (killed by a signal) and lumo `abandoned` (its session
    # ended first): stopped from outside without finishing, like `cancelled`.
    "interrupted": "magenta",
    "abandoned": "magenta",
}
STYLE_DISABLED = "bright_black"  # not enabled for this project
STYLE_IDLE = "white"  # enabled, no jobs in this workspace
STYLE_UNKNOWN = "bold magenta"  # a status this version does not know

#: Section name → plugin data directory. The visible label and the
#: `enabledPlugins` key are the same string today, but they are separate
#: parameters so renaming the label cannot silently break detection.
DELEGATION_PLUGINS = {
    "codex": {"plugin": "codex", "data_dir": "codex-openai-codex"},
    "kimi": {"plugin": "kimi", "data_dir": "kimi-kimi-plugin-cc"},
    "kilo": {"plugin": "kilo", "data_dir": "kilo-kilo-plugin-cc"},
    "api": {"plugin": "api", "data_dir": "api-api-plugin-cc"},
    "cline": {"plugin": "cline", "data_dir": "cline-cline-plugin-cc"},
    "lumo": {"plugin": "lumo", "data_dir": "lumo-lumo-plugin-cc"},
    "pi": {"plugin": "pi", "data_dir": "pi-pi-plugin-cc"},
    "agy": {"plugin": "agy", "data_dir": "agy-antigravity-agy"},
}


def _job_sort_key(job: dict) -> str:
    for key in ("updatedAt", "createdAt", "startedAt", "timestamp"):
        value = job.get(key)
        if value:
            return str(value)
    return ""


def latest_job_status(data_dir: str, data: dict) -> str | None:
    state_root = Path.home() / ".claude" / "plugins" / "data" / data_dir / "state"
    if not state_root.is_dir():
        return None

    state_file = state_root / state_dir_name(workspace_root(data)) / "state.json"
    try:
        with state_file.open() as f:
            jobs = (json.load(f) or {}).get("jobs") or []
    except (OSError, ValueError, AttributeError):
        return None
    if not jobs:
        return None

    # Do not assume the plugin prepends: pick the newest by timestamp, and fall
    # back to array order only when nothing is stamped.
    newest = max(jobs, key=_job_sort_key) if any(_job_sort_key(j) for j in jobs) else jobs[0]
    return newest.get("status") or ""


def disabled_segment(label: str, cfg: dict) -> Segment | None:
    """What a plugin that is not enabled here draws: nothing, or a grey label."""
    if option(cfg, "disabled") == "grey":
        return Segment(label, style=STYLE_DISABLED)
    return None


def render_delegation(label: str, data: dict, cfg: dict | None = None) -> Segment | None:
    spec = DELEGATION_PLUGINS[label]
    _, project_dir = session_paths(data)
    if spec["plugin"] not in installed_plugins(project_dir):
        return None
    if not is_plugin_enabled(project_dir, spec["plugin"]):
        # Disabled wins over any stale job left on disk.
        return disabled_segment(label, cfg or {})
    status = latest_job_status(spec["data_dir"], data)
    if not status:
        return Segment(label, style=STYLE_IDLE)
    return Segment(label, style=STATUS_STYLES.get(status, STYLE_UNKNOWN))


def render_codex(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("codex", data, cfg)


def render_kimi(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("kimi", data, cfg)


def render_kilo(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("kilo", data, cfg)


def render_api(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("api", data, cfg)


def render_cline(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("cline", data, cfg)


def render_lumo(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("lumo", data, cfg)


def render_pi(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("pi", data, cfg)


def render_agy(data: dict, cfg: dict) -> Segment | None:
    return render_delegation("agy", data, cfg)


# ── Section: jev (judgment plugin) ────────────────────────────────────────────

#: jev-plugin-cc runs no jobs: it asks Jev a typed question, logs the decision
#: and expects the outcome to be logged once acted on (`/jev:log --outcome`).
#: The colour says whether it *can* be consulted and whether the last decision
#: was closed. Its log lives in the same per-workspace state dir as the
#: delegation plugins, keyed by the same `<slug>-<hash16>`.
JEV_PLUGIN = "jev"
JEV_DATA_DIR = "jev-jev-plugin-cc"
JEV_DATA_ENV = "JEV_PLUGIN_DATA"
JEV_LOG_NAME = "decisions.jsonl"
#: Mirrors `BACKENDS` / `resolveConfig` in the plugin's `client.mjs`: a forced
#: backend needs *its* key; otherwise either key will do.
JEV_BACKEND_ENV = "JEV_PLUGIN_BACKEND"
JEV_BACKEND_KEYS = {"openrouter": "OPENROUTER_API_KEY", "typesafe": "TYPESAFE_API_KEY"}
#: The log is append-only and each row carries the full `state`, so it is read
#: from the end, a block at a time, until the newest decision turns up.
JEV_READ_BLOCK = 64 * 1024

JEV_NO_CREDENTIAL = "no-credential"
JEV_NONE = "none"  # no decision logged in this workspace
JEV_OPEN = "open"  # newest decision has no outcome yet
JEV_CLOSED = "closed"
JEV_OVERRIDDEN = "overridden"  # closed by a human overriding Jev

JEV_STYLES: dict[str, str] = {
    JEV_NO_CREDENTIAL: "bold red",
    JEV_NONE: STYLE_IDLE,
    JEV_OPEN: "bold yellow",
    JEV_CLOSED: "cyan",
    JEV_OVERRIDDEN: "magenta",
}


def jev_has_credential(env: dict | None = None) -> bool:
    env = os.environ if env is None else env
    forced = env.get(JEV_BACKEND_ENV)
    if forced:
        key = JEV_BACKEND_KEYS.get(forced)
        return bool(key and env.get(key))
    return any(env.get(key) for key in JEV_BACKEND_KEYS.values())


def _jev_log_path(data: dict) -> Path:
    data_dir = os.environ.get(JEV_DATA_ENV) or (
        Path.home() / ".claude" / "plugins" / "data" / JEV_DATA_DIR
    )
    return Path(data_dir) / "state" / state_dir_name(workspace_root(data)) / JEV_LOG_NAME


def _lines_from_end(path: Path):
    """The file's lines, newest first, without reading what is not needed."""
    with path.open("rb") as f:
        f.seek(0, os.SEEK_END)
        position = f.tell()
        tail = b""
        while position > 0:
            step = min(JEV_READ_BLOCK, position)
            position -= step
            f.seek(position)
            chunk = f.read(step) + tail
            lines = chunk.split(b"\n")
            tail = lines.pop(0)  # may be cut; completed by the next block
            yield from reversed(lines)
        yield tail


def jev_decision_state(log: Path) -> str:
    """Whether the newest decision in the log was closed, and how.

    Rows of one decision are appended together and outcomes only ever follow
    their decision, so walking backwards every outcome of the newest decision
    has been seen by the time its first row turns up. A later outcome wins, as
    in the plugin's `groupDecisions`.
    """
    outcomes: dict[str, dict] = {}
    try:
        for raw in _lines_from_end(log):
            if not raw.strip():
                continue
            try:
                row = json.loads(raw)
            except ValueError:
                continue  # a line cut by a dying writer spoils nothing else
            if not isinstance(row, dict) or not row.get("decision_id"):
                continue
            if row.get("type") == "outcome":
                outcomes.setdefault(row["decision_id"], row)
                continue
            outcome = outcomes.get(row["decision_id"])
            if outcome is None:
                return JEV_OPEN
            return JEV_OVERRIDDEN if outcome.get("human_override") else JEV_CLOSED
    except OSError:
        return JEV_NONE
    return JEV_NONE


def render_jev(data: dict, cfg: dict) -> Segment | None:
    _, project_dir = session_paths(data)
    if JEV_PLUGIN not in installed_plugins(project_dir):
        return None
    if not is_plugin_enabled(project_dir, JEV_PLUGIN):
        return disabled_segment("jev", cfg)
    if not jev_has_credential():
        # Nothing it logged matters if it cannot be asked anything now.
        return Segment("jev", style=JEV_STYLES[JEV_NO_CREDENTIAL])
    return Segment("jev", style=JEV_STYLES[jev_decision_state(_jev_log_path(data))])


# ── Section: handoff (context persistence kit) ────────────────────────────────

#: Mirrors `precompact_check.py` in the HANDOFF kit. The mark is the one
#: *declared in the body*, not the mtime: the hook infers nothing from the
#: filesystem, and a `touch` must not make a stale handoff look fresh. If the
#: regex, the scan depth or the default threshold change over there, they
#: change here.
HANDOFF_TIMESTAMP_RE = re.compile(
    r"^_Última actualización\s*:\s*(\d{4}-\d{2}-\d{2} \d{2}:\d{2})_?$"
)
#: The project can override it with `antiguedad` in its harness's handoff.json.
HANDOFF_STALE_MINUTES = 45
HANDOFF_SCAN_LINES = 10
#: Hook event → the script whose name must appear in the registered command.
#: A dict, not two parallel tuples: they cannot drift out of sync.
HANDOFF_HOOKS = {
    "SessionStart": "load_handoff.py",
    "PreCompact": "precompact_check.py",
}
#: The state belongs to one session: `.handoff/<agent>-<session id>.md`. Mirrors
#: `session_state_path` in the kit's hooks, validation included — an id with a
#: separator must not reach any other file.
HANDOFF_STATE_DIR = ".handoff"
HANDOFF_STATE_ID_RE = re.compile(r"[A-Za-z0-9_-]+")
HANDOFF_CONFIG = "handoff.json"
HANDOFF_CONFIG_STALE_KEY = "antiguedad"

STATE_ABSENT = "absent"  # kit not installed in this project
STATE_UNREGISTERED = "unregistered"  # installed, hooks not registered
STATE_MISSING = "missing"  # active, no state for this session
STATE_UNREADABLE = "unreadable"  # no session id; mark corrupt, absent or in the future
STATE_STALE = "stale"  # past the threshold
STATE_FRESH = "fresh"

HANDOFF_STYLES: dict[str, str] = {
    STATE_UNREGISTERED: STYLE_IDLE,
    STATE_FRESH: "cyan",
    STATE_STALE: "bold yellow",
    STATE_MISSING: "bold red",
    STATE_UNREADABLE: "bold red",
}


def _hook_commands(entries: object):
    if not isinstance(entries, list):
        return
    for entry in entries:
        if not isinstance(entry, dict) or not isinstance(entry.get("hooks"), list):
            continue
        for hook in entry["hooks"]:
            if isinstance(hook, dict) and isinstance(hook.get("command"), str):
                yield hook["command"]


def handoff_installed(project_dir: Path, *, harness: Harness = CLAUDE) -> bool:
    hooks_dir = project_dir / harness.directory / "hooks"
    return all((hooks_dir / name).is_file() for name in HANDOFF_HOOKS.values())


def _handoff_hooks_registered(project_dir: Path, *, harness: Harness = CLAUDE) -> bool:
    """Registration is validated by content, not by the event key existing.

    Other plugins register their own SessionStart; the registered command has
    to actually name the kit's script.
    """
    directory = project_dir / harness.directory
    registered = set()
    for name in harness.hook_files:
        try:
            found = json.loads(read_file(directory / name, MAX_SETTINGS_BYTES)).get("hooks")
        except (OSError, ValueError, AttributeError, RecursionError):
            continue
        if not isinstance(found, dict):
            continue
        for event, script in HANDOFF_HOOKS.items():
            if any(script in command for command in _hook_commands(found.get(event))):
                registered.add(event)
    return registered == HANDOFF_HOOKS.keys()


def handoff_state_path(
    project_dir: Path, session_id: object, *, harness: Harness = CLAUDE
) -> Path | None:
    """The state file of this session, or None without a valid session id."""
    if not isinstance(session_id, str) or not HANDOFF_STATE_ID_RE.fullmatch(session_id):
        return None
    return project_dir / HANDOFF_STATE_DIR / f"{harness.name}-{session_id}.md"


def handoff_stale_minutes(project_dir: Path, *, harness: Harness = CLAUDE) -> int:
    """The project's threshold, read the way the kit reads it.

    A broken file or knob falls back to the default; `True` is an `int` in
    Python and is excluded, as the kit does, so it cannot pass for 1.
    """
    try:
        path = project_dir / harness.directory / HANDOFF_CONFIG
        document = json.loads(read_file(path, MAX_SETTINGS_BYTES))
    except (OSError, ValueError, RecursionError):
        return HANDOFF_STALE_MINUTES
    value = document.get(HANDOFF_CONFIG_STALE_KEY) if isinstance(document, dict) else None
    if isinstance(value, bool) or not isinstance(value, int) or value <= 0:
        return HANDOFF_STALE_MINUTES
    return value


def handoff_state(
    project_dir: Path, session_id: object, now: datetime | None = None, *, harness: Harness = CLAUDE
) -> str:
    now = now or datetime.now()

    if not handoff_installed(project_dir, harness=harness):
        return STATE_ABSENT

    # Installing the scripts and registering the hooks are separate axes: a kit
    # that is installed but unregistered reinjects nothing.
    if not _handoff_hooks_registered(project_dir, harness=harness):
        return STATE_UNREGISTERED

    # Without a session id there is no state to speak of, and falling back to
    # another session's file would report on somebody else's work.
    handoff = handoff_state_path(project_dir, session_id, harness=harness)
    if handoff is None:
        return STATE_UNREADABLE
    if not handoff.is_file():
        return STATE_MISSING
    try:
        data = read_file(handoff, HANDOFF_HEAD_BYTES, head=True)
        header = list(islice(TextIOWrapper(BytesIO(data), "utf-8", "replace"), HANDOFF_SCAN_LINES))
    except OSError:
        return STATE_UNREADABLE

    for line in header:
        match = HANDOFF_TIMESTAMP_RE.fullmatch(line.strip())
        if not match:
            continue
        try:
            stamp = datetime.strptime(match.group(1), "%Y-%m-%d %H:%M")
        except ValueError:
            continue  # the kit skips an impossible date and keeps looking
        # A future mark describes no age at all — it betrays a skewed clock or
        # a hand edit, so it cannot pass for just-written.
        elapsed = (now - stamp).total_seconds()
        if elapsed < 0:
            return STATE_UNREADABLE
        threshold = handoff_stale_minutes(project_dir, harness=harness) * 60
        return STATE_STALE if elapsed > threshold else STATE_FRESH
    return STATE_UNREADABLE


def render_handoff(data: dict, _cfg: dict) -> Segment | None:
    _, project_dir = session_paths(data)
    state = handoff_state(Path(project_dir), data.get("session_id"))
    if state == STATE_ABSENT:
        return None
    return Segment("handoff", style=HANDOFF_STYLES[state])


# ── Shared: which sections have a tool behind them ────────────────────────────


def section_installed(name: str, project_dir: str) -> bool:
    """Whether the tool a section reports on is there. The rest always are."""
    if name == "handoff":
        return handoff_installed(Path(project_dir))
    if name == "jev":
        return JEV_PLUGIN in installed_plugins(project_dir)
    if name in DELEGATION_PLUGINS:
        return DELEGATION_PLUGINS[name]["plugin"] in installed_plugins(project_dir)
    return True


# ── Section: skills ───────────────────────────────────────────────────────────


def plugin_skill_dirs(project_dir: str) -> list[Path]:
    """Skill directories of the plugins actually loaded into this session.

    `~/.claude/plugins/cache/` retains every version ever installed (useful for
    rollback) and not every installed plugin is enabled. Only the `installPath`
    of the active version of an enabled plugin counts.
    """
    installed = _plugin_registry() or {}
    dirs = []
    for key, is_enabled in enabled_plugins(project_dir).items():
        if not is_enabled:
            continue
        for entry in installed.get(key) or ():
            install_path = (entry or {}).get("installPath")
            if install_path:
                dirs.append(Path(install_path) / "skills")
    return dirs


def count_skills(directory: Path) -> int:
    try:
        return len(list(directory.glob("*/SKILL.md")))
    except OSError:
        return 0


def render_skills(data: dict, _cfg: dict) -> Segment | None:
    _, project_dir = session_paths(data)

    # Local skills key off project_dir, like every other project-scoped
    # section: descending into a subdirectory must not make them vanish.
    counts = [
        ("G", count_skills(Path.home() / ".claude" / "skills")),
        ("L", count_skills(Path(project_dir) / ".claude" / "skills")),
        ("+", sum(count_skills(d) for d in plugin_skill_dirs(project_dir))),
    ]

    t = Segment()
    t.append("skills:", style="dim")
    for index, (prefix, value) in enumerate(counts):
        if index:
            t.append(" ", style="dim")
        t.append(f"{prefix}{value}", style="cyan" if value else "dim")
    return t


# ── Section: duration ─────────────────────────────────────────────────────────


def session_start(transcript_path: str) -> datetime | None:
    """First JSONL entry carrying a timestamp (leading metadata has none)."""
    try:
        with open(transcript_path) as f:
            for line in f:
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                stamp = (entry or {}).get("timestamp")
                if stamp:
                    return datetime.fromisoformat(str(stamp).replace("Z", "+00:00"))
    except (OSError, ValueError):
        return None
    return None


def render_duration(data: dict, _cfg: dict) -> Segment | None:
    path = data.get("transcript_path")
    if not path or not os.path.exists(path):
        return None
    started = session_start(path)
    if started is None:
        return None
    elapsed = int((datetime.now(timezone.utc) - started).total_seconds())
    if elapsed < 0:
        return None
    t = Segment()
    t.append("⏱ ", style="dim")
    t.append(fmt_duration(elapsed), style="magenta")
    return t


# ── Section registry (order = display order) ──────────────────────────────────

SECTIONS: list[tuple[str, object]] = [
    ("prompt", render_prompt),
    ("model", render_model),
    ("context", render_context),
    ("rate_limits", render_rate_limits),
    ("codex", render_codex),
    ("kimi", render_kimi),
    ("kilo", render_kilo),
    ("api", render_api),
    ("cline", render_cline),
    ("lumo", render_lumo),
    ("pi", render_pi),
    ("agy", render_agy),
    ("jev", render_jev),
    ("handoff", render_handoff),
    ("skills", render_skills),
    ("duration", render_duration),
]


# ── Layout ────────────────────────────────────────────────────────────────────

#: Blocks, in display order. A block is the unit a row breaks at: its sections
#: travel together or not at all. Nothing ever splits inside one, which is what
#: makes a narrow terminal legible rather than merely wrapped — the rig
#: tell-tales are read against each other, and a break through the middle of
#: them costs more than the row it saves.
#:
#: `duration` is alone in its own block, and that is the point: it is session
#: information rather than a tell-tale, and it is the one section a row can
#: shed. The rig block has no bars, so when it overflows there is nothing to
#: compress — with every section on and a short skill count it is 59 cells, so
#: at 71 columns it fits with `52m` until the session crosses an hour and it
#: becomes `1h2m`, one cell too many. Alone, `duration` rides with the rig
#: whenever it fits and drops to its own row when it does not. Below 63
#: columns the rig itself no longer fits and is truncated.
BLOCKS: list[tuple[str, tuple[str, ...]]] = [
    ("identity", ("prompt", "model")),
    ("session", ("context", "rate_limits")),
    (
        "rig",
        (
            "codex",
            "kimi",
            "kilo",
            "api",
            "cline",
            "lumo",
            "pi",
            "agy",
            "jev",
            "handoff",
            "skills",
        ),
    ),
    ("duration", ("duration",)),
]

#: The layout that keeps every block on one row regardless of width — what the
#: statusline did before blocks existed.
LAYOUT_SINGLE = "single"

#: Columns held back from `$COLUMNS`. Claude Code draws the status line inside
#: its own interface, and `$COLUMNS` is the whole terminal, not the box the row
#: lands in: the interface indents by two and reserves two more on the right.
#:
#: Measured, not guessed. In a 53-column terminal every row Claude Code
#: truncates — including its own `⏵⏵ auto mode on …` footer, which this script
#: does not write — ends at column 51, an ellipsis in the last cell. That puts
#: the content box at 49, four short of the terminal. Packing any wider hands
#: Claude Code a row to truncate, which is the one failure this exists to
#: prevent.
#:
#: The `padding` setting adds more on top of this and cannot be read from here,
#: so a user who sets it gets a row narrower than the budget, never wider.
WIDTH_MARGIN = 4


def terminal_width() -> int | None:
    """Usable columns, or None when the terminal cannot be measured.

    Claude Code captures this command's stdout into a pipe instead of wiring it
    to the terminal, so `os.get_terminal_size` and `tput cols` see nothing from
    in here. It exports its own `$COLUMNS` and `$LINES` before running the
    command, and those are the only handle on the real geometry.
    """
    raw = os.environ.get("COLUMNS", "")
    if not raw.strip().isdigit():
        return None
    usable = int(raw) - WIDTH_MARGIN
    return usable if usable > 0 else None


# ── Entry point ───────────────────────────────────────────────────────────────


def render_sections(data: dict, cfg: dict) -> list[tuple[str, Segment]]:
    """Every enabled section that had something to say, in display order."""
    sections = enabled_sections(cfg)
    out: list[tuple[str, Segment]] = []
    for name, renderer in SECTIONS:
        if not sections.get(name, True):
            continue
        try:
            part = renderer(data, cfg)
        except Exception:
            # One bad section must never cost the whole line.
            continue
        if part is None:
            continue
        out.append((name, part))
    return out


def join(parts: list[Segment]) -> Segment:
    """Segments joined by `SEPARATOR`, with no dangling one at either end."""
    line = Segment()
    for part in parts:
        if len(line):
            line.append_text(SEPARATOR)
        line.append_text(part)
    return line


def build_line(data: dict, cfg: dict) -> Segment:
    """Everything on one row — the layout when the width is unknowable."""
    return join([part for _, part in render_sections(data, cfg)])


def build_blocks(data: dict, cfg: dict) -> list[Segment]:
    """The rendered sections grouped into blocks, with the empty ones dropped.

    A section that no block claims trails the last block, so a section added to
    `SECTIONS` and forgotten here still reaches the line.
    """
    rendered = render_sections(data, cfg)
    claimed = {name for _, names in BLOCKS for name in names}
    groups = [[part for name, part in rendered if name in names] for _, names in BLOCKS]
    leftover = [part for name, part in rendered if name not in claimed]
    if leftover:
        groups.append(leftover)
    return [join(parts) for parts in groups if parts]


def pack(blocks: list[Segment], width: int) -> list[Segment]:
    """Greedy: as many blocks per row as `width` allows.

    A block wider than the terminal takes a row of its own and overflows.
    Breaking inside it is the one thing the grouping exists to prevent, and the
    terminal's own wrap is the honest failure — it shows the width is gone.
    """
    lines: list[Segment] = []
    current = Segment()
    for block in blocks:
        if not len(current):
            current = block.copy()
            continue
        if current.cell_len + SEPARATOR.cell_len + block.cell_len <= width:
            current.append_text(SEPARATOR)
            current.append_text(block)
        else:
            lines.append(current)
            current = block.copy()
    if len(current):
        lines.append(current)
    return lines


def bars_in(row: Segment) -> int:
    """How many bars a row drew, counted from the glyphs themselves.

    Reading it back off the rendered text keeps this from having to know which
    sections draw bars: a new one that uses `bar()` is counted for free, and
    one that stops using it stops counting.
    """
    cells = row.plain.count(BAR_FILLED) + row.plain.count(BAR_EMPTY)
    return cells // BAR_WIDTH


def compress_to_fit(data: dict, cfg: dict, width: int, rows: list[Segment]) -> list[Segment]:
    """Narrow the bars until the widest overflow is gone, in one more render.

    `bar()` always draws exactly `width` glyphs, so a row with `b` bars loses
    exactly `b` cells for every cell taken off the bar. The reduction is
    therefore solved rather than searched: no stepping down one cell at a time,
    re-rendering the whole line at each step and paying for the disk work the
    rig sections do.

    Compression is the last resort, after breaking into rows has already done
    what it can. The bars give up exactly what the worst row needs and no more,
    so a terminal one column too narrow costs one cell of resolution, not the
    whole bar.
    """
    reduction = 0
    for row in rows:
        overflow = row.cell_len - width
        bars = bars_in(row)
        if overflow > 0 and bars:
            reduction = max(reduction, (overflow + bars - 1) // bars)

    narrowed = max(MIN_BAR_WIDTH, BAR_WIDTH - reduction)
    if not reduction or narrowed == BAR_WIDTH:
        return rows
    return pack(build_blocks(data, dict(cfg, _bar_width=narrowed)), width)


def build_lines(data: dict, cfg: dict) -> list[Segment]:
    """The rows to print.

    One row when the layout is `single` or the width is unknown — the second
    case matters, because a wrong guess about the terminal is worse than the
    long line every earlier version printed.
    """
    if option(cfg, "layout") == LAYOUT_SINGLE:
        return [build_line(data, cfg)]
    width = terminal_width()
    if width is None:
        return [build_line(data, cfg)]
    rows = pack(build_blocks(data, cfg), width)
    return compress_to_fit(data, cfg, width, rows)


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    if "--version" in argv:
        print(f"telltales {__version__}")
        return 0

    try:
        data = json.load(sys.stdin)
        if not isinstance(data, dict):
            data = {}
    except (ValueError, OSError):
        # A statusline that tracebacks is worse than a statusline that is blank.
        return 0

    try:
        _, project_dir = session_paths(data)
        emit_lines(build_lines(data, load_config(project_dir)))
    except Exception:
        return 0
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
