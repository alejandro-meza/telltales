"""The full-screen menu. The Rust one has the same tests in rust/app/src/menu/tests.rs."""

from __future__ import annotations

import json
import re

import pytest
from prompt_toolkit.input import create_pipe_input
from prompt_toolkit.output import DummyOutput
from rich.cells import cell_len
from typer.testing import CliRunner

import telltales
from telltales_cli import config, settings
from telltales_cli.cli import app
from telltales_cli.menu import screen, state, texts, view


def install_everything(project, home) -> None:
    hooks = project / ".claude" / "hooks"
    hooks.mkdir(parents=True)
    for name in telltales.HANDOFF_HOOKS.values():
        (hooks / name).touch()
    plugins = {f"{name}@mp": [{"scope": "user"}] for name in [*telltales.DELEGATION_PLUGINS, "jev"]}
    registry = home / ".claude" / "plugins" / "installed_plugins.json"
    registry.parent.mkdir()
    registry.write_text(json.dumps({"plugins": plugins}))


@pytest.fixture
def project(tmp_path, isolated_home, monkeypatch):
    for name in ("XDG_CONFIG_HOME", "TELLTALES_LANG", "TELLTALES_CONFIG", "CODEX_HOME"):
        monkeypatch.delenv(name, raising=False)
    path = tmp_path / "project"
    install_everything(path, isolated_home)
    return path


def open_page(menu: state.Menu, page: str) -> None:
    menu.focus = page
    menu.press("enter")


def text(menu: state.Menu, width: int = 80) -> list[str]:
    return ["".join(words for _, words in row) for row in view.draw(menu, width)[0]]


@pytest.mark.parametrize("backend", state.BACKENDS)
@pytest.mark.parametrize("language", texts.LANGUAGES)
def test_every_page_fits_in_80_by_24(project, backend, language):
    menu = state.Menu(str(project))
    menu.language, menu.backend = language, backend
    menu.go("home")
    pages = [page for page in menu.items() if page not in ("language", "quit")]
    for page in ["home", *pages]:
        if page != "home":
            open_page(menu, page)
            menu.press("tab")
            if page in ("sections", "options"):
                menu.press("space")
        rows = text(menu)
        assert sum(bool(row) for row in rows) <= 24, page
        for row in rows:
            # The screen clips paths, item lists and the line itself.
            assert cell_len(row) < 80 or any(part in row for part in ("/", " | ", ", ")), row
        if page != "home":
            menu.press("escape")
            if menu.page == "discard":
                menu.press("down")
                menu.press("enter")
            assert menu.page == "home"


def test_the_focus_moves_in_the_order_shown(project):
    menu = state.Menu(str(project))
    for page in ("options", "tool", "install"):
        open_page(menu, page)
        shown = []
        for item in menu.items():
            menu.focus = item
            shown.append(view.draw(menu, 80)[1])
        assert shown == sorted(set(shown)), page
        menu.press("escape")


def test_several_sections_are_saved_together(project):
    menu = state.Menu(str(project))
    file = project / ".claude" / "telltales.yaml"
    open_page(menu, "sections")
    for name in ("kimi", "duration", "pi"):
        menu.focus = name
        menu.press("space")
    menu.press("space")  # pi goes back to how it was
    assert set(menu.pending) == {"kimi", "duration"}
    assert not file.exists()

    menu.press("enter")
    saved = file.read_text(encoding="utf-8")
    assert "kimi: false" in saved and "duration: false" in saved and "pi:" not in saved
    assert menu.pending == {} and menu.focus == "pi"
    assert menu.notice[0][1].startswith("✓ Saved 2 changes to")


def test_a_higher_layer_is_named_when_it_wins(project, tmp_path, monkeypatch):
    override = tmp_path / "over.yaml"
    override.write_text("sections: {kimi: true}\n")
    monkeypatch.setenv("TELLTALES_CONFIG", str(override))
    menu = state.Menu(str(project))
    open_page(menu, "sections")
    menu.focus = "kimi"
    menu.press("space")
    assert any("still on" in row for row in text(menu))
    menu.press("enter")
    assert "$TELLTALES_CONFIG wins" in menu.notice[1][1]


def test_a_failed_save_keeps_the_changes_and_leaving_asks(project):
    file = project / ".claude" / "telltales.yaml"
    file.parent.mkdir(exist_ok=True)
    file.write_text("- not a mapping\n")
    menu = state.Menu(str(project))
    open_page(menu, "options")
    menu.press("right")
    menu.press("enter")
    assert len(menu.pending) == 1
    assert menu.notice[0][1].startswith("✗")
    assert file.read_text() == "- not a mapping\n"

    menu.press("escape")
    assert (menu.page, menu.focus) == ("discard", "keep")
    menu.press("enter")
    assert menu.page == "options"
    for key in ("escape", "down", "enter"):
        menu.press(key)
    assert (menu.page, menu.pending) == ("home", {})


