"""The Codex-native backend owns one value in config.toml and nothing else."""

from __future__ import annotations

import os

import pytest
import tomlkit

from telltales_cli import codex_settings


def test_install_plan_creates_the_native_preset(tmp_path):
    path = tmp_path / "config.toml"

    outcome, doc = codex_settings.plan_install(path)

    assert outcome == "install"
    assert tuple(doc["tui"]["status_line"]) == codex_settings.NATIVE_ITEMS
    assert not path.exists()


def test_install_is_idempotent(tmp_path):
    path = tmp_path / "config.toml"
    _, doc = codex_settings.plan_install(path)
    codex_settings.write_atomic(path, doc)

    assert codex_settings.plan_install(path)[0] == "already"
    assert codex_settings.registered(path)


def test_a_foreign_native_line_is_never_claimed(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text('[tui]\nstatus_line = ["model"]\n', encoding="utf-8")

    assert codex_settings.plan_install(path)[0] == "foreign"
    assert codex_settings.plan_uninstall(path)[0] == "foreign"
    assert '["model"]' in path.read_text(encoding="utf-8")


def test_force_changes_only_the_status_line(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text(
        '# keep me\nmodel = "gpt-test"\n\n[tui]\n'
        'theme = "dracula" # also keep me\nstatus_line = ["model"]\n',
        encoding="utf-8",
    )

    doc = codex_settings.force_install(path)
    codex_settings.write_atomic(path, doc)
    body = path.read_text(encoding="utf-8")

    assert "# keep me" in body
    assert "# also keep me" in body
    assert 'model = "gpt-test"' in body
    assert 'theme = "dracula"' in body
    assert tuple(tomlkit.parse(body)["tui"]["status_line"]) == codex_settings.NATIVE_ITEMS


def test_uninstall_removes_only_our_key(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text('[tui]\ntheme = "dracula"\n', encoding="utf-8")
    doc = codex_settings.force_install(path)
    codex_settings.write_atomic(path, doc)

    outcome, doc = codex_settings.plan_uninstall(path)
    codex_settings.write_atomic(path, doc)

    parsed = tomlkit.parse(path.read_text(encoding="utf-8"))
    assert outcome == "remove"
    assert parsed["tui"]["theme"] == "dracula"
    assert "status_line" not in parsed["tui"]


def test_uninstall_removes_the_empty_table_it_created(tmp_path):
    path = tmp_path / "config.toml"
    _, doc = codex_settings.plan_install(path)
    codex_settings.write_atomic(path, doc)

    _, doc = codex_settings.plan_uninstall(path)

    assert "tui" not in doc


def test_a_corrupt_file_is_not_overwritten(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text("[tui\n", encoding="utf-8")

    try:
        codex_settings.plan_install(path)
    except tomlkit.exceptions.ParseError:
        pass
    else:
        raise AssertionError("corrupt TOML was accepted")

    assert path.read_text(encoding="utf-8") == "[tui\n"


@pytest.mark.skipif(os.name == "nt", reason="Windows has no POSIX permission bits")
def test_write_keeps_the_existing_mode(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text("", encoding="utf-8")
    path.chmod(0o640)
    _, doc = codex_settings.plan_install(path)

    codex_settings.write_atomic(path, doc)

    assert path.stat().st_mode & 0o777 == 0o640
