#!/usr/bin/env python3
"""telltales — a Claude Code statusline for your project's rig.

A tell-tale is "an indicator of malfunction or operation of a system, indicated
by a binary (on/off) illuminated light, symbol or text legend" (FMVSS 101).
That is exactly what the `codex`, `kimi` and `handoff` sections are: a fixed
label whose entire meaning is carried by its colour. No width is spent on
status text, icons or job types.

Reads the session JSON on stdin, writes one styled line on stdout.
"""

from __future__ import annotations

import getpass
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from datetime import datetime, timezone
from functools import lru_cache
from pathlib import Path

from rich.console import Console
from rich.text import Text

try:
    import yaml

    _YAML_OK = True
except ImportError:  # pragma: no cover - exercised by the no-yaml install path
    _YAML_OK = False

__version__ = "0.2.1"


# ── Configuration ─────────────────────────────────────────────────────────────

DEFAULTS: dict = {
    "sections": {
        "prompt": True,
        "model": True,
        "context": True,
        "rate_limits": True,
        "codex": True,
        "kimi": True,
        "handoff": True,
        "skills": True,
        "duration": True,
    },
}

#: Config layers, lowest priority first. Each layer overrides only the keys it
#: declares, so a project that turns one section off keeps the user's global
#: preferences for the other eight. This is the same shape as `SETTINGS_CHAIN`
#: below, and it is merged the same way — telltales resolves its own config
#: exactly as it resolves Claude Code's.
#:
#: The script is a single file that may be dropped anywhere, so the sibling file
#: is the bottom layer, not the primary location.
CONFIG_ENV_VAR = "TELLTALES_CONFIG"

CONFIG_REL = Path(".claude") / "telltales.yaml"

#: A config file is nine booleans. Anything larger is not one, and the project
#: layer is read from a tree that is not trusted merely because it is open in
#: the editor. The cap bounds what a clone can make the render path parse.
MAX_CONFIG_BYTES = 64 * 1024


