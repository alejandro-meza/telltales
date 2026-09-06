"""The config chain: layers merge, lowest priority first.

A project that turns one section off must keep the user's global preferences
for the other eight — replacing the whole config with the first file found is
the bug this suite exists to prevent.
"""

from __future__ import annotations

import pytest

yaml = pytest.importorskip("yaml")


@pytest.fixture
def layers(tt, tmp_path, monkeypatch, isolated_home):
    """The three on-disk layers, isolated from the developer's real files.

    The sibling layer keys off the module's `__file__`, so it is redirected
    into `tmp_path` rather than resolving to the repo's own telltales.yaml.
    """
    script_dir = tmp_path / "opt"
    script_dir.mkdir()
    monkeypatch.setattr(tt, "__file__", str(script_dir / "telltales.py"))

    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)

    def write(path, payload):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(yaml.dump(payload), encoding="utf-8")

    return {
        "sibling": script_dir / "telltales.yaml",
        "home": isolated_home / ".claude" / "telltales.yaml",
        "project": project / ".claude" / "telltales.yaml",
        "project_dir": str(project),
        "write": write,
    }


def sections(cfg):
    return cfg["sections"]


def test_no_files_yields_defaults(tt, layers):
    assert tt.load_config(layers["project_dir"]) == tt.DEFAULTS


def test_project_layer_overrides_only_its_own_keys(tt, layers):
    """The regression this change is about."""
    layers["write"](layers["home"], {"sections": {"duration": False, "skills": False}})
    layers["write"](layers["project"], {"sections": {"codex": False}})

    got = sections(tt.load_config(layers["project_dir"]))

    assert got["codex"] is False  # from the project layer
    assert got["duration"] is False  # the global preference survives
    assert got["skills"] is False
    assert got["handoff"] is True  # untouched by either layer


def test_project_beats_home_for_the_same_key(tt, layers):
    layers["write"](layers["home"], {"sections": {"codex": False}})
    layers["write"](layers["project"], {"sections": {"codex": True}})
    assert sections(tt.load_config(layers["project_dir"]))["codex"] is True


def test_home_beats_sibling(tt, layers):
    layers["write"](layers["sibling"], {"sections": {"kimi": True}})
    layers["write"](layers["home"], {"sections": {"kimi": False}})
    assert sections(tt.load_config(layers["project_dir"]))["kimi"] is False


def test_env_var_beats_every_file(tt, layers, tmp_path, monkeypatch):
    override = tmp_path / "elsewhere.yaml"
    layers["write"](override, {"sections": {"model": False}})
    layers["write"](layers["home"], {"sections": {"model": True}})
    layers["write"](layers["project"], {"sections": {"model": True}})
    monkeypatch.setenv(tt.CONFIG_ENV_VAR, str(override))

    assert sections(tt.load_config(layers["project_dir"]))["model"] is False


def test_no_project_dir_skips_the_project_layer(tt, layers):
    layers["write"](layers["project"], {"sections": {"codex": False}})
    assert sections(tt.load_config())["codex"] is True


def test_candidate_order_is_lowest_priority_first(tt, layers):
    monkeypatch_free = tt._config_candidates(layers["project_dir"])
    assert monkeypatch_free == [layers["sibling"], layers["home"], layers["project"]]


@pytest.mark.parametrize(
    "body",
    [
        "sections: {codex: [unclosed",  # malformed YAML
        "- just\n- a list\n",  # valid YAML, wrong shape
        "",  # empty file
    ],
)
def test_an_unusable_layer_is_skipped_not_fatal(tt, layers, body):
    layers["write"](layers["home"], {"sections": {"duration": False}})
    layers["project"].write_text(body, encoding="utf-8")

    got = sections(tt.load_config(layers["project_dir"]))

    assert got["duration"] is False  # the good layer still applies
    assert got["codex"] is True


def test_an_oversized_layer_is_skipped(tt, layers):
    layers["project"].write_text("# padding\n" * tt.MAX_CONFIG_BYTES, encoding="utf-8")
    assert tt.load_config(layers["project_dir"]) == tt.DEFAULTS


def test_a_missing_layer_is_not_an_error(tt, layers):
    assert tt._read_config(layers["project"]) is None


def test_defaults_are_not_mutated_by_a_layer(tt, layers):
    layers["write"](layers["project"], {"sections": {"codex": False}})
    tt.load_config(layers["project_dir"])
    assert tt.DEFAULTS["sections"]["codex"] is True


def test_main_applies_the_project_layer(tt, layers, monkeypatch, capsys):
    """End to end: the project's own file must reach the rendered line."""
    import io
    import json

    layers["write"](layers["project"], {"sections": {"model": False}})
    payload = {
        "cwd": layers["project_dir"],
        "workspace": {"project_dir": layers["project_dir"]},
        "model": {"display_name": "Claude Opus 5"},
    }
    monkeypatch.setattr("sys.stdin", io.StringIO(json.dumps(payload)))

    assert tt.main([]) == 0
    assert "Opus 5" not in capsys.readouterr().out


def test_read_config_survives_a_missing_pyyaml(tt, layers, monkeypatch):
    """Without `yaml`, `_read_config` returns None — it must not raise.

    The `except` clause names `yaml.YAMLError`, so before the guard the missing
    import raised `NameError` *while handling* the original exception. Nothing
    upstream can catch that: it comes out of the error handler itself.
    """
    layers["write"](layers["project"], {"sections": {"codex": False}})
    monkeypatch.setattr(tt, "_YAML_OK", False)
    # The flag alone is not the failure: `yaml` has to be genuinely gone from
    # the module globals, which is what an install without pyyaml looks like.
    monkeypatch.delattr(tt, "yaml", raising=False)

    assert tt._read_config(layers["project"]) is None
    assert tt.load_config(layers["project_dir"]) is tt.DEFAULTS