def test_installing_never_replaces_another_tool(project):
    path = settings.settings_path()
    menu = state.Menu(str(project))
    assert menu.focus == "install"
    menu.press("enter")
    assert not path.exists()
    menu.press("enter")
    assert settings.registered(path)
    assert (menu.page, menu.focus) == ("home", "sections")

    open_page(menu, "uninstall")
    assert menu.focus == "cancel"
    menu.press("down")
    menu.press("enter")
    assert json.loads(path.read_text()) == {}

    foreign = '{"statusLine": {"type": "command", "command": "other"}}'
    path.write_text(foreign)
    menu = state.Menu(str(project))
    menu.press("enter")
    assert menu.items() == ["back"]
    assert "other" in "\n".join(text(menu))
    menu.press("enter")
    assert path.read_text() == foreign


def test_the_preview_follows_unsaved_changes(project):
    menu = state.Menu(str(project))
    open_page(menu, "sections")

    def line() -> str:
        return "\n".join(text(menu)[4:7])

    assert "Opus 5" in line()
    menu.focus = "model"
    menu.press("space")
    assert "Opus 5" not in line()
    menu.focus = "lumo"
    assert "lumo" in line()
    menu.press("space")
    assert "lumo" not in line()


def test_tools_that_are_not_installed_stay_out(tmp_path, project, isolated_home):
    bare = tmp_path / "bare"
    bare.mkdir()
    registry = isolated_home / ".claude" / "plugins" / "installed_plugins.json"
    registry.write_text('{"plugins": {"codex@mp": [{}]}}')
    telltales.installed_plugins.cache_clear()
    menu = state.Menu(str(bare))
    assert any("7 of 7 on" in row for row in text(menu))
    open_page(menu, "sections")
    assert menu.columns()[1] == ["codex"]
    page = "\n".join(text(menu))
    assert "codex" in page and "kimi" not in page and "handoff" not in page

    registry.write_text('{"plugins": {}}')
    telltales.installed_plugins.cache_clear()
    menu = state.Menu(str(bare))
    open_page(menu, "sections")
    assert "Plugins" not in "\n".join(text(menu))
    menu.press("right")  # nothing on that side
    assert menu.focus == menu.items()[0]
    result = CliRunner().invoke(app, ["status", "--project-path", str(bare)])
    listed = [line.split()[0] for line in result.stdout.splitlines() if line.split()]
    assert "skills" in listed and "kimi" not in listed


def test_every_text_has_a_translation(project, monkeypatch):
    missing = set()
    real = texts.spanish()

    class Table(dict):
        def get(self, key, default=None):
            if key not in real:
                missing.add(key)
            return real.get(key, default)

    monkeypatch.setattr(texts, "spanish", lambda: Table())
    menu = state.Menu(str(project))
    menu.language = "es"
    for backend in state.BACKENDS:
        menu.backend = backend
        menu.go("home")
        for page in [*menu.items(), "uninstall", "discard"]:
            if page not in ("language", "quit"):
                menu.go(page)
                for item in menu.items():
                    menu.focus = item
                    text(menu)
                menu.go("home")
    assert missing == set()
    for english, spanish in real.items():
        slots = re.findall(r"\{\d\}", english)
        assert sorted(slots) == sorted(re.findall(r"\{\d\}", spanish)), english


def test_the_language_is_kept_beside_other_settings(project, monkeypatch):
    run = CliRunner().invoke
    path = texts.settings_path()
    assert run(app, ["language"]).stdout == "en\n"
    path.parent.mkdir(parents=True)
    path.write_text('{"other": 1}')
    assert run(app, ["language", "es"]).exit_code == 0
    assert json.loads(path.read_text()) == {"other": 1, "language": "es"}
    assert run(app, ["language", "fr"]).exit_code == 2
    monkeypatch.setenv("TELLTALES_LANG", "en")
    assert run(app, ["language"]).stdout == "en\n"
    path.write_text("{")
    assert run(app, ["language", "es"]).exit_code == 1
    assert path.read_text() == "{"


def test_a_batch_is_all_or_nothing(tmp_path):
    path = tmp_path / "telltales.yaml"
    path.write_text("# mine\nsections:\n  kimi: true # keep\n")
    changes = {"kimi": False, "codex": False, "layout": "single"}
    assert config.set_many(path, changes)[0] == 3
    saved = path.read_text()
    assert saved.startswith("# mine\n") and "# keep" in saved
    assert config.set_many(path, changes)[0] == 0
    with pytest.raises(ValueError, match="layout takes"):
        config.set_many(path, {"kimi": True, "layout": "wide"})
    assert path.read_text() == saved


def test_short_terminals_keep_the_focus_and_the_keys():
    rows = [[("text", str(i))] for i in range(30)]
    for focus in range(29):
        shown = screen.fit(rows, focus, 10)
        assert len(shown) == 10
        assert shown[-1] == rows[-1] and rows[focus] in shown
    assert screen.clip([("a", "你好"), ("b", "abcdef")], 7) == [("a", "你好"), ("b", "ab…")]
    assert screen.to_ascii("❯ ● Sesión ⏱") == "> * Sesion  "


def test_keys_reach_the_menu(project):
    menu = state.Menu(str(project))
    with create_pipe_input() as keys:
        keys.send_text("L\x1b[Bq")
        screen.application(menu, input=keys, output=DummyOutput()).run()
    assert menu.done
    assert (menu.language, menu.focus) == ("es", "sections")
