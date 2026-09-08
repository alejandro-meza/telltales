"""Prompt, model, context, rate limits, duration — the session-scoped sections."""

from __future__ import annotations

import json
from datetime import datetime, timedelta, timezone

import pytest

# ── prompt ────────────────────────────────────────────────────────────────────


def test_home_is_abbreviated_by_path_component(tt, monkeypatch, tmp_path):
    from pathlib import Path

    home = tmp_path / "root"
    home.mkdir()
    monkeypatch.setattr(Path, "home", classmethod(lambda cls: home))

    assert tt.abbreviate_home(str(home)) == "~"
    assert tt.abbreviate_home(str(home / "work")) == "~/work"
    # A sibling that merely shares the prefix must not be mangled into `~kit`.
    assert tt.abbreviate_home(f"{home}kit/project") == f"{home}kit/project"


def _wandering() -> dict:
    """A session whose cwd has descended below the root it started at."""
    return {
        "cwd": "/work/api/src/handlers",
        "workspace": {"project_dir": "/work/api"},
    }


def test_the_prompt_pins_to_the_project_root_by_default(tt):
    """The cwd moves as commands run; the session root does not."""
    assert tt.render_prompt(_wandering(), tt.DEFAULTS).plain.endswith(":/work/api")


def test_path_cwd_follows_the_working_directory(tt):
    cfg = dict(tt.DEFAULTS, path=tt.PATH_CWD)
    assert tt.render_prompt(_wandering(), cfg).plain.endswith(":/work/api/src/handlers")


def test_an_unknown_path_value_reads_as_the_default(tt):
    cfg = dict(tt.DEFAULTS, path="sideways")
    assert tt.render_prompt(_wandering(), cfg).plain.endswith(":/work/api")


def test_the_pinned_path_is_the_one_the_rig_sections_use(tt):
    """One anchor for the whole line, not two."""
    data = _wandering()
    _, project_dir = tt.session_paths(data)
    assert tt.render_prompt(data, tt.DEFAULTS).plain.endswith(f":{project_dir}")


# ── options ───────────────────────────────────────────────────────────────────


def test_every_option_default_agrees_with_the_defaults(tt):
    for key, values in tt.OPTIONS.items():
        assert tt.DEFAULTS[key] == values[0]


def test_option_falls_back_rather_than_raising(tt):
    assert tt.option({}, "path") == "project"
    assert tt.option({"path": None}, "path") == "project"
    assert tt.option({"layout": "sideways"}, "layout") == "auto"


# ── model ─────────────────────────────────────────────────────────────────────


@pytest.mark.parametrize(
    ("display", "expected"),
    [
        ("Claude Opus 5", "Opus 5"),
        ("Claude 3.5 Sonnet", "3.5 Sonnet"),
        ("Opus 5", "Opus 5"),
        ("Claude", "Claude"),
    ],
)
def test_model_keeps_the_version(tt, display, expected):
    assert tt.render_model({"model": {"display_name": display}}, tt.DEFAULTS).plain == expected


def test_model_absent_renders_nothing(tt):
    assert tt.render_model({}, tt.DEFAULTS) is None


# ── context ───────────────────────────────────────────────────────────────────


def test_reported_percentage_wins_over_recomputed(tt):
    """`used_percentage` is what `/context` shows; tokens only feed the `· Nk`."""
    out = tt.render_context(
        {
            "context_window": {
                "used_percentage": 85,
                "context_window_size": 200_000,
                "current_usage": {"input_tokens": 1_000, "cache_read_input_tokens": 9_000},
            }
        },
        tt.DEFAULTS,
    ).plain
    assert "85%" in out
    assert "10k" in out


def test_percentage_falls_back_to_tokens_over_window(tt):
    out = tt.render_context(
        {
            "context_window": {
                "context_window_size": 100_000,
                "current_usage": {"input_tokens": 25_000},
            }
        },
        tt.DEFAULTS,
    ).plain
    assert "25%" in out


def test_bar_is_clamped(tt):
    assert tt.bar(250).plain == tt.BAR_FILLED * tt.BAR_WIDTH
    assert tt.bar(-10).plain == tt.BAR_EMPTY * tt.BAR_WIDTH


def test_bar_uses_distinct_glyphs(tt):
    """Fill must be legible without colour: NO_COLOR, high contrast, copy-paste."""
    assert tt.BAR_FILLED != tt.BAR_EMPTY
    plain = tt.bar(50).plain
    assert plain.count(tt.BAR_FILLED) == 6
    assert plain.count(tt.BAR_EMPTY) == 6


@pytest.mark.parametrize(
    ("pct", "color"),
    [(0, "green"), (39, "green"), (40, "yellow"), (59, "yellow"), (60, "red"), (100, "red")],
)
def test_level_thresholds(tt, pct, color):
    assert tt.level_color(pct) == color


def test_no_context_data_renders_nothing(tt):
    assert tt.render_context({}, tt.DEFAULTS) is None


# ── rate limits ───────────────────────────────────────────────────────────────


def test_only_the_windows_present_are_shown(tt):
    out = tt.render_rate_limits(
        {"rate_limits": {"seven_day": {"used_percentage": 3}}}, tt.DEFAULTS
    ).plain
    assert out.startswith("7d:")
    assert "5h" not in out


def test_absent_rate_limits_render_nothing(tt):
    assert tt.render_rate_limits({}, tt.DEFAULTS) is None


# ── tokens & duration ─────────────────────────────────────────────────────────


@pytest.mark.parametrize(
    ("n", "expected"),
    [
        (0, "0"),
        (999, "999"),
        (1_500, "1.5k"),
        (9_900, "9.9k"),
        (165_000, "165k"),
        (1_200_000, "1.2M"),
    ],
)
def test_token_formatting(tt, n, expected):
    assert tt.fmt_tokens(n) == expected


@pytest.mark.parametrize(
    ("seconds", "expected"),
    [(5, "5s"), (59, "59s"), (60, "1m"), (3_599, "59m"), (3_600, "1h00m"), (8_100, "2h15m")],
)
def test_duration_formatting(tt, seconds, expected):
    assert tt.fmt_duration(seconds) == expected


def test_session_start_skips_entries_without_a_timestamp(tt, tmp_path):
    stamp = datetime.now(timezone.utc) - timedelta(minutes=8)
    transcript = tmp_path / "t.jsonl"
    transcript.write_text(
        "\n".join(
            [
                json.dumps({"type": "meta"}),
                "{ not json",
                json.dumps({"timestamp": stamp.isoformat().replace("+00:00", "Z")}),
            ]
        ),
        encoding="utf-8",
    )
    assert tt.session_start(str(transcript)).replace(microsecond=0) == stamp.replace(microsecond=0)


def test_missing_transcript_renders_nothing(tt):
    assert tt.render_duration({"transcript_path": "/nope/absent.jsonl"}, tt.DEFAULTS) is None
