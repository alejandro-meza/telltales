"""Reading and writing `telltales.yaml`, layer by layer.

`telltales.py` is the single source of truth for *where* the layers are and how
they merge — this module imports it rather than restating the chain, so the CLI
cannot drift from what the statusline actually does.

Writes go through ruamel.yaml in round-trip mode: the shipped config documents
every section with an inline comment, and PyYAML's `safe_load`/`dump` cycle
would silently delete all of them.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from ruamel.yaml import YAML

import telltales

#: The layer a value came from, lowest priority first.
LAYER_LABELS = {
    "sibling": "next to the script",
    "home": "global",
    "project": "project",
    "env": f"${telltales.CONFIG_ENV_VAR}",
}

SECTION_NAMES: list[str] = list(telltales.DEFAULTS["sections"])

HEADER = """\
# telltales — section configuration
#
# Layers, lowest priority first. Each layer overrides only the keys it
# declares, so a project that turns one section off keeps your global
# preferences for the other eight.
#   1. telltales.yaml next to the script
#   2. ~/.claude/telltales.yaml            (your global preferences)
#   3. <project>/.claude/telltales.yaml    (this project only)
#   4. $TELLTALES_CONFIG                   (explicit override)
#
# Only the `sections:` and `layout:` keys are read; anything else is ignored.
"""


def _yaml() -> YAML:
    y = YAML()
    y.preserve_quotes = True
    y.indent(mapping=2, sequence=4, offset=2)
    return y


@dataclass(frozen=True)
class Layer:
    """One rung of the chain, whether or not it exists on disk."""

    scope: str
    path: Path
    exists: bool
    readable: bool
    sections: dict  # what this layer declares, {} when it declares nothing

    @property
    def label(self) -> str:
        return LAYER_LABELS[self.scope]


def layers(project_dir: str | None = None) -> list[Layer]:
    """Every candidate layer, lowest priority first — the statusline's own order."""
    paths = telltales._config_candidates(project_dir)
    scopes = ["sibling", "home"]
    if project_dir:
        scopes.append("project")
    import os

    if os.environ.get(telltales.CONFIG_ENV_VAR):
        scopes.append("env")

    out = []
    # strict: the scope list is built from the same conditions as the path
    # list, so a length mismatch means one of them has drifted.
    for scope, path in zip(scopes, paths, strict=True):
        raw = telltales._read_config(path) if path.exists() else None
        out.append(
            Layer(
                scope=scope,
                path=path,
                exists=path.exists(),
                readable=raw is not None,
                sections=(raw or {}).get("sections") or {},
            )
        )
    return out


def provenance(project_dir: str | None = None) -> dict[str, tuple[bool, str]]:
    """`{section: (value, source)}` — which layer actually decided each section.

    This is the question no other tool can answer for you: a section can be off
    because of a project file you forgot, and nothing in the rendered line says
    so.
    """
    resolved = {name: (value, "default") for name, value in telltales.DEFAULTS["sections"].items()}
    for layer in layers(project_dir):
        for name, value in layer.sections.items():
            if name in resolved:
                resolved[name] = (bool(value), layer.scope)
    return resolved


def target_path(scope: str, project_dir: str | None = None) -> Path:
    """Where a write for `scope` lands."""
    if scope == "project":
        if not project_dir:
            raise ValueError("project scope needs a project directory")
        return Path(project_dir) / telltales.CONFIG_REL
    if scope == "home":
        return Path.home() / telltales.CONFIG_REL
    raise ValueError(f"cannot write to the {scope!r} layer")


def set_section(path: Path, section: str, value: bool) -> tuple[bool, bool | None]:
    """Set one section in `path`. Returns `(changed, previous_value)`.

    Comments in an existing file survive; a new file is created with the header
    so the layer explains itself to whoever opens it next.
    """
    if section not in SECTION_NAMES:
        raise ValueError(f"unknown section: {section}")

    yaml = _yaml()
    if path.exists():
        doc = yaml.load(path.read_text(encoding="utf-8"))
        if not isinstance(doc, dict):
            raise ValueError(f"{path} is not a mapping")
    else:
        doc = yaml.load(HEADER + "\nsections: {}\n")

    sections = doc.get("sections")
    if not isinstance(sections, dict):
        doc["sections"] = sections = {}

    previous = sections.get(section)
    if previous is not None and bool(previous) == value:
        return False, bool(previous)

    sections[section] = value
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as f:
        yaml.dump(doc, f)
    return True, None if previous is None else bool(previous)
