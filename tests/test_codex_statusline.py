from __future__ import annotations

import json
import os
import subprocess
import sys
from datetime import datetime, timedelta

import pytest

from telltales import BAR_EMPTY, BAR_FILLED, BAR_WIDTH
from telltales_cli import codex_statusline as provider


@pytest.fixture(autouse=True)
def isolated_provider(isolated_home, monkeypatch):
    monkeypatch.setenv("CODEX_HOME", str(isolated_home / ".codex"))
    monkeypatch.delenv("TELLTALES_CONFIG", raising=False)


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


def test_handoff_follows_codex_registration_thread_and_policy(project, monkeypatch):
    child = project / "src"
    child.mkdir()
    (project / ".git").write_text("gitdir: ../worktrees/test")
    state = snapshot("first", str(child), "Model", 50)
    monkeypatch.setenv("CODEX_THREAD_ID", "second")

    def indicator():
        return leaf_color(provider.render(state), "handoff")

    assert provider._handoff(project, "first", {}) is None
    kit = project / ".codex"
    kit.mkdir()
    (kit / "telltales.yaml").write_text("disabled: grey")
    assert indicator() == "status-metadata"
    scripts = kit / "hooks"
    scripts.mkdir(parents=True)
    hooks = {}
    for event, name in (("SessionStart", "load_handoff.py"), ("PreCompact", "precompact_check.py")):
        (scripts / name).touch()
        hooks[event] = [{"hooks": [{"command": f'exec "$d/.codex/hooks/{name}"'}]}]
    registry = json.dumps({"hooks": hooks})
    (project / ".claude/settings.json").write_text(registry)
    assert indicator() == "white"
    (kit / "hooks.json").write_text(registry.replace("load_handoff.py", "other.py"))
    assert indicator() == "white"
    (kit / "hooks.json").write_text(registry)
    folder = project / ".handoff"
    folder.mkdir()
    stamp = datetime.now() - timedelta(minutes=10)
    mark = f"_Última actualización: {stamp:%Y-%m-%d %H:%M}_"
    for filename in ("claude-first.md", "codex-second.md", "legacy.md"):
        (folder / filename).write_text(mark, encoding="utf-8")
    assert indicator() == "red"
    current = folder / "codex-first.md"
    current.write_text("bad mark")
    assert indicator() == "red"
    current.write_text(mark, encoding="utf-8")
    (project / ".claude/handoff.json").write_text('{"antiguedad":1}')
    assert indicator() == "cyan"
    (kit / "handoff.json").write_text('{"antiguedad":5}')
    assert indicator() == "yellow"
    assert provider._handoff(project, "first", {})["props"]["weight"] == "bold"
    (kit / "handoff.json").write_text("invalid")
    assert indicator() == "cyan"
    state["thread"]["id"] = "../invalid"
    assert indicator() == "red"
    (kit / "hooks.json").write_text('{"hooks":{"SessionStart":[null]}}')
    assert indicator() == "white"


def test_codex_config_layers_refresh_and_do_not_cross_projects(project, tmp_path, monkeypatch):
    home = tmp_path / "custom home"
    home.mkdir()
    monkeypatch.setenv("CODEX_HOME", str(home))
    monkeypatch.setattr(provider, "_host_identity", lambda: "")
    (home / "telltales.yaml").write_text("sections: {context: false, model: false}")
    (project / ".claude/telltales.yaml").write_text("sections: {prompt: false}")
    (project / ".codex").mkdir()
    local = project / ".codex/telltales.yaml"
    local.write_text("sections: {model: true, handoff: false}\nlayout: single")
    child = project / "child"
    child.mkdir()
    state = snapshot("first", str(child), "Model", 50)
    tree = provider.render(state)
    assert leaf_text(tree) == f"{project} | Model high"
    assert tree["props"]["wrap"] == "nowrap"
    override = tmp_path / "override.yaml"
    override.write_text("sections: {model: false}\npath: cwd\ndisabled: grey")
    monkeypatch.setenv("TELLTALES_CONFIG", str(override))
    assert leaf_text(provider.render(state)) == str(child)
    local.write_text("bad: [")
    assert leaf_text(provider.render(state)) == f"{child} | handoff"
    local.write_text("sections: {prompt: false, handoff: false}")
    assert provider.render(state) is None
    (child / ".git").mkdir()
    assert leaf_text(provider.render(state)) == f"{child} | handoff"


def test_duration_is_thread_age_even_on_first_read(monkeypatch):
    # RFC 9562 Appendix A.6, created at 1645557742000 Unix milliseconds.
    first = "017f22e2-79b0-7cc3-98c4-dc0c0c07398f"
    now = 1645557742000
    monkeypatch.setattr(provider, "time_ns", lambda: now * 1_000_000)
    assert leaf_text(provider.render({"thread": {"id": first}})) == "⏱ 0s"
    now += 3_720_000
    assert leaf_text(provider.render({"thread": {"id": first}})) == "⏱ 1h02m"
    for invalid in (None, 10, "bad", first.replace("7cc3", "4cc3"), "f" + first[1:]):
        assert provider.render({"thread": {"id": invalid}}) is None


def test_layout_and_section_toggles_apply_to_current_clients(isolated_home, monkeypatch):
    monkeypatch.delenv("CODEX_HOME")
    config = isolated_home / ".codex/telltales.yaml"
    config.parent.mkdir()
    config.write_text("sections: {duration: false, context: false, model: false}")
    state = snapshot(
        "017f22e2-79b0-7cc3-98c4-dc0c0c07398f",
        None,
        "Model",
        50,
        limits=[{"limit_id": "codex", "primary_limit": quota(300, 0)}],
    )
    state["app"] = {"ui_extensions_version": 1}
    tree = provider.render(state)
    assert leaf_text(tree) == f"5h:{BAR_EMPTY * BAR_WIDTH} 0%"
    assert tree["props"]["rowGap"] == tree["children"][0]["props"]["rowGap"] == 0
    config.write_text("layout: single\nsections: {duration: false, context: false, model: false}")
    tree = provider.render(state)
    assert tree["children"][0]["props"] == tree["props"] == {"gap": 1, "wrap": "nowrap"}
    config.write_text("sections: {duration: false, rate_limits: false, context: false}")
    assert leaf_text(provider.render(state)) == "Model high"


def test_missing_workspace_never_uses_process_directory(project, monkeypatch):
    monkeypatch.chdir(project)
    (project / ".codex").mkdir()
    (project / ".codex/telltales.yaml").write_text("sections: {model: false}")
    for cwd in (None, ".", "invalid\x00", str(project / "missing")):
        tree = provider.render(snapshot("id", cwd, "Model", 50))
        assert "Model high" in leaf_text(tree)
        assert "handoff" not in leaf_text(tree)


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
