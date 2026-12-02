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


def _row(children: list[Node], *, gap: int = 0, wrap: str = "nowrap") -> Node:
    return {"type": "row", "props": {"gap": gap, "wrap": wrap}, "children": children}


@cache
def _host_identity() -> str:
    user = host = ""
    with suppress(OSError, KeyError, ImportError):
        user = _label(os.environ.get("USER") or getpass.getuser(), 128)
    with suppress(OSError):
        host = _label(platform.node().split(".")[0], 128)
    return "@".join(part for part in (user, host) if part)


def _prompt(workspace: dict) -> Node | None:
    cwd = _label(workspace.get("cwd"))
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


def _rate_limits(account: dict) -> Node | None:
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
    return _row(gauges, gap=1, wrap="wrap") if gauges else None


def render(state: object) -> Node | None:
    """Render only the snapshot attached to this resource read."""
    state = _fields(state)
    thread = _fields(state.get("thread"))
    usage = _fields(thread.get("usage"))
    sections = (
        _prompt(_fields(thread.get("workspace"))),
        _model(_fields(thread.get("model"))),
        _context(_fields(usage.get("context"))),
        _rate_limits(_fields(state.get("account"))),
    )
    blocks: list[Node] = []
    for section in sections:
        if section is not None:
            if blocks:
                # Codex trims whitespace at the edge of each row child.
                section = _row([_colored("|", "status-metadata"), section], gap=1)
            blocks.append(section)
    return _row(blocks, gap=1, wrap="wrap") if blocks else None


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
