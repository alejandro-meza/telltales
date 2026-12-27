"""Experimental Codex status line provider over newline-delimited MCP stdio."""

from __future__ import annotations

import getpass
import json
import math
import os
import platform
import sys
from contextlib import suppress
from functools import cache
from pathlib import Path
from time import time_ns
from uuid import UUID

import telltales
from telltales import __version__, abbreviate_home, bar_glyphs, fmt_tokens, level_color

SERVER_NAME = "telltales-statusline"
TOOL_NAME = "statusline"
RESOURCE_URI = "ui://telltales/footer"
STATE_KEY = "com.openai/codex-statusline-state"
MIME_TYPE = "application/json"
PROTOCOL_VERSION = "2025-06-18"

TOOL = {
    "name": TOOL_NAME,
    "title": "Telltales",
    "description": "Render the current Codex chat status in the terminal footer.",
    "inputSchema": {"type": "object", "properties": {}},
    "_meta": {"openai/ui": {"entrypoints": [{"type": "statusline", "resourceUri": RESOURCE_URI}]}},
}

Node = str | dict[str, object]


def _fields(value: object) -> dict:
    return value if isinstance(value, dict) else {}


def _label(value: object, max_chars: int = 1024) -> str:
    # Bound the total UTF-8 leaf text and keep model names and paths on one line.
    if not isinstance(value, str):
        return ""
    text = "".join(char if char.isprintable() else " " for char in value[:max_chars])
    return text.strip()


def _percent(value: object) -> int | None:
    if type(value) is int and 0 <= value < 2**63:
        return value
    if isinstance(value, float) and math.isfinite(value) and value >= 0:
        return round(value)
    return None


def _colored(text: str, color: str, *, bold: bool = False) -> Node:
    props = {"color": color}
    if bold:
        props["weight"] = "bold"
    return {"type": "text", "props": props, "children": [text]}


def _row(
    children: list[Node], *, gap: int = 0, wrap: str = "nowrap", compact: bool = False
) -> Node:
    props = {"gap": gap, "wrap": wrap}
    if compact and wrap == "wrap":
        props["rowGap"] = 0
    return {"type": "row", "props": props, "children": children}


@cache
def _host_identity() -> str:
    user = host = ""
    with suppress(OSError, KeyError, ImportError):
        user = _label(os.environ.get("USER") or getpass.getuser(), 128)
    with suppress(OSError):
        host = _label(platform.node().split(".")[0], 128)
    return "@".join(part for part in (user, host) if part)


def _project(cwd: object) -> Path | None:
    """Codex supplies only cwd. Never substitute the MCP server's own cwd."""
    if not isinstance(cwd, str) or not cwd.isprintable():
        return None
    with suppress(OSError, RuntimeError, ValueError):
        path = Path(cwd)
        if not path.is_absolute() or not path.is_dir():
            return None
        home = Path.home()
        owners = {0, path.stat().st_uid, getattr(os, "geteuid", lambda: 0)()}

        def ours(marker: Path) -> bool:
            # In a shared folder such as /tmp anyone can leave a marker for others.
            with suppress(OSError):
                return marker.lstat().st_uid in owners
            return False

        for root in (path, *path.parents):
            if root == home:
                break
            if (ours(root / ".git") and (root / ".git").exists()) or (
                ours(root / ".codex")
                and (
                    (root / ".codex/telltales.yaml").is_file()
                    or (root / ".codex/hooks/load_handoff.py").is_file()
                )
            ):
                return root
        return path
    return None


def _prompt(directory: object) -> Node | None:
    cwd = _label(directory)
    if not cwd:
        return None
    with suppress(OSError, RuntimeError):
        cwd = abbreviate_home(cwd)
    path = _colored(cwd, "blue", bold=True)
    identity = _host_identity()
    return _row([_colored(identity, "green", bold=True), ":", path]) if identity else path


def _model(model: dict) -> Node | None:
    name = _label(model.get("display_name"))
    effort = _label(model.get("reasoning_level"))
    display = " ".join(part for part in (name, effort) if part)
    return _colored(display, "cyan", bold=True) if display else None


def _gauge(label: str, percent: int) -> Node:
    filled, empty = bar_glyphs(percent)
    color = level_color(percent)
    bar = _row(
        [
            _colored(f"{label}:", "status-metadata"),
            _colored(filled, color),
            _colored(empty, "status-metadata"),
        ]
    )
    return _row([bar, _colored(f"{percent}%", color)], gap=1)


def _context(context: dict) -> Node | None:
    percent = _percent(context.get("used_percentage"))
    if percent is None:
        return None
    gauge = _gauge("ctx", percent)
    tokens = context.get("used_tokens")
    if type(tokens) is int and 0 <= tokens < 2**63:
        return _row(
            [
                gauge,
                _colored("·", "status-metadata"),
                _colored(fmt_tokens(tokens), level_color(percent)),
            ],
            gap=1,
        )
    return gauge


def _rate_limits(account: dict, *, wrap: str, compact: bool) -> Node | None:
    snapshots = account.get("rate_limits")
    if not isinstance(snapshots, list):
        return None
    windows = {}
    for snapshot in map(_fields, snapshots):
        if snapshot.get("limit_id") != "codex":
            continue
        for key in ("primary_limit", "secondary_limit"):
            window = _fields(snapshot.get(key))
            minutes = window.get("window_minutes")
            used = _percent(window.get("used_percent"))
            if minutes in (300, 10080) and used is not None:
                windows.setdefault(minutes, used)
    gauges = [
        _gauge(label, windows[minutes])
        for minutes, label in ((300, "5h"), (10080, "7d"))
        if minutes in windows
    ]
    return _row(gauges, gap=1, wrap=wrap, compact=compact) if gauges else None


