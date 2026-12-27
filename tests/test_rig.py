"""Plugin enablement, workspace identity and the skills counter — the three
things that must key off `project_dir` rather than the cwd.
"""

from __future__ import annotations

import hashlib
import json

import pytest

from .conftest import payload, write_json

GREY = {"disabled": "grey"}

# ── enablement chain ──────────────────────────────────────────────────────────


def test_project_settings_override_global(tt, isolated_home, project):
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": True}})
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": False}})
    assert tt.is_plugin_enabled(str(project), "codex") is False


def test_project_can_enable_what_the_global_does_not(tt, isolated_home, project):
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {}})
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"kimi@mp": True}})
    assert tt.is_plugin_enabled(str(project), "kimi") is True


def test_kilo_enablement_reads_the_kilo_key(tt, isolated_home, project):
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"kilo@mp": True}})
    assert tt.is_plugin_enabled(str(project), "kilo") is True


def test_api_enablement_reads_the_api_key(tt, isolated_home, project):
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"api@mp": True}})
    assert tt.is_plugin_enabled(str(project), "api") is True


def test_cline_enablement_reads_the_cline_key(tt, isolated_home, project):
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"cline@mp": True}})
    assert tt.is_plugin_enabled(str(project), "cline") is True


@pytest.mark.parametrize("plugin", ["lumo", "pi", "agy"])
def test_new_fleet_plugin_enablement_reads_its_own_key(tt, isolated_home, project, plugin):
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {f"{plugin}@mp": True}})
    assert tt.is_plugin_enabled(str(project), plugin) is True


def test_marketplace_can_be_renamed_without_breaking_detection(tt, isolated_home, project):
    write_json(
        isolated_home / ".claude" / "settings.json",
        {"enabledPlugins": {"codex@some-brand-new-marketplace": True}},
    )
    assert tt.is_plugin_enabled(str(project), "codex") is True


def test_malformed_settings_are_skipped_not_fatal(tt, isolated_home, project):
    (isolated_home / ".claude" / "settings.json").write_text("{ not json", encoding="utf-8")
    write_json(project / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": True}})
    assert tt.is_plugin_enabled(str(project), "codex") is True


# ── workspace identity ────────────────────────────────────────────────────────


def test_state_dir_mirrors_the_plugins_through_a_symlink(tt, tmp_path):
    """Slug from the path as given, hash from its realpath — as state.mjs does."""
    real = tmp_path / "real" / "my-repo"
    real.mkdir(parents=True)
    link = tmp_path / "alias"
    link.symlink_to(real)

    digest = hashlib.sha256(str(real).encode()).hexdigest()[:16]
    assert tt.state_dir_name(str(link)) == f"alias-{digest}"
    assert tt.state_dir_name(str(real)) == f"my-repo-{digest}"


def test_state_dir_slug_is_filesystem_safe(tt):
    assert " " not in tt.state_dir_name("/tmp/my project (v2)")
    assert tt.state_dir_name("/").startswith("workspace-")


def test_workspace_root_falls_back_to_project_dir_not_cwd(tt, tmp_path):
    """Without a git repo, descending into a subdirectory must not change the
    workspace identity."""
    root = tmp_path / "no-git"
    (root / "sub" / "deep").mkdir(parents=True)
    data = {"cwd": str(root / "sub" / "deep"), "workspace": {"project_dir": str(root)}}
    assert tt.workspace_root(data) == tt.workspace_root(
        {"cwd": str(root), "workspace": {"project_dir": str(root)}}
    )


def test_workspace_root_keeps_a_symlinked_project_dir_as_given(tt, tmp_path):
    """Outside git the plugins slug the alias, so telltales must not resolve it."""
    real = tmp_path / "real" / "no-git"
    real.mkdir(parents=True)
    link = tmp_path / "alias"
    link.symlink_to(real)
    data = {"cwd": str(link), "workspace": {"project_dir": str(link)}}
    assert tt.workspace_root(data) == str(link)


# ── last job ──────────────────────────────────────────────────────────────────


def _state_file(tt, home, data_dir, data):
    root = home / ".claude" / "plugins" / "data" / data_dir / "state"
    path = root / tt.state_dir_name(tt.workspace_root(data)) / "state.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    return path


def test_newest_job_wins_regardless_of_array_order(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "codex-openai-codex", data).write_text(
        json.dumps(
            {
                "jobs": [
                    {"status": "failed", "createdAt": "2020-01-01T00:00:00Z"},
                    {"status": "completed", "createdAt": "2026-08-12T10:00:00Z"},
                ]
            }
        ),
        encoding="utf-8",
    )
    assert tt.latest_job_status("codex-openai-codex", data) == "completed"


def test_disabled_plugin_ignores_stale_job_state(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "codex-openai-codex", data).write_text(
        json.dumps({"jobs": [{"status": "failed"}]}), encoding="utf-8"
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": False}})
    assert str(tt.render_delegation("codex", data, GREY).style) == tt.STYLE_DISABLED


def test_kilo_newest_job_wins_regardless_of_array_order(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "kilo-kilo-plugin-cc", data).write_text(
        json.dumps(
            {
                "jobs": [
                    {"status": "failed", "createdAt": "2020-01-01T00:00:00Z"},
                    {"status": "completed", "createdAt": "2026-08-12T10:00:00Z"},
                ]
            }
        ),
        encoding="utf-8",
    )
    assert tt.latest_job_status("kilo-kilo-plugin-cc", data) == "completed"


def test_kilo_disabled_plugin_ignores_stale_job_state(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "kilo-kilo-plugin-cc", data).write_text(
        json.dumps({"jobs": [{"status": "failed"}]}), encoding="utf-8"
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"kilo@mp": False}})
    assert str(tt.render_delegation("kilo", data, GREY).style) == tt.STYLE_DISABLED


