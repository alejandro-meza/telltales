"""The handoff telltale distinguishes four independent conditions:
installed / registered / present / fresh.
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


def write_mark(project, when: datetime):
    (project / "HANDOFF.md").write_text(
        f"# Handoff\n\n_Last updated: {when:%Y-%m-%d %H:%M}_\n", encoding="utf-8"
    )


def test_absent_when_scripts_missing(tt, project):
    assert tt.handoff_state(project) == tt.STATE_ABSENT


def test_unregistered_when_hooks_not_wired(tt, project):
    install_scripts(project, tt)
    assert tt.handoff_state(project) == tt.STATE_UNREGISTERED


def test_registration_is_validated_by_command_content(tt, project):
    """Another plugin's SessionStart must not count as the kit's."""
    install_scripts(project, tt)
    register_hooks(project, tt, scripts={"SessionStart": "some_other_plugin.py"})
    assert tt.handoff_state(project) == tt.STATE_UNREGISTERED


@pytest.mark.parametrize("filename", ["settings.local.json", "settings.json"])
def test_registration_read_from_either_settings_file(tt, project, filename):
    install_scripts(project, tt)
    register_hooks(project, tt, filename=filename)
    write_mark(project, datetime.now())
    assert tt.handoff_state(project) == tt.STATE_FRESH


def test_missing_when_active_without_file(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    assert tt.handoff_state(project) == tt.STATE_MISSING


def test_fresh_and_stale_across_the_threshold(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)

    write_mark(project, now - timedelta(minutes=tt.HANDOFF_STALE_MINUTES - 1))
    assert tt.handoff_state(project, now=now) == tt.STATE_FRESH

    write_mark(project, now - timedelta(minutes=tt.HANDOFF_STALE_MINUTES + 1))
    assert tt.handoff_state(project, now=now) == tt.STATE_STALE


def test_a_future_mark_is_unreadable_not_fresh(tt, project):
    """A future stamp describes no age — it betrays a skewed clock."""
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_mark(project, now + timedelta(hours=1))
    assert tt.handoff_state(project, now=now) == tt.STATE_UNREADABLE


def test_mtime_does_not_make_a_stale_handoff_fresh(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    write_mark(project, now - timedelta(days=3))  # file written just now
    assert tt.handoff_state(project, now=now) == tt.STATE_STALE


def test_unreadable_when_no_mark(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    (project / "HANDOFF.md").write_text("# Handoff\n\nno mark here\n", encoding="utf-8")
    assert tt.handoff_state(project) == tt.STATE_UNREADABLE


def test_mark_below_a_long_header_is_still_found(tt, project):
    install_scripts(project, tt)
    register_hooks(project, tt)
    now = datetime(2026, 8, 12, 12, 0)
    filler = "\n".join(f"line {i}" for i in range(12))
    (project / "HANDOFF.md").write_text(
        f"# Handoff\n{filler}\n_Last updated: {now:%Y-%m-%d %H:%M}_\n", encoding="utf-8"
    )
    assert tt.handoff_state(project, now=now) == tt.STATE_FRESH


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
