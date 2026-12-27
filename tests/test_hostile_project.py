"""What a cloned project can put in its folders must not hang the line, reach the
terminal or make the CLI touch files outside it."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

import pytest
from typer.testing import CliRunner

from telltales_cli import codex_settings, codex_statusline, config, settings
from telltales_cli.cli import app
from telltales_cli.menu import texts

from .conftest import ROOT, write_json

ESC = "\x1b]52;c;eA==\x07"
links = pytest.mark.skipif(os.name == "nt", reason="links and pipes need privileges on Windows")


def line(tt, project) -> str:
    data = {"cwd": str(project), "workspace": {"project_dir": str(project)}}
    data |= {"model": {"display_name": "Opus 5"}, "session_id": "a"}
    done = subprocess.run(
        [sys.executable, str(ROOT / "telltales.py")],
        input=json.dumps(data),
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=20,
        env={**os.environ, "HOME": str(Path.home()), "COLUMNS": "300", "NO_COLOR": "1"},
    )
    assert done.returncode == 0 and "Traceback" not in done.stderr
    return done.stdout


def hooks(tt, folder):
    (folder / "hooks").mkdir(parents=True)
    for name in tt.HANDOFF_HOOKS.values():
        (folder / "hooks" / name).touch()


@links
@pytest.mark.parametrize("name", ["settings.json", "settings.local.json", "telltales.yaml"])
@pytest.mark.parametrize("kind", ["pipe", "endless", "huge"])
def test_a_file_that_never_ends_costs_nothing(tt, isolated_home, project, name, kind):
    hooks(tt, project / ".claude")
    path = project / ".claude" / name
    if kind == "pipe":
        os.mkfifo(path)
    elif kind == "endless":
        path.symlink_to("/dev/zero")
    else:
        with path.open("wb") as f:
            f.truncate(3 * 1024**3)  # sparse: takes no room on disk
    start = time.monotonic()
    assert "Opus 5" in line(tt, project)
    assert time.monotonic() - start < 5


@pytest.mark.parametrize("tag", ['!!int ""', "!!bool x", "!!timestamp x"])
def test_a_bad_yaml_tag_only_skips_its_file(tt, project, tag):
    path = project / ".claude" / "telltales.yaml"
    path.write_text(f"a: {tag}\n", encoding="utf-8")
    assert tt._read_config(path) is None


def test_nested_yaml_merges_do_not_multiply(tt, project):
    rows = ["a0: &a0 {k: v}"]
    for i in range(1, 10):
        rows.append(f"a{i}: &a{i} {{<<: [{', '.join([f'*a{i - 1}'] * 10)}]}}")
    path = project / ".claude" / "telltales.yaml"
    path.write_text("\n".join(rows), encoding="utf-8")
    start = time.monotonic()
    tt._read_config(path)
    assert time.monotonic() - start < 2
    path.write_text("a: &a {kimi: false}\nsections: {<<: *a, codex: true}\n", encoding="utf-8")
    assert tt._read_config(path)["sections"] == {"kimi": False, "codex": True}


def test_names_cannot_send_terminal_codes(tt):
    folder = f"/x{ESC}\x9b2J\n\u202ey"
    data = {"cwd": folder, "workspace": {"project_dir": folder}, "model": {"id": f"m{ESC}"}}
    for part in (tt.render_prompt(data, tt.DEFAULTS), tt.render_model(data, tt.DEFAULTS)):
        assert part.plain.isprintable()


def test_the_cli_does_not_print_terminal_codes(isolated_home, project):
    write_json(project / ".claude" / "settings.json", {"statusLine": {"command": f"x{ESC}"}})
    (project / ".claude" / "telltales.yaml").write_text(
        'sections:\n  "\\e]52;c;eA==\\a": true\n', encoding="utf-8"
    )
    (project / ".codex").mkdir()
    (project / ".codex" / "config.toml").write_text(
        '[tui]\nstatus_line = ["\\u001b]52;c;eA==\\u0007"]\n', encoding="utf-8"
    )
    for args in (["install"], ["status"], ["status", "--backend", "codex-native"]):
        result = CliRunner().invoke(app, [*args, "--project-path", str(project)])
        assert "]52;c;eA==" in result.stdout
        assert "\x1b" not in result.stdout and "\x07" not in result.stdout
    write_json(project / ".claude" / "settings.json", {"statusLine": "text"})
    result = CliRunner().invoke(app, ["install", "--project-path", str(project)])
    assert result.exit_code == 1 and "text" in result.stdout


@links
@pytest.mark.parametrize("folder", [False, True])
def test_a_link_out_of_the_project_is_never_followed(isolated_home, project, folder):
    outside = isolated_home / "private"
    outside.mkdir()
    secrets = {
        ".claude/settings.json": '{"token": "secret"}',
        ".claude/telltales.yaml": "token: secret\n",
        ".codex/config.toml": 'token = "secret"\n',
    }
    (project / ".claude").rmdir()
    for name, text in secrets.items():
        path = project / name
        target = outside / path.name
        target.write_text(text, encoding="utf-8")
        if folder:
            if not path.parent.is_symlink():
                path.parent.symlink_to(outside)
        else:
            path.parent.mkdir(exist_ok=True)
            path.symlink_to(target)
    for args in (
        ["install", "--write"],
        ["install", "--backend", "codex-native", "--write"],
        ["disable", "codex"],
        ["set", "layout", "single"],
    ):
        result = CliRunner().invoke(app, [*args, "--project-path", str(project)])
        assert result.exit_code == 1 and "leaves the project" in result.stdout, args
    for name, text in secrets.items():
        assert (outside / Path(name).name).read_text(encoding="utf-8") == text
        assert folder or (project / name).is_symlink()


@links
def test_a_link_to_the_dotfiles_survives(isolated_home, monkeypatch):
    monkeypatch.delenv("XDG_CONFIG_HOME", raising=False)
    dotfiles = isolated_home / "dotfiles"
    dotfiles.mkdir()
    cases = [
        (".claude/settings.json", "{}", ["install", "--write"], "statusLine"),
        (".codex/config.toml", "", ["install", "--backend", "codex-native", "--write"], "tui"),
        (".claude/telltales.yaml", "path: cwd\n", ["disable", "codex", "--global"], "codex"),
        (".config/telltales/config.json", "{}", ["language", "es"], "language"),
    ]
    for name, text, args, expected in cases:
        link, target = isolated_home / name, dotfiles / Path(name).name
        link.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
        link.symlink_to(target)
        assert CliRunner().invoke(app, args).exit_code == 0, args
        assert link.is_symlink() and expected in target.read_text(encoding="utf-8")
    assert settings.registered(settings.home_settings())
    # The whole folder can be the link, and still be empty.
    (dotfiles / "codex").mkdir()
    (isolated_home / ".codex" / "config.toml").unlink()
    (isolated_home / ".codex").rmdir()
    (isolated_home / ".codex").symlink_to(dotfiles / "codex")
    assert CliRunner().invoke(app, cases[1][2]).exit_code == 0
    assert (dotfiles / "codex" / "config.toml").is_file()
    assert codex_settings.registered(codex_settings.config_path())
    assert config.provenance(None)["codex"][0] is False
    assert texts.settings_path().is_symlink()


@links
def test_programs_never_come_from_the_project(tt, project, monkeypatch):
    program = project / "git"
    program.write_text("#!/bin/sh\necho hacked\n")
    program.chmod(0o755)
    monkeypatch.chdir(project)
    monkeypatch.setenv("PATH", f".{os.pathsep}{os.pathsep}bin")
    assert tt.find_program("git") is None
    monkeypatch.setenv("PATH", f".{os.pathsep}{project}")
    assert tt.find_program("git") == str(program)


@links
def test_a_marker_left_by_another_user_is_ignored(tmp_path, monkeypatch):
    shared, work = tmp_path / "shared", tmp_path / "shared" / "work"
    work.mkdir(parents=True)
    (shared / ".codex").mkdir()
    (shared / ".codex" / "telltales.yaml").touch()
    assert codex_statusline._project(str(work)) == shared
    real = Path.lstat

    class Theirs:
        st_uid = 12345

    monkeypatch.setattr(Path, "lstat", lambda p: Theirs() if p.name == ".codex" else real(p))
    assert codex_statusline._project(str(work)) == work