def test_api_newest_job_wins_regardless_of_array_order(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "api-api-plugin-cc", data).write_text(
        json.dumps(
            {
                "jobs": [
                    {"status": "failed", "createdAt": "2020-01-01T00:00:00Z"},
                    {"status": "running", "createdAt": "2026-10-28T10:00:00Z"},
                ]
            }
        ),
        encoding="utf-8",
    )
    assert tt.latest_job_status("api-api-plugin-cc", data) == "running"


def test_api_disabled_plugin_ignores_stale_job_state(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "api-api-plugin-cc", data).write_text(
        json.dumps({"jobs": [{"status": "failed"}]}), encoding="utf-8"
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"api@mp": False}})
    assert str(tt.render_delegation("api", data, GREY).style) == tt.STYLE_DISABLED


def test_cline_newest_job_wins_regardless_of_array_order(tt, isolated_home, tmp_path):
    # cline-plugin-cc stamps updatedAt on every upsert and prunes by it.
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "cline-cline-plugin-cc", data).write_text(
        json.dumps(
            {
                "jobs": [
                    {"status": "completed", "updatedAt": "2020-01-01T00:00:00Z"},
                    {"status": "cancelled", "updatedAt": "2026-12-03T10:00:00Z"},
                ]
            }
        ),
        encoding="utf-8",
    )
    assert tt.latest_job_status("cline-cline-plugin-cc", data) == "cancelled"


def test_cline_disabled_plugin_ignores_stale_job_state(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "cline-cline-plugin-cc", data).write_text(
        json.dumps({"jobs": [{"status": "failed"}]}), encoding="utf-8"
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"cline@mp": False}})
    assert str(tt.render_delegation("cline", data, GREY).style) == tt.STYLE_DISABLED


def test_cline_sits_in_the_rig_after_api(tt):
    sections = [name for name, _ in tt.SECTIONS]
    rig = dict(tt.BLOCKS)["rig"]
    assert sections.index("cline") == sections.index("api") + 1
    assert rig.index("cline") == rig.index("api") + 1
    assert tt.DEFAULTS["sections"]["cline"] is True


NEW_FLEET = [
    ("lumo", "lumo-lumo-plugin-cc"),
    ("pi", "pi-pi-plugin-cc"),
    ("agy", "agy-antigravity-agy"),
]


def _failed_job(tt, isolated_home, tmp_path, data_dir):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, data_dir, data).write_text(
        json.dumps({"jobs": [{"status": "failed"}]}), encoding="utf-8"
    )
    return data


@pytest.mark.parametrize("label, data_dir", NEW_FLEET)
def test_new_fleet_plugin_reads_its_data_dir_when_enabled(
    tt, isolated_home, tmp_path, label, data_dir
):
    # Data dirs are `<plugin>-<marketplace>`; the marketplace is not the plugin.
    data = _failed_job(tt, isolated_home, tmp_path, data_dir)
    assert tt.DELEGATION_PLUGINS[label]["data_dir"] == data_dir
    write_json(
        isolated_home / ".claude" / "settings.json",
        {"enabledPlugins": {f"{label}@whatever": True}},
    )
    assert str(tt.render_delegation(label, data).style) == "bold red"


@pytest.mark.parametrize("label, data_dir", NEW_FLEET)
def test_new_fleet_plugin_goes_grey_when_disabled(tt, isolated_home, tmp_path, label, data_dir):
    data = _failed_job(tt, isolated_home, tmp_path, data_dir)
    write_json(
        isolated_home / ".claude" / "settings.json", {"enabledPlugins": {f"{label}@mp": False}}
    )
    assert str(tt.render_delegation(label, data, GREY).style) == tt.STYLE_DISABLED


