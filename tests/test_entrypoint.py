"""The line must render, or be empty. It must never traceback."""

from __future__ import annotations

import io
import json
import sys

import pytest

from .conftest import payload


@pytest.mark.parametrize("stdin", ["", "not json", "[]", "null", '{"cwd":'])
def test_bad_stdin_exits_clean(tt, monkeypatch, capsys, stdin):
    monkeypatch.setattr("sys.stdin", io.StringIO(stdin))
    assert tt.main([]) == 0
    assert "Traceback" not in capsys.readouterr().err


def test_valid_payload_renders(tt, monkeypatch, capsys):
    monkeypatch.setattr(
        "sys.stdin", io.StringIO('{"cwd":"/tmp","model":{"display_name":"Claude Opus 5"}}')
    )
    assert tt.main([]) == 0
    assert "Opus 5" in capsys.readouterr().out


def test_version_flag(tt, capsys):
    assert tt.main(["--version"]) == 0
    assert tt.__version__ in capsys.readouterr().out


def test_a_broken_section_does_not_kill_the_line(tt, monkeypatch):
    def explode(_data, _cfg):
        raise RuntimeError("boom")

    monkeypatch.setattr(tt, "SECTIONS", [("model", explode), ("prompt", tt.render_prompt)])
    line = tt.build_line(payload(), tt.DEFAULTS)
    assert "@" in line.plain
    assert "|" not in line.plain  # no dangling separator from the dead section


def test_disabled_sections_leave_no_dangling_separator(tt):
    cfg = {"sections": dict.fromkeys([n for n, _ in tt.SECTIONS], False) | {"model": True}}
    assert tt.build_line(payload(), cfg).plain == "Opus 5"


def test_sections_key_present_but_empty(tt):
    """`sections:` with nothing under it parses to None, not {}."""
    assert tt.enabled_sections({"sections": None}) == {}
    assert tt.build_line(payload(), {"sections": None}).plain != ""


def test_a_non_dict_workspace_costs_a_field_not_the_line(tt, monkeypatch, capsys):
    """`main()` resolves the config through `session_paths`, outside the
    per-section guard — a malformed `workspace` must not blank everything."""
    monkeypatch.setattr(
        "sys.stdin",
        io.StringIO('{"workspace":"nope","cwd":"/tmp","model":{"display_name":"Claude Opus 5"}}'),
    )
    assert tt.main([]) == 0
    assert "Opus 5" in capsys.readouterr().out


def test_session_paths_tolerates_a_non_dict_workspace(tt):
    assert tt.session_paths({"workspace": "nope", "cwd": "/tmp"}) == ("/tmp", "/tmp")


def test_the_bar_survives_a_legacy_windows_code_page(tt, monkeypatch):
    raw = io.BytesIO()
    monkeypatch.setattr("sys.stdout", io.TextIOWrapper(raw, encoding="cp1252"))
    data = payload(context_window={"used_percentage": 17, "context_window_size": 200_000})
    monkeypatch.setattr("sys.stdin", io.StringIO(json.dumps(data)))

    assert tt.main([]) == 0
    sys.stdout.flush()

    assert "17%" in raw.getvalue().decode("utf-8")


def test_colour_is_ansi_even_where_rich_sees_a_legacy_windows_console(tt, monkeypatch):
    # Claude Code reads the line through a pipe: colour must travel as escape
    # codes, not as Win32 console calls that the pipe never carries.
    monkeypatch.delenv("NO_COLOR", raising=False)
    assert tt._console().legacy_windows is False
