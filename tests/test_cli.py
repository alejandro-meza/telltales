"""The management CLI: layer provenance, comment-preserving writes, and the
rules that keep `settings.json` safe.

The statusline's own guarantees are asserted elsewhere. What matters here is
that the CLI never damages something the user did not hand it: a foreign
`statusLine` survives, a commented config keeps its comments, and nothing is
written without `--write`.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

pytest.importorskip("typer")
pytest.importorskip("ruamel.yaml")

from typer.testing import CliRunner

from telltales_cli import codex_settings, config, settings
from telltales_cli.cli import app

runner = CliRunner()


@pytest.fixture
def commented_config(tmp_path):
    """A project config carrying an inline comment on every section."""
    path = tmp_path / "project" / ".claude" / "telltales.yaml"
    path.parent.mkdir(parents=True)
    path.write_text(
        "# header comment\nsections:\n"
        "  codex: true        # delegation plugin\n"
        "  duration: true     # session duration\n",
        encoding="utf-8",
    )
    return path


# ── config layers ─────────────────────────────────────────────────────────────


def test_provenance_names_the_deciding_layer(tmp_path, isolated_home):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    (isolated_home / ".claude" / "telltales.yaml").write_text("sections: {duration: false}\n")
    (project / ".claude" / "telltales.yaml").write_text("sections: {codex: false}\n")

    resolved = config.provenance(str(project))

    assert resolved["codex"] == (False, "project")
    assert resolved["duration"] == (False, "home")
    assert resolved["handoff"][1] in ("default", "sibling")


def test_the_layers_survive_a_missing_pyyaml(tmp_path, isolated_home, monkeypatch):
    """The CLI reads layers through `telltales._read_config`, not `load_config`.

    `pyyaml` is installed with the distribution, but the statusline treats it as
    optional and someone can always end up without it. When that happens the
    CLI must degrade to defaults, the way the rendered line does — not abort
    with a traceback the moment any config file exists on disk.
    """
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    (isolated_home / ".claude" / "telltales.yaml").write_text("sections: {codex: false}\n")
    (project / ".claude" / "telltales.yaml").write_text("sections: {duration: false}\n")
    # `config.telltales` and not a fresh `import telltales`: conftest loads the
    # statusline by path and puts *that* object in sys.modules, so the two are
    # different modules and patching the wrong one silently does nothing.
    monkeypatch.setattr(config.telltales, "_YAML_OK", False)
    monkeypatch.delattr(config.telltales, "yaml", raising=False)

    chain = config.layers(str(project))
    assert [layer.sections for layer in chain] == [{}] * len(chain)
    assert all(source == "default" for _value, source in config.provenance(str(project)).values())

    result = runner.invoke(app, ["--plain", "status", "--project-path", str(project)])
    assert result.exit_code == 4
    assert "Traceback" not in result.output


def test_set_section_preserves_comments(commented_config):
    changed, previous = config.set_section(commented_config, "duration", False)
    body = commented_config.read_text(encoding="utf-8")

    assert changed is True
    assert previous is True
    assert "# header comment" in body
    assert "# session duration" in body
    assert "# delegation plugin" in body
    assert "duration: false" in body


def test_set_section_is_idempotent(commented_config):
    assert config.set_section(commented_config, "codex", True) == (False, True)


def test_set_section_creates_a_documented_file(tmp_path):
    path = tmp_path / ".claude" / "telltales.yaml"
    config.set_section(path, "kimi", False)
    body = path.read_text(encoding="utf-8")

    assert "kimi: false" in body
    assert body.lstrip().startswith("#")  # explains itself to the next reader


def test_set_section_rejects_an_unknown_name(tmp_path):
    with pytest.raises(ValueError):
        config.set_section(tmp_path / "c.yaml", "nope", True)


# ── settings.json ─────────────────────────────────────────────────────────────


def test_install_plan_outcomes(tmp_path):
    path = tmp_path / "settings.json"
    assert settings.plan_install(path)[0] == "install"

    path.write_text(json.dumps({"statusLine": settings.desired_entry()}))
    assert settings.plan_install(path)[0] == "already"

    path.write_text(json.dumps({"statusLine": {"type": "command", "command": "python3 /x.py"}}))
    assert settings.plan_install(path)[0] == "foreign"


def test_command_runs_the_interpreter_running_the_cli(monkeypatch):
    monkeypatch.setattr(settings, "_windows", lambda: False)
    monkeypatch.setattr(sys, "executable", "/opt/tools/telltales/bin/python")

    command = settings.command_for("/opt/my tools/telltales.py")

    assert command == "/opt/tools/telltales/bin/python '/opt/my tools/telltales.py'"


def test_windows_command_survives_git_bash_and_cmd(monkeypatch):
    monkeypatch.setattr(settings, "_windows", lambda: True)
    monkeypatch.setattr(sys, "executable", r"C:\Program Files\Python313\python.exe")

    command = settings.command_for(r"C:\Users\me\telltales.py")

    assert command == '"C:/Program Files/Python313/python.exe" "C:/Users/me/telltales.py"'


def test_a_foreign_statusline_survives_uninstall(tmp_path):
    path = tmp_path / "settings.json"
    foreign = {"type": "command", "command": "python3 /somebody/else.py"}
    path.write_text(json.dumps({"statusLine": foreign}))

    outcome, _ = settings.plan_uninstall(path)

    assert outcome == "foreign"
    assert json.loads(path.read_text())["statusLine"] == foreign


def test_write_preserves_every_other_key(tmp_path):
    path = tmp_path / "settings.json"
    original = {"model": "opus", "hooks": {"SessionStart": []}, "permissions": {"allow": []}}
    path.write_text(json.dumps(original))

    _, doc = settings.plan_install(path)
    settings.write_atomic(path, doc)
    written = json.loads(path.read_text())

    for key, value in original.items():
        assert written[key] == value
    assert written["statusLine"] == settings.desired_entry()


@pytest.mark.skipif(os.name == "nt", reason="Windows has no POSIX permission bits")
def test_write_keeps_the_existing_mode(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text("{}")
    path.chmod(0o640)
    settings.write_atomic(path, {"a": 1})
    assert path.stat().st_mode & 0o777 == 0o640


def test_a_corrupt_settings_file_is_not_overwritten(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text("{ not json")
    with pytest.raises(ValueError):
        settings.plan_install(path)
    assert path.read_text() == "{ not json"


# ── command surface ───────────────────────────────────────────────────────────


@pytest.mark.parametrize(
    ("command", "ours"),
    [
        ("python3 telltales.py", True),
        ("/usr/bin/python3 '/opt/my tools/telltales.py'", True),
        ('"C:/Python/python.exe" "C:/Users/me/telltales.py"', True),
        ("python3 -I telltales.py", True),
        ("/opt/telltales.py", True),
        ("other --wrap /opt/telltales.py", False),
        ("python3 other.py telltales.py", False),
        ("python3 other-telltales.py", False),
        ("python3 telltales.pyc", False),
    ],
)
def test_only_our_own_script_is_recognized(command, ours):
    assert settings.is_ours({"command": command}) is ours


def test_the_sweep_example_runs():
    script = Path(__file__).resolve().parents[1] / "examples" / "render.py"
    result = subprocess.run([sys.executable, script, "--sweep"], capture_output=True, check=False)
    assert result.returncode == 0, result.stderr


def test_tell_and_its_alias_share_an_entry_point():
    pyproject = (Path(__file__).resolve().parents[1] / "pyproject.toml").read_text("utf-8")
    assert 'tell = "telltales_cli.cli:app"\n' in pyproject
    assert 'telltales = "telltales_cli.cli:app"\n' in pyproject


def test_windows_line_ends_survive_an_edit(tmp_path):
    cases = [
        (settings, tmp_path / "settings.json", b'{\r\n  "a": 1\r\n}\r\n'),
        (codex_settings, tmp_path / "config.toml", b'# mine\r\nmodel = "x"\r\n'),
    ]
    for module, path, before in cases:
        path.write_bytes(before)
        module.write_atomic(path, module.plan_install(path)[1])
        module.write_atomic(path, module.plan_uninstall(path)[1])
        assert b"\r\r" not in path.read_bytes()
    assert path.read_bytes().startswith(b'# mine\r\nmodel = "x"\r\n')
    path = tmp_path / "telltales.yaml"
    path.write_bytes(b"# mine\r\nsections:\r\n  kimi: true # keep\r\n")
    config.set_section(path, "kimi", False)
    assert path.read_bytes() == b"# mine\r\nsections:\r\n  kimi: false # keep\r\n"


def test_version():
    result = runner.invoke(app, ["--version"])
    assert result.exit_code == 0
    assert "telltales" in result.stdout


def test_status_json_reports_sources(tmp_path, isolated_home):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    (project / ".claude" / "telltales.yaml").write_text("sections: {codex: false}\n")

    result = runner.invoke(app, ["status", "--json", "--project-path", str(project)])
    payload = json.loads(result.stdout)

    assert payload["sections"]["codex"] == {"enabled": False, "source": "project"}
    assert payload["registered"] is False


def test_disable_then_enable_round_trips(tmp_path, isolated_home):
    project = tmp_path / "project"
    project.mkdir()

    assert runner.invoke(app, ["disable", "kimi", "--project-path", str(project)]).exit_code == 0
    assert config.provenance(str(project))["kimi"] == (False, "project")

    assert runner.invoke(app, ["enable", "kimi", "--project-path", str(project)]).exit_code == 0
    assert config.provenance(str(project))["kimi"] == (True, "project")


def test_an_unknown_section_is_rejected(tmp_path):
    result = runner.invoke(app, ["enable", "nope", "--project-path", str(tmp_path)])
    assert result.exit_code == 2
    assert "unknown section" in result.stdout


def test_toggling_a_shadowed_section_warns(tmp_path, isolated_home, monkeypatch):
    """Writing the layer that loses is the mistake worth catching."""
    project = tmp_path / "project"
    project.mkdir()
    override = tmp_path / "override.yaml"
    override.write_text("sections: {codex: true}\n")
    monkeypatch.setenv("TELLTALES_CONFIG", str(override))

    result = runner.invoke(app, ["disable", "codex", "--project-path", str(project)])

    assert result.exit_code == 0
    assert "overrides this one" in result.stdout


def test_install_writes_nothing_without_write(tmp_path):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    path = project / ".claude" / "settings.json"
    path.write_text("{}")

    result = runner.invoke(app, ["install", "--project-path", str(project)])

    assert result.exit_code == 0
    assert "dry run" in result.stdout
    assert path.read_text() == "{}"


def test_install_refuses_a_foreign_statusline_without_force(tmp_path):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    path = project / ".claude" / "settings.json"
    path.write_text(json.dumps({"statusLine": {"type": "command", "command": "python3 /x.py"}}))

    result = runner.invoke(app, ["install", "--project-path", str(project), "--write"])

    assert result.exit_code == 1
    assert "--force" in result.stdout
    assert "/x.py" in path.read_text()


def test_codex_native_install_is_a_dry_run_by_default(tmp_path):
    project = tmp_path / "project"
    project.mkdir()
    path = project / ".codex" / "config.toml"

    result = runner.invoke(
        app, ["install", "--backend", "codex-native", "--project-path", str(project)]
    )

    assert result.exit_code == 0
    assert "dry run" in result.output
    assert not path.exists()


def test_codex_native_install_status_and_uninstall(tmp_path):
    project = tmp_path / "project"
    project.mkdir()
    common = ["--backend", "codex-native", "--project-path", str(project)]

    installed = runner.invoke(app, ["install", *common, "--write"])
    status = runner.invoke(app, ["status", *common, "--json"])
    removed = runner.invoke(app, ["uninstall", *common, "--write"])

    assert installed.exit_code == 0
    assert json.loads(status.output)["items"] == list(codex_settings.NATIVE_ITEMS)
    assert json.loads(status.output)["registered"] is True
    assert removed.exit_code == 0
    assert not codex_settings.registered(project / ".codex" / "config.toml")


def test_codex_native_install_refuses_a_foreign_list(tmp_path):
    project = tmp_path / "project"
    path = project / ".codex" / "config.toml"
    path.parent.mkdir(parents=True)
    path.write_text('[tui]\nstatus_line = ["model"]\n', encoding="utf-8")

    result = runner.invoke(
        app,
        ["install", "--backend", "codex-native", "--project-path", str(project), "--write"],
    )

    assert result.exit_code == 1
    assert "--force" in result.output
    assert '["model"]' in path.read_text(encoding="utf-8")


def test_unknown_backend_is_rejected(tmp_path):
    result = runner.invoke(app, ["install", "--backend", "other", "--project-path", str(tmp_path)])
    assert result.exit_code == 2
    assert "unknown backend" in result.output


# ── logo ──────────────────────────────────────────────────────────────────────


def test_the_inline_fallback_matches_the_shipped_resource():
    from telltales_cli import logo

    assert logo.display_logo() == logo._FALLBACK
    lines = logo._FALLBACK.splitlines()
    assert len(lines) == 3
    assert len({len(line) for line in lines}) == 1  # padded to equal width


def test_the_logo_gradient_runs_through_the_palette():
    from telltales_cli import logo

    text = logo.build_logo_text(logo.display_logo())
    styles = [style for _, _, style in text.spans]
    columns = len(logo.display_logo().splitlines()[0])

    assert styles[0] == f"bold {logo.COLORS[0]}"
    assert styles[columns - 1] == f"bold {logo.COLORS[-1]}"
    assert len(set(styles)) == columns


# ── human-readable surfaces ───────────────────────────────────────────────────


def test_status_names_the_layer_for_a_human(tmp_path, isolated_home):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    (project / ".claude" / "telltales.yaml").write_text("sections: {codex: false}\n")

    result = runner.invoke(app, ["--plain", "status", "--project-path", str(project)])

    assert "codex" in result.stdout
    assert "not registered" in result.stdout


def test_install_write_registers_and_is_idempotent(tmp_path):
    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    path = project / ".claude" / "settings.json"
    path.write_text(json.dumps({"model": "opus"}))

    first = runner.invoke(app, ["install", "--project-path", str(project), "--write"])
    doc = json.loads(path.read_text())

    assert first.exit_code == 0
    assert doc["model"] == "opus"
    assert doc["statusLine"] == settings.desired_entry()

    second = runner.invoke(app, ["install", "--project-path", str(project), "--write"])
    assert "already registered" in second.stdout


def test_the_menu_falls_back_to_a_numbered_prompt(monkeypatch, capsys):
    from telltales_cli import interactive

    monkeypatch.setattr("builtins.input", lambda *_: "2")

    choice = interactive._choose("pick", [("a", "first"), ("b", "second")])

    assert choice == "b"
    assert "1. first" in capsys.readouterr().out


def test_the_prompts_carry_no_question_mark(monkeypatch, capsys):
    from telltales_cli import interactive

    monkeypatch.setattr("builtins.input", lambda *_a: "")

    interactive._choose("Pick one", [("a", "first"), ("b", "second")])

    out = capsys.readouterr().out
    assert out.startswith(f"{interactive.QMARK} Pick one")
    assert "?" not in out


def test_the_menu_returns_after_status(tmp_path, isolated_home, monkeypatch, capsys):
    """Status must not end the session.

    `status` reports through its exit code, raised as a `typer.Exit` — which
    derives from RuntimeError, not SystemExit. Suppressing only SystemExit let
    it escape the loop, and click terminated the process right after the first
    status: every menu action after it was unreachable.
    """
    from telltales_cli import interactive

    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    monkeypatch.chdir(project)

    answers = iter(["status", "status", "quit"])
    monkeypatch.setattr(interactive, "_choose", lambda *_a, **_k: next(answers))

    assert interactive.menu(plain=True) == 0
    # Both runs happened: the loop survived the first one.
    assert capsys.readouterr().out.count("statusLine") == 2
    assert next(answers, None) is None


def test_the_menu_exits_cleanly_on_eof(monkeypatch):
    from telltales_cli import interactive

    def refuse(*_):
        raise EOFError

    monkeypatch.setattr("builtins.input", refuse)
    assert interactive.menu(plain=True) == 0


# ── options ───────────────────────────────────────────────────────────────────


def test_set_option_preserves_comments(commented_config):
    changed, previous = config.set_option(commented_config, "path", "cwd")
    body = commented_config.read_text(encoding="utf-8")

    assert (changed, previous) == (True, None)
    assert "# header comment" in body
    assert "# delegation plugin" in body
    assert "path: cwd" in body


def test_set_option_is_idempotent(commented_config):
    config.set_option(commented_config, "layout", "single")
    assert config.set_option(commented_config, "layout", "single") == (False, "single")


def test_set_option_creates_a_documented_file(tmp_path):
    path = tmp_path / ".claude" / "telltales.yaml"
    config.set_option(path, "path", "cwd")
    body = path.read_text(encoding="utf-8")

    assert "path: cwd" in body
    assert body.lstrip().startswith("#")


def test_set_option_rejects_an_unknown_key(tmp_path):
    with pytest.raises(ValueError):
        config.set_option(tmp_path / "c.yaml", "colour", "red")


def test_set_option_rejects_a_value_the_statusline_cannot_read(tmp_path):
    with pytest.raises(ValueError):
        config.set_option(tmp_path / "c.yaml", "path", "sideways")


def test_option_provenance_names_the_deciding_layer(tmp_path, isolated_home):
    project = tmp_path / "project"
    config.set_option(isolated_home / ".claude" / "telltales.yaml", "path", "cwd")
    config.set_option(project / ".claude" / "telltales.yaml", "layout", "single")

    resolved = config.option_provenance(str(project))
    assert resolved["path"] == ("cwd", "home")
    assert resolved["layout"] == ("single", "project")


def test_an_unreadable_option_value_reports_as_the_default(tmp_path, isolated_home):
    """The statusline reads a bad word as the default; provenance must agree."""
    project = tmp_path / "project"
    path = project / ".claude" / "telltales.yaml"
    path.parent.mkdir(parents=True)
    path.write_text("path: sideways\n", encoding="utf-8")

    assert config.option_provenance(str(project))["path"] == ("project", "default")


def test_set_command_round_trips(tmp_path, isolated_home):
    project = tmp_path / "project"
    project.mkdir()

    assert runner.invoke(app, ["set", "path", "cwd", "--project-path", str(project)]).exit_code == 0
    assert config.option_provenance(str(project))["path"] == ("cwd", "project")

    runner.invoke(app, ["set", "path", "project", "--project-path", str(project)])
    assert config.option_provenance(str(project))["path"] == ("project", "project")


def test_set_command_rejects_an_unknown_option(tmp_path):
    result = runner.invoke(app, ["set", "colour", "red", "--project-path", str(tmp_path)])
    assert result.exit_code == 2
    assert "unknown option" in result.output


def test_set_command_rejects_an_unknown_value(tmp_path):
    result = runner.invoke(app, ["set", "path", "sideways", "--project-path", str(tmp_path)])
    assert result.exit_code == 2
    assert "project or cwd" in result.output


def test_setting_a_shadowed_option_warns(tmp_path, isolated_home, monkeypatch):
    """Writing the global layer while the project layer overrides it."""
    project = tmp_path / "project"
    config.set_option(project / ".claude" / "telltales.yaml", "path", "cwd")
    monkeypatch.chdir(project)

    result = runner.invoke(app, ["set", "path", "project", "--global"])
    assert "still renders as cwd" in result.output


def test_status_json_reports_the_options(tmp_path, isolated_home):
    project = tmp_path / "project"
    config.set_option(project / ".claude" / "telltales.yaml", "layout", "single")

    result = runner.invoke(app, ["status", "--json", "--project-path", str(project)])
    payload = json.loads(result.output)
    assert payload["options"]["layout"] == {"value": "single", "source": "project"}
    assert "layout" in payload["layers"][-1]["declares"]


def test_the_options_menu_writes_the_chosen_value(tmp_path, isolated_home, monkeypatch):
    """Menu, option, value, scope — then the same write the `set` command does."""
    from telltales_cli import interactive

    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    monkeypatch.chdir(project)

    answers = iter(["options", "path", "cwd", "project", "quit"])
    monkeypatch.setattr(interactive, "_choose", lambda *_a, **_k: next(answers))

    assert interactive.menu(plain=True) == 0
    assert config.option_provenance(str(project))["path"] == ("cwd", "project")
    assert next(answers, None) is None


def test_backing_out_of_the_options_menu_writes_nothing(tmp_path, isolated_home, monkeypatch):
    from telltales_cli import interactive

    project = tmp_path / "project"
    (project / ".claude").mkdir(parents=True)
    monkeypatch.chdir(project)

    answers = iter(["options", "path", "__back", "quit"])
    monkeypatch.setattr(interactive, "_choose", lambda *_a, **_k: next(answers))

    assert interactive.menu(plain=True) == 0
    assert not (project / ".claude" / "telltales.yaml").exists()
