"""The handoff telltale distinguishes four independent conditions:
installed / registered / present / fresh — the last two for *this* session's
state, `.handoff/claude-<session id>.md`.
"""

from __future__ import annotations

import json
from datetime import datetime, timedelta

import pytest


def install_scripts(project, tt):
    hooks = project / ".claude" / "hooks"
    hooks.mkdir(parents=True, exist_ok=True)
    for name in tt.HANDOFF_HOOKS.values():
        (hooks / name).write_text("# stub", encoding="utf-8")


def register_hooks(project, tt, filename="settings.local.json", scripts=None):
    scripts = scripts or tt.HANDOFF_HOOKS
    hooks = {
        event: [{"hooks": [{"command": f"python3 .claude/hooks/{script}"}]}]
        for event, script in scripts.items()
    }
    (project / ".claude" / filename).write_text(json.dumps({"hooks": hooks}), encoding="utf-8")


SESSION = "3f2a9c1e-7b4d-4e8a-9f10-2c5d6e7f8a9b"


def state_file(project, session=SESSION):
    return project / ".handoff" / f"claude-{session}.md"


def write_state(project, body: str, session=SESSION):
    path = state_file(project, session)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(body, encoding="utf-8")


def write_mark(project, when: datetime, session=SESSION):
    write_state(project, f"# Handoff\n\n_Última actualización: {when:%Y-%m-%d %H:%M}_\n", session)


def activate(project, tt):
    install_scripts(project, tt)
    register_hooks(project, tt)


def test_absent_when_scripts_missing(tt, project):
    assert tt.handoff_state(project, SESSION) == tt.STATE_ABSENT


def test_without_the_kit_the_section_is_hidden_unless_grey_is_asked_for(tt, project):
    data = {"workspace": {"project_dir": str(project)}, "session_id": SESSION}
    assert tt.render_handoff(data, tt.DEFAULTS) is None
    segment = tt.render_handoff(data, {"disabled": "grey"})
    assert (segment.plain, str(segment.style)) == ("handoff", tt.STYLE_DISABLED)
    install_scripts(project, tt)
    assert str(tt.render_handoff(data, tt.DEFAULTS).style) == tt.STYLE_IDLE


def test_unregistered_when_hooks_not_wired(tt, project):
    install_scripts(project, tt)
    assert tt.handoff_state(project, SESSION) == tt.STATE_UNREGISTERED


def test_registration_is_validated_by_command_content(tt, project):
    """Another plugin's SessionStart must not count as the kit's."""
    install_scripts(project, tt)
    register_hooks(project, tt, scripts={"SessionStart": "some_other_plugin.py"})
    assert tt.handoff_state(project, SESSION) == tt.STATE_UNREGISTERED


@pytest.mark.parametrize("filename", ["settings.local.json", "settings.json"])
def test_registration_read_from_either_settings_file(tt, project, filename):
    install_scripts(project, tt)
    register_hooks(project, tt, filename=filename)
    write_mark(project, datetime.now())
    assert tt.handoff_state(project, SESSION) == tt.STATE_FRESH