@pytest.mark.parametrize(
    "status, style",
    [
        ("cancelling", "bold yellow"),
        ("timeout", "bold red"),
        ("interrupted", "magenta"),
        ("abandoned", "magenta"),
    ],
)
def test_statuses_added_by_agy_and_lumo_are_not_unknown(tt, status, style):
    assert tt.STATUS_STYLES[status] == style


def test_new_fleet_plugins_sit_in_the_rig_after_cline(tt):
    sections = [name for name, _ in tt.SECTIONS]
    rig = dict(tt.BLOCKS)["rig"]
    for offset, name in enumerate(("lumo", "pi", "agy"), start=1):
        assert sections.index(name) == sections.index("cline") + offset
        assert rig.index(name) == rig.index("cline") + offset
        assert tt.DEFAULTS["sections"][name] is True


def test_unknown_status_is_visibly_unknown(tt, isolated_home, tmp_path):
    """A status this version does not know must not degrade into idle."""
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    _state_file(tt, isolated_home, "codex-openai-codex", data).write_text(
        json.dumps({"jobs": [{"status": "timed_out"}]}), encoding="utf-8"
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": True}})
    style = str(tt.render_delegation("codex", data).style)
    assert style == tt.STYLE_UNKNOWN
    assert style != tt.STYLE_IDLE


# ── skills ────────────────────────────────────────────────────────────────────


def test_local_skills_survive_descending_into_a_subdirectory(tt, isolated_home, project):
    skill = project / ".claude" / "skills" / "one" / "SKILL.md"
    skill.parent.mkdir(parents=True)
    skill.write_text("x", encoding="utf-8")
    (project / "sub" / "deep").mkdir(parents=True)

    at_root = tt.render_skills(
        payload(cwd=str(project), workspace={"project_dir": str(project)}), tt.DEFAULTS
    ).plain
    in_sub = tt.render_skills(
        payload(cwd=str(project / "sub" / "deep"), workspace={"project_dir": str(project)}),
        tt.DEFAULTS,
    ).plain
    assert at_root == in_sub == "skills:G0 L1 +0"


def test_disabled_plugins_do_not_contribute_skills(tt, isolated_home, project):
    install = isolated_home / "plugins" / "ghost" / "skills" / "a"
    install.mkdir(parents=True)
    (install / "SKILL.md").write_text("x", encoding="utf-8")
    write_json(
        isolated_home / ".claude" / "plugins" / "installed_plugins.json",
        {"plugins": {"ghost@mp": [{"installPath": str(install.parent.parent)}]}},
    )
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"ghost@mp": False}})
    assert tt.plugin_skill_dirs(str(project)) == []


def test_disabled_plugins_are_hidden_by_default(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": True}})
    shown = [name for name, _ in tt.render_sections(data, dict(tt.DEFAULTS))]
    assert "codex" in shown
    for hidden in ("kimi", "kilo", "api", "cline", "lumo", "pi", "agy", "jev"):
        assert hidden not in shown


def test_grey_shows_the_installed_plugins_that_are_off(tt, isolated_home, tmp_path):
    data = {"cwd": str(tmp_path), "workspace": {"project_dir": str(tmp_path)}}
    write_json(
        isolated_home / ".claude" / "plugins" / "installed_plugins.json",
        {"plugins": {"kimi@mp": [{"scope": "user"}], "jev@mp": [{"scope": "user"}], "pi@mp": []}},
    )
    # Enabled by a shared project file, but never installed on this machine.
    write_json(isolated_home / ".claude" / "settings.json", {"enabledPlugins": {"codex@mp": True}})
    shown = {name for name, _ in tt.render_sections(data, {**tt.DEFAULTS, **GREY})}
    assert {"kimi", "jev"} <= shown
    assert not {"codex", "pi", "lumo", "handoff"} & shown


@pytest.mark.parametrize("registry", [None, "{ broken", "[]", '{"plugins": []}'])
def test_without_a_registry_the_settings_say_what_is_installed(
    tt, isolated_home, tmp_path, registry
):
    path = isolated_home / ".claude" / "plugins" / "installed_plugins.json"
    if registry is not None:
        path.parent.mkdir()
        path.write_text(registry, encoding="utf-8")
    write_json(
        isolated_home / ".claude" / "settings.json",
        {"enabledPlugins": {"codex@mp": True, "kimi@mp": False}},
    )
    assert tt.installed_plugins(str(tmp_path)) == {"codex", "kimi"}
