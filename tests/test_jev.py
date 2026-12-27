"""The jev telltale: enabled → can be consulted → was the newest decision closed."""

from __future__ import annotations

import json

import pytest

from .conftest import write_json

KEYS = ("OPENROUTER_API_KEY", "TYPESAFE_API_KEY", "JEV_PLUGIN_BACKEND", "JEV_PLUGIN_DATA")


@pytest.fixture
def data(tmp_path):
    return {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}


@pytest.fixture
def enabled(isolated_home, monkeypatch):
    for key in KEYS:
        monkeypatch.delenv(key, raising=False)
    monkeypatch.setenv("OPENROUTER_API_KEY", "sk-test")
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"jev@mp": True}})


def decision(decision_id, question="needs_review"):
    return {"decision_id": decision_id, "command": "ask", "question": question, "state": "x" * 50}


def outcome(decision_id, override=False):
    return {"type": "outcome", "decision_id": decision_id, "human_override": override}


def write_log(tt, data, rows, raw_tail=""):
    path = tt._jev_log_path(data)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r) + "\n" for r in rows) + raw_tail, encoding="utf-8")
    return path


def style(tt, data):
    return str(tt.render_jev(data, {"disabled": "grey"}).style)


# ── cascade ───────────────────────────────────────────────────────────────────


def test_disabled_wins_over_everything(tt, isolated_home, data, monkeypatch):
    monkeypatch.setenv("OPENROUTER_API_KEY", "sk-test")
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"jev@mp": False}})
    write_log(tt, data, [decision("d-1")])
    assert style(tt, data) == tt.STYLE_DISABLED


def test_without_a_credential_it_cannot_be_consulted(tt, enabled, data, monkeypatch):
    monkeypatch.delenv("OPENROUTER_API_KEY")
    write_log(tt, data, [decision("d-1"), outcome("d-1")])
    assert style(tt, data) == tt.JEV_STYLES[tt.JEV_NO_CREDENTIAL]


def test_idle_without_a_log(tt, enabled, data):
    assert style(tt, data) == tt.STYLE_IDLE


@pytest.mark.parametrize(
    ("rows", "expected"),
    [
        ([decision("d-1")], "open"),
        ([decision("d-1"), outcome("d-1")], "closed"),
        ([decision("d-1"), outcome("d-1", override=True)], "overridden"),
        # The newest decision decides, not any older one.
        ([decision("d-1"), decision("d-2"), outcome("d-1")], "open"),
        ([decision("d-1"), decision("d-2"), outcome("d-2")], "closed"),
        # One decision, several questions: one row each.
        ([decision("d-1", "a"), decision("d-1", "b"), outcome("d-1")], "closed"),
        # A later outcome wins, as in the plugin's groupDecisions.
        ([decision("d-1"), outcome("d-1", True), outcome("d-1")], "closed"),
        ([], "none"),
        ([outcome("d-0")], "none"),
    ],
)
def test_newest_decision_state(tt, enabled, data, rows, expected):
    write_log(tt, data, rows)
    assert style(tt, data) == tt.JEV_STYLES[expected]


# ── the log ───────────────────────────────────────────────────────────────────


def test_cut_and_foreign_lines_are_skipped(tt, enabled, data):
    path = write_log(
        tt, data, [decision("d-1"), outcome("d-1"), ["not", "a", "row"], {"no": "id"}], '{"decisi'
    )
    assert tt.jev_decision_state(path) == tt.JEV_CLOSED


def test_rows_larger_than_a_read_block_are_reassembled(tt, enabled, data, monkeypatch):
    monkeypatch.setattr(tt, "JEV_READ_BLOCK", 16)
    path = write_log(tt, data, [decision("d-1"), decision("d-2"), outcome("d-2", override=True)])
    assert tt.jev_decision_state(path) == tt.JEV_OVERRIDDEN


def test_log_is_keyed_by_the_shared_workspace_segment(tt, isolated_home, data, monkeypatch):
    monkeypatch.delenv("JEV_PLUGIN_DATA", raising=False)
    path = tt._jev_log_path(data)
    assert path.parent.parent.parent.name == "jev-jev-plugin-cc"
    assert path.parent.name == tt.state_dir_name(tt.workspace_root(data))
    assert path.name == "decisions.jsonl"


def test_own_data_dir_variable_wins(tt, isolated_home, data, monkeypatch, tmp_path):
    monkeypatch.setenv("JEV_PLUGIN_DATA", str(tmp_path / "own"))
    assert tt._jev_log_path(data).is_relative_to(tmp_path / "own" / "state")


# ── credentials, as the plugin's resolveConfig ────────────────────────────────


@pytest.mark.parametrize(
    ("env", "expected"),
    [
        ({}, False),
        ({"OPENROUTER_API_KEY": ""}, False),
        ({"OPENROUTER_API_KEY": "k"}, True),
        ({"TYPESAFE_API_KEY": "k"}, True),
        ({"JEV_PLUGIN_BACKEND": "typesafe", "OPENROUTER_API_KEY": "k"}, False),
        ({"JEV_PLUGIN_BACKEND": "typesafe", "TYPESAFE_API_KEY": "k"}, True),
        ({"JEV_PLUGIN_BACKEND": "bogus", "OPENROUTER_API_KEY": "k"}, False),
    ],
)
def test_credential(tt, env, expected):
    assert tt.jev_has_credential(env) is expected


def test_every_state_has_a_style(tt):
    states = {tt.JEV_NO_CREDENTIAL, tt.JEV_NONE, tt.JEV_OPEN, tt.JEV_CLOSED, tt.JEV_OVERRIDDEN}
    assert states == set(tt.JEV_STYLES)