def test_missing_when_active_without_file(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    assert tt.handoff_state(project, SESSION) == tt.STATE_MISSING


def test_fresh_and_stale_across_the_threshold(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)

    write_mark(project, now - timedelta(minutes=tt.HANDOFF_STALE_MINUTES - 1))
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_FRESH

    write_mark(project, now - timedelta(minutes=tt.HANDOFF_STALE_MINUTES + 1))
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_STALE


def test_a_future_mark_is_unreadable_not_fresh(tt, project):
    """A future stamp describes no age — it betrays a skewed clock."""
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_mark(project, now + timedelta(hours=1))
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_UNREADABLE


def test_mtime_does_not_make_a_stale_handoff_fresh(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_mark(project, now - timedelta(days=3))  # file written just now
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_STALE


def test_unreadable_when_no_mark(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    write_state(project, "# Handoff\n\nno mark here\n")
    assert tt.handoff_state(project, SESSION) == tt.STATE_UNREADABLE


def test_mark_within_the_kits_scan_depth_is_found(tt, project):
    activate(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    filler = "\n".join(f"line {i}" for i in range(tt.HANDOFF_SCAN_LINES - 2))
    write_state(project, f"# Handoff\n{filler}\n_Última actualización: {now:%Y-%m-%d %H:%M}_\n")
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_FRESH


def test_mark_below_the_kits_scan_depth_is_not_read(tt, project):
    """The kit would not see it, so neither does the telltale."""
    activate(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    filler = "\n".join(f"line {i}" for i in range(tt.HANDOFF_SCAN_LINES))
    write_state(project, f"# Handoff\n{filler}\n_Última actualización: {now:%Y-%m-%d %H:%M}_\n")
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_UNREADABLE


def test_the_english_mark_is_not_the_kits(tt, project):
    activate(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_state(project, f"# Handoff\n\n_Last updated: {now:%Y-%m-%d %H:%M}_\n")
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_UNREADABLE


def test_an_impossible_date_is_skipped_like_the_kit_does(tt, project):
    activate(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_state(
        project,
        "# Handoff\n_Última actualización: 2026-13-40 99:99_\n"
        f"_Última actualización: {now:%Y-%m-%d %H:%M}_\n",
    )
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_FRESH


# ── One state per session ─────────────────────────────────────────────────────


def test_the_root_handoff_md_no_longer_counts(tt, project):
    """Since kit v0.33.0 the root file is not anybody's state."""
    activate(project, tt)
    (project / "HANDOFF.md").write_text(
        f"_Última actualización: {datetime.now():%Y-%m-%d %H:%M}_\n", encoding="utf-8"
    )
    assert tt.handoff_state(project, SESSION) == tt.STATE_MISSING


def test_the_legacy_state_is_not_this_sessions(tt, project):
    activate(project, tt)
    write_state(project, f"_Última actualización: {datetime.now():%Y-%m-%d %H:%M}_\n", "x")
    (state_file(project, "x")).rename(project / ".handoff" / "legacy.md")
    assert tt.handoff_state(project, SESSION) == tt.STATE_MISSING


def test_another_sessions_state_is_not_this_ones(tt, project):
    activate(project, tt)
    write_mark(project, datetime.now(), session="other-session")
    assert tt.handoff_state(project, SESSION) == tt.STATE_MISSING


@pytest.mark.parametrize("session", [None, "", 42, "../escape", "a/b", "id with space"])
def test_without_a_valid_session_id_there_is_no_state(tt, project, session):
    activate(project, tt)
    # Even a fresh file at the would-be path of a traversal must not be read.
    (project / "escape.md").write_text(
        f"_Última actualización: {datetime.now():%Y-%m-%d %H:%M}_\n", encoding="utf-8"
    )
    assert tt.handoff_state_path(project, session) is None
    assert tt.handoff_state(project, session) == tt.STATE_UNREADABLE


def test_render_reads_the_session_id_from_the_payload(tt, project):
    activate(project, tt)
    write_mark(project, datetime.now())
    data = {"session_id": SESSION, "workspace": {"project_dir": str(project)}}
    assert tt.render_handoff(data, {}).style == tt.HANDOFF_STYLES[tt.STATE_FRESH]


# ── The project's threshold ───────────────────────────────────────────────────


def write_config(project, payload):
    (project / ".claude" / "handoff.json").write_text(json.dumps(payload), encoding="utf-8")


def test_the_project_threshold_overrides_the_default(tt, project):
    activate(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_mark(project, now - timedelta(minutes=tt.HANDOFF_STALE_MINUTES + 30))
    write_config(project, {"sello": "0.34.0", "antiguedad": tt.HANDOFF_STALE_MINUTES + 60})
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_FRESH

    write_config(project, {"antiguedad": 10})
    write_mark(project, now - timedelta(minutes=11))
    assert tt.handoff_state(project, SESSION, now=now) == tt.STATE_STALE


@pytest.mark.parametrize(
    "content",
    [
        '{"antiguedad": true}',
        '{"antiguedad": 0}',
        '{"antiguedad": -5}',
        '{"antiguedad": "90"}',
        "[90]",
        "not json",
        '{"sello": "0.34.0"}',
    ],
)
def test_a_broken_threshold_falls_back_to_the_default(tt, project, content):
    (project / ".claude" / "handoff.json").write_text(content, encoding="utf-8")
    assert tt.handoff_stale_minutes(project) == tt.HANDOFF_STALE_MINUTES


def test_every_state_has_a_style(tt):
    states = {
        tt.STATE_ABSENT,
        tt.STATE_UNREGISTERED,
        tt.STATE_MISSING,
        tt.STATE_UNREADABLE,
        tt.STATE_STALE,
        tt.STATE_FRESH,
    }
    assert states <= set(tt.HANDOFF_STYLES)