def _handoff(project: Path | None, thread_id: object) -> Node | None:
    if project is None:
        return None
    state = telltales.handoff_state(project, thread_id, harness=telltales.CODEX)
    if state == telltales.STATE_ABSENT:
        return None
    style = telltales.HANDOFF_STYLES[state]
    return _colored("handoff", style.removeprefix("bold "), bold=style.startswith("bold "))


def _duration(thread_id: object) -> Node | None:
    """Codex creates UUIDv7 thread IDs. Their first 48 bits are Unix milliseconds."""
    if not isinstance(thread_id, str) or len(thread_id) != 36:
        return None
    try:
        uid = UUID(thread_id)
    except ValueError:
        return None
    if uid.version != 7 or str(uid) != thread_id.lower():
        return None
    elapsed_ms = time_ns() // 1_000_000 - (uid.int >> 80)
    if elapsed_ms < 0:
        return None
    return _row(
        [
            _colored("⏱", "status-metadata"),
            _colored(telltales.fmt_duration(elapsed_ms // 1000), "magenta"),
        ],
        gap=1,
    )


def render(state: object) -> Node | None:
    """Resolve each read independently, including changes of thread and project."""
    state = _fields(state)
    thread = _fields(state.get("thread"))
    usage = _fields(thread.get("usage"))
    cwd = _fields(thread.get("workspace")).get("cwd")
    project = _project(cwd)
    cfg = telltales.DEFAULTS
    with suppress(OSError, RuntimeError, ValueError):
        cfg = telltales.load_config(str(project) if project else None, harness=telltales.CODEX)
    enabled = telltales.enabled_sections(cfg)
    directory = str(project) if project and telltales.option(cfg, "path") == "project" else cwd
    wrap = "nowrap" if telltales.option(cfg, "layout") == "single" else "wrap"
    # Preview clients such as 0.172 reject the newer rowGap property.
    version = _fields(state.get("app")).get("ui_extensions_version")
    compact = type(version) is int and version >= 1
    account = _fields(state.get("account"))
    sections = (
        ("prompt", lambda: _prompt(directory)),
        ("model", lambda: _model(_fields(thread.get("model")))),
        ("context", lambda: _context(_fields(usage.get("context")))),
        ("rate_limits", lambda: _rate_limits(account, wrap=wrap, compact=compact)),
        ("handoff", lambda: _handoff(project, thread.get("id"))),
        ("duration", lambda: _duration(thread.get("id"))),
    )
    blocks: list[Node] = []
    for name, renderer in sections:
        if not enabled.get(name, True):
            continue
        try:
            section = renderer()
        except Exception:
            # A broken section must not stop polling for the whole footer.
            continue
        if section is not None:
            if blocks:
                # Codex trims whitespace at the edge of each row child.
                section = _row([_colored("|", "status-metadata"), section], gap=1)
            blocks.append(section)
    return _row(blocks, gap=1, wrap=wrap, compact=compact) if blocks else None


def _respond(method: str, params: dict) -> dict:
    match method:
        case "initialize":
            return {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}, "resources": {}},
                "serverInfo": {"name": SERVER_NAME, "version": __version__},
            }
        case "ping":
            return {}
        case "tools/list":
            return {"tools": [TOOL]}
        case "tools/call":
            if params.get("name") != TOOL_NAME:
                raise ValueError("Unknown tool")
            return {
                "content": [
                    {"type": "text", "text": f"The status line resource is {RESOURCE_URI}."}
                ]
            }
        case "resources/list":
            return {"resources": [{"name": "footer", "uri": RESOURCE_URI, "mimeType": MIME_TYPE}]}
        case "resources/templates/list":
            return {"resourceTemplates": []}
        case "resources/read":
            if params.get("uri") != RESOURCE_URI:
                raise ValueError("Unknown resource URI")
            state = _fields(params.get("_meta")).get(STATE_KEY)
            tree = json.dumps(render(state), ensure_ascii=False, separators=(",", ":"))
            return {"contents": [{"uri": RESOURCE_URI, "mimeType": MIME_TYPE, "text": tree}]}
        case _:
            raise KeyError(method)


def _rpc_error(code: int, message: str, *, request_id: str | int | None = None) -> dict:
    return {"jsonrpc": "2.0", "id": request_id, "error": {"code": code, "message": message}}


def _reply(line: bytes) -> dict | None:
    try:
        request = json.loads(line)
    except (ValueError, RecursionError):
        return _rpc_error(-32700, "Parse error")
    request = _fields(request)
    request_id = request.get("id")
    method = request.get("method")
    if (
        request.get("jsonrpc") != "2.0"
        or not isinstance(method, str)
        or (request_id is not None and type(request_id) not in (str, int))
    ):
        return _rpc_error(-32600, "Invalid request")
    if "id" not in request:
        return None
    params = request.get("params", {})
    if not isinstance(params, dict):
        return _rpc_error(-32602, "Invalid parameters", request_id=request_id)
    try:
        result = _respond(method, params)
    except KeyError:
        return _rpc_error(-32601, "Method not found", request_id=request_id)
    except ValueError as exc:
        return _rpc_error(-32602, str(exc), request_id=request_id)
    return {"jsonrpc": "2.0", "id": request_id, "result": result}


def main() -> None:
    with suppress(OSError):
        for line in sys.stdin.buffer:
            reply = _reply(line)
            if reply is not None:
                # ASCII escapes keep stdio valid under legacy Windows code pages.
                print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    main()
