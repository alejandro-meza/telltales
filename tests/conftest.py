"""Shared fixtures.

`telltales.py` is a single file at the repo root, so it is imported by path
rather than as an installed package. This keeps the tests honest about what
actually ships.
"""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent


def _load_module():
    spec = importlib.util.spec_from_file_location("telltales", ROOT / "telltales.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules["telltales"] = module
    spec.loader.exec_module(module)
    return module


@pytest.fixture(scope="session")
def tt():
    return _load_module()


@pytest.fixture(autouse=True)
def clear_caches(tt):
    for cached in (tt.enabled_plugins, tt.installed_plugins):
        cached.cache_clear()
    yield
    for cached in (tt.enabled_plugins, tt.installed_plugins):
        cached.cache_clear()


@pytest.fixture
def isolated_home(tmp_path, monkeypatch):
    """A throwaway $HOME so tests never read the developer's real settings."""
    home = tmp_path / "home"
    (home / ".claude").mkdir(parents=True)
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setattr(Path, "home", classmethod(lambda cls: home))
    return home


@pytest.fixture
def project(tmp_path):
    """An empty project directory with a `.claude/` subtree."""
    root = tmp_path / "project"
    (root / ".claude").mkdir(parents=True)
    return root


def write_json(path: Path, payload: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload), encoding="utf-8")


def payload(**overrides) -> dict:
    """A minimal, valid stdin payload."""
    data = {
        "cwd": "/tmp/project",
        "workspace": {"project_dir": "/tmp/project"},
        "model": {"display_name": "Claude Opus 5"},
    }
    data.update(overrides)
    return data
