from __future__ import annotations

import json
import os
import subprocess
import sys

from telltales import BAR_EMPTY, BAR_FILLED, BAR_WIDTH
from telltales_cli import codex_statusline as provider


def leaf_text(node):
    if isinstance(node, str):
        assert node == node.strip()
        return node
    if node is None:
        return ""
    gap = node.get("props", {}).get("gap", 0)
    return (" " * gap).join(leaf_text(child) for child in node["children"])


def leaf_color(node, label):
    if not isinstance(node, dict):
        return None
    if node["type"] == "text" and node["children"] == [label]:
        return node["props"]["color"]
    return next((color for child in node["children"] if (color := leaf_color(child, label))), None)


def quota(minutes, percent):
    return {"window_minutes": minutes, "used_percent": percent}


def snapshot(thread_id, cwd, name, percent, *, tokens=None, limits=()):
    return {
        "thread": {
            "id": thread_id,
            "workspace": {"cwd": cwd},
            "model": {"display_name": name, "reasoning_level": "high"},
            "usage": {"context": {"used_percentage": percent, "used_tokens": tokens}},
        },
        "account": {"rate_limits": limits},
    }


def read_request(request_id, state):
    return {
        "id": request_id,
        "method": "resources/read",
        "params": {"uri": provider.RESOURCE_URI, "_meta": {provider.STATE_KEY: state}},
    }


def test_snapshot_renders_consumed_quota_and_preserves_zero(monkeypatch):
    monkeypatch.setattr(provider, "_host_identity", lambda: "dev@host")
    state = snapshot(
        "first",
        "/work/first",
        "Model A",
        0,
        tokens=0,
        limits=[
            {"limit_id": "other", "primary_limit": quota(300, 99)},
            {
                "limit_id": "codex",
                "primary_limit": quota(10080, 108.2),
                "secondary_limit": quota(300, 0),
            },
        ],
    )
    tree = provider.render(state)
    assert tree["props"] == {"gap": 1, "wrap": "wrap"}
    assert leaf_text(tree) == (
        f"dev@host:/work/first | Model A high | ctx:{BAR_EMPTY * BAR_WIDTH} 0% · 0"
        f" | 5h:{BAR_EMPTY * BAR_WIDTH} 0% 7d:{BAR_FILLED * BAR_WIDTH} 108%"
    )
    assert leaf_color(tree, "0%") == "green"
    assert leaf_color(tree, "108%") == "red"


def test_partial_snapshot_keeps_only_available_fields():
    state = {
        "thread": {"workspace": [], "model": {"display_name": "Model B"}, "usage": {}},
        "account": {
            "rate_limits": [
                {
                    "limit_id": "codex",
                    "primary_limit": quota(None, 90),
                    "secondary_limit": quota(10080, 50),
                },
            ]
        },
    }
    tree = provider.render(state)
    assert leaf_text(tree) == f"Model B | 7d:{BAR_FILLED * 6}{BAR_EMPTY * 6} 50%"
    assert provider.render({"thread": None, "account": {"rate_limits": "unknown"}}) is None


def test_text_stays_within_the_footer_budget(monkeypatch):
    monkeypatch.setattr(provider, "_host_identity", lambda: "dev@host")
    long = "🙂" * 5000
    state = snapshot("id", "/work/\n" + long, long, float("nan"))
    state["thread"]["model"]["reasoning_level"] = "\ud800" + long
    tree = provider.render(state)
    assert len(json.dumps(tree, ensure_ascii=False).encode("utf-8")) < 64 * 1024
    text = leaf_text(tree)
    assert len(text.encode("utf-8")) < 16 * 1024
    assert "\n" not in text
    assert "ctx:" not in text


def test_stdio_discovery_and_fresh_snapshots():
    messages = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}},
        {"method": "notifications/initialized"},
        {"id": "catalog", "method": "tools/list"},
        {"id": 3, "method": "resources/list"},
        read_request(4, snapshot("first", "/work/first", "Modèle 曲", 29, tokens=148_000)),
        read_request(5, snapshot("second", "/work/second", "Model B", 50)),
        read_request(6, None),
        {"id": 7, "method": "resources/read", "params": {"uri": "ui://wrong/footer"}},
        {"id": 8, "method": "unknown"},
        {"id": 9, "method": "ping"},
    ]
    wire = "".join(json.dumps({"jsonrpc": "2.0", **message}) + "\n" for message in messages)
    result = subprocess.run(
        [sys.executable, "-u", "-m", "telltales_cli.codex_statusline"],
        input="{bad json}\n" + wire,
        capture_output=True,
        encoding="ascii",
        env={**os.environ, "PYTHONIOENCODING": "ascii"},
        check=True,
        timeout=10,
    )
    assert result.stderr == ""
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    assert [reply["id"] for reply in replies] == [None, 1, "catalog", 3, 4, 5, 6, 7, 8, 9]
    errors = [(reply["id"], reply["error"]["code"]) for reply in replies if "error" in reply]
    assert errors == [(None, -32700), (7, -32602), (8, -32601)]
    responses = {reply["id"]: reply["result"] for reply in replies if "result" in reply}
    assert responses[1]["protocolVersion"] == "2025-06-18"
    assert responses[1]["capabilities"] == {"tools": {}, "resources": {}}
    (tool,) = responses["catalog"]["tools"]
    assert tool["title"] == "Telltales"
    (entry,) = tool["_meta"]["openai/ui"]["entrypoints"]
    assert entry == {"type": "statusline", "resourceUri": provider.RESOURCE_URI}
    (resource,) = responses[3]["resources"]
    assert resource["uri"] == entry["resourceUri"]
    displays = []
    for request_id in (4, 5, 6):
        (resource,) = responses[request_id]["contents"]
        assert (resource["uri"], resource["mimeType"]) == (entry["resourceUri"], "application/json")
        displays.append(leaf_text(json.loads(resource["text"])))
    assert "/work/first | Modèle 曲 high | ctx:" in displays[0]
    assert "29% · 148k" in displays[0]
    assert "/work/second | Model B high | ctx:" in displays[1]
    assert "50%" in displays[1]
    assert "148k" not in displays[1]
    assert displays[2] == ""
    assert responses[9] == {}