def _config_candidates(project_dir: str | None = None) -> list[Path]:
    """Lowest priority first."""
    paths = [Path(__file__).resolve().parent / "telltales.yaml"]
    paths.append(Path.home() / CONFIG_REL)
    if project_dir:
        paths.append(Path(project_dir) / CONFIG_REL)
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
    `except` clause below names `yaml.YAMLError`: without the import that line
    raises `NameError` while handling another exception, and no caller can
    catch what its own error handler raises. The management CLI reaches this
    function directly, so a guard one level up is not enough.
    """
    if not _YAML_OK:
        return None
    try:
        if path.stat().st_size > MAX_CONFIG_BYTES:
            return None
        with path.open() as f:
            loaded = yaml.safe_load(f)
    except (OSError, ValueError, yaml.YAMLError):
        return None
    return loaded if isinstance(loaded, dict) else None


def load_config(project_dir: str | None = None) -> dict:
    if not _YAML_OK:
        return DEFAULTS
    cfg = DEFAULTS
    for path in _config_candidates(project_dir):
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
BAR_WIDTH = 12


def bar(pct: float, width: int = BAR_WIDTH, color: str = "white") -> Segment:
    pct = max(0.0, min(100.0, pct))
    filled = round(pct * width / 100)
    t = Segment()
    t.append(BAR_FILLED * filled, style=color)
    t.append(BAR_EMPTY * (width - filled), style="dim")
    return t


def level_color(pct: float) -> str:
    if pct < 40:
        return "green"
    if pct < 60:
        return "yellow"
    return "red"


def emit(line: Segment) -> None:
    console = Console(
        highlight=False,
        markup=False,
        width=9999,
        force_terminal=os.environ.get("NO_COLOR") is None,
    )
    console.print(line, end="")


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


def render_prompt(data: dict, _cfg: dict) -> Segment | None:
    try:
        user = os.environ.get("USER") or getpass.getuser()
    except Exception:
        user = ""
    host = platform.node().split(".")[0]
    cwd, _ = session_paths(data)
    t = Segment()
    t.append(f"{user}@{host}", style="bold green")
    t.append(":")
    t.append(abbreviate_home(cwd), style="bold blue")
    return t


# ── Section: model ────────────────────────────────────────────────────────────


def render_model(data: dict, _cfg: dict) -> Segment | None:
    model = data.get("model") or {}
    display = model.get("display_name") or model.get("id") or ""
    if not display:
        return None
    short = re.sub(r"^Claude\s+", "", display).strip() or display
    t = Segment()
    t.append(short, style="bold cyan")
    return t


# ── Section: context ──────────────────────────────────────────────────────────

CONTEXT_TOKEN_KEYS = (
    "input_tokens",
    "output_tokens",
    "cache_creation_input_tokens",
    "cache_read_input_tokens",
)


def render_context(data: dict, _cfg: dict) -> Segment | None:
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
    t.append_text(bar(pct_int, BAR_WIDTH, color))
    t.append(f" {min(pct_int, 999)}%", style=color)
    if used_tokens:
        t.append(" · ", style="dim")
        t.append(fmt_tokens(used_tokens), style=color)
    return t


# ── Section: rate limits ──────────────────────────────────────────────────────


def render_rate_limits(data: dict, _cfg: dict) -> Segment | None:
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
        t.append_text(bar(value, BAR_WIDTH, color))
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
            with path.open() as f:
                merged.update(json.load(f).get("enabledPlugins") or {})
        except (OSError, ValueError, AttributeError):
            continue
    return merged


def is_plugin_enabled(project_dir: str, plugin_name: str) -> bool:
    """Keys are `<plugin>@<marketplace>`; only the plugin half is stable."""
    return any(
        key.split("@", 1)[0] == plugin_name and value
        for key, value in enabled_plugins(project_dir).items()
    )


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
    try:
        r = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"],
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=1,
        )
        if r.returncode == 0 and r.stdout.strip():
            root = r.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    try:
        return os.path.realpath(root)
    except OSError:
        return root


def workspace_root(data: dict) -> str:
    """Canonical root the delegation plugins key their state directory on."""
    return _resolve_workspace_root(*session_paths(data))


def state_dir_name(canonical_root: str) -> str:
    """Reproduce `resolveStateDir` from the delegation plugins' state.mjs.

    Both halves derive from the *canonical* path. Deriving the slug from the
    uncanonicalised path and the hash from the canonical one yields two
    different directories for the same workspace whenever a symlink is
    involved.
    """
    base = os.path.basename(canonical_root) or "workspace"
    slug = re.sub(r"[^a-zA-Z0-9._-]+", "-", base).strip("-") or "workspace"
    digest = hashlib.sha256(canonical_root.encode()).hexdigest()[:16]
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


def render_delegation(label: str, data: dict) -> Segment:
    spec = DELEGATION_PLUGINS[label]
    _, project_dir = session_paths(data)
    if not is_plugin_enabled(project_dir, spec["plugin"]):
        # Disabled wins over any stale job left on disk.
        return Segment(label, style=STYLE_DISABLED)
    status = latest_job_status(spec["data_dir"], data)
    if not status:
        return Segment(label, style=STYLE_IDLE)
    return Segment(label, style=STATUS_STYLES.get(status, STYLE_UNKNOWN))


def render_codex(data: dict, _cfg: dict) -> Segment | None:
    return render_delegation("codex", data)


def render_kimi(data: dict, _cfg: dict) -> Segment | None:
    return render_delegation("kimi", data)


# ── Section: handoff (context persistence kit) ────────────────────────────────

#: Mirrors `precompact_check.py` in the HANDOFF kit. The mark is the one
#: *declared in the body*, not the mtime: the hook infers nothing from the
#: filesystem, and a `touch` must not make a stale handoff look fresh. If the
#: regex or the threshold change over there, they change here.
HANDOFF_TIMESTAMP_RE = re.compile(
    r"^_(?:Última actualización|Last updated)\s*:\s*(\d{4}-\d{2}-\d{2} \d{2}:\d{2})_?$"
)
HANDOFF_STALE_MINUTES = 45
HANDOFF_SCAN_LINES = 30
#: Hook event → the script whose name must appear in the registered command.
#: A dict, not two parallel tuples: they cannot drift out of sync.
HANDOFF_HOOKS = {
    "SessionStart": "load_handoff.py",
    "PreCompact": "precompact_check.py",
}

STATE_ABSENT = "absent"  # kit not installed in this project
STATE_UNREGISTERED = "unregistered"  # installed, hooks not registered
STATE_MISSING = "missing"  # active, no HANDOFF.md
STATE_UNREADABLE = "unreadable"  # mark corrupt, absent or in the future
STATE_STALE = "stale"  # past the threshold
STATE_FRESH = "fresh"

HANDOFF_STYLES: dict[str, str] = {
    STATE_ABSENT: STYLE_DISABLED,
    STATE_UNREGISTERED: STYLE_IDLE,
    STATE_FRESH: "cyan",
    STATE_STALE: "bold yellow",
    STATE_MISSING: "bold red",
    STATE_UNREADABLE: "bold red",
}


def _handoff_hooks_registered(project_dir: Path) -> bool:
    """Registration is validated by content, not by the event key existing.

    Other plugins register their own SessionStart; the registered command has
    to actually name the kit's script.
    """
    hooks: dict = {}
    for name in ("settings.local.json", "settings.json"):
        try:
            with (project_dir / ".claude" / name).open() as f:
                found = (json.load(f) or {}).get("hooks") or {}
        except (OSError, ValueError, AttributeError):
            continue
        for event, entries in found.items():
            hooks.setdefault(event, []).extend(entries or [])

    for event, script in HANDOFF_HOOKS.items():
        commands = [
            hook.get("command", "")
            for entry in hooks.get(event) or ()
            for hook in (entry or {}).get("hooks") or ()
        ]
        if not any(script in command for command in commands):
            return False
    return True


def handoff_state(project_dir: Path, now: datetime | None = None) -> str:
    now = now or datetime.now()

    hooks_dir = project_dir / ".claude" / "hooks"
    if not all((hooks_dir / name).is_file() for name in HANDOFF_HOOKS.values()):
        return STATE_ABSENT

    # Installing the scripts and registering the hooks are separate axes: a kit
    # that is installed but unregistered reinjects nothing.
    if not _handoff_hooks_registered(project_dir):
        return STATE_UNREGISTERED

    handoff = project_dir / "HANDOFF.md"
    if not handoff.is_file():
        return STATE_MISSING
    try:
        body = handoff.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return STATE_UNREADABLE

    for line in body.splitlines()[:HANDOFF_SCAN_LINES]:
        match = HANDOFF_TIMESTAMP_RE.fullmatch(line.strip())
        if not match:
            continue
        try:
            stamp = datetime.strptime(match.group(1), "%Y-%m-%d %H:%M")
        except ValueError:
            return STATE_UNREADABLE
        # A future mark describes no age at all — it betrays a skewed clock or
        # a hand edit, so it cannot pass for just-written.
        elapsed = (now - stamp).total_seconds()
        if elapsed < 0:
            return STATE_UNREADABLE
        return STATE_STALE if elapsed > HANDOFF_STALE_MINUTES * 60 else STATE_FRESH
    return STATE_UNREADABLE


def render_handoff(data: dict, _cfg: dict) -> Segment | None:
    _, project_dir = session_paths(data)
    state = handoff_state(Path(project_dir))
    return Segment("handoff", style=HANDOFF_STYLES.get(state, STYLE_DISABLED))


# ── Section: skills ───────────────────────────────────────────────────────────


def plugin_skill_dirs(project_dir: str) -> list[Path]:
    """Skill directories of the plugins actually loaded into this session.

    `~/.claude/plugins/cache/` retains every version ever installed (useful for
    rollback) and not every installed plugin is enabled. Only the `installPath`
    of the active version of an enabled plugin counts.
    """
    installed_file = Path.home() / ".claude" / "plugins" / "installed_plugins.json"
    try:
        with installed_file.open() as f:
            installed = (json.load(f) or {}).get("plugins") or {}
    except (OSError, ValueError, AttributeError):
        return []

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
    ("handoff", render_handoff),
    ("skills", render_skills),
    ("duration", render_duration),
]


# ── Entry point ───────────────────────────────────────────────────────────────


def build_line(data: dict, cfg: dict) -> Segment:
    sections = enabled_sections(cfg)
    line = Segment()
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
        if len(line):
            line.append_text(SEPARATOR)
        line.append_text(part)
    return line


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
        emit(build_line(data, load_config(project_dir)))
    except Exception:
        return 0
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
