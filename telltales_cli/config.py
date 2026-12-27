"""Reading and writing `telltales.yaml`, layer by layer.

`telltales.py` is the single source of truth for *where* the layers are and how
they merge — this module imports it rather than restating the chain, so the CLI
cannot drift from what the statusline actually does.

Writes go through ruamel.yaml in round-trip mode: the shipped config documents
every section with an inline comment, and PyYAML's `safe_load`/`dump` cycle
would silently delete all of them.
"""

from __future__ import annotations

import io
from dataclasses import dataclass
from pathlib import Path

from ruamel.yaml import YAML
from ruamel.yaml.error import YAMLError

import telltales

from . import settings

#: The layer a value came from, lowest priority first.
LAYER_LABELS = {
    "sibling": "next to the script",
    "home": "global",
    "project": "project",
    "env": f"${telltales.CONFIG_ENV_VAR}",
}

SECTION_NAMES: list[str] = list(telltales.DEFAULTS["sections"])


def installed_sections(project: str) -> list[str]:
    """The sections worth showing: a tool that is not installed has nothing to set."""
    return [name for name in SECTION_NAMES if telltales.section_installed(name, project)]


#: The options that sit beside `sections:`, and the values each takes. Both
#: come from the statusline, so a new option is editable here the moment it
#: is declared there.
OPTIONS: dict[str, tuple[str, ...]] = telltales.OPTIONS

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
# Only `sections:` and the options beside it are read; anything else is
# ignored.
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
    options: dict  # the non-section keys it declares, same convention

    @property
    def label(self) -> str:
        return LAYER_LABELS[self.scope]


#: Changes that are not on disk yet: the layer they are for, and the values.
Draft = tuple[str, dict]


def layers(project_dir: str | None = None, draft: Draft | None = None) -> list[Layer]:
    """Every candidate layer, lowest priority first — the statusline's own order.

    With a `draft`, its layer declares what it would after saving.
    """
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
        sections = dict((raw or {}).get("sections") or {})
        options = {k: v for k, v in (raw or {}).items() if k in OPTIONS}
        if draft and draft[0] == scope:
            for key, value in draft[1].items():
                (sections if isinstance(value, bool) else options)[key] = value
        out.append(
            Layer(
                scope=scope,
                path=path,
                exists=path.exists(),
                readable=raw is not None,
                sections=sections,
                options=options,
            )
        )
    return out


def provenance(
    project_dir: str | None = None, draft: Draft | None = None
) -> dict[str, tuple[bool, str]]:
    """`{section: (value, source)}` — which layer actually decided each section.

    This is the question no other tool can answer for you: a section can be off
    because of a project file you forgot, and nothing in the rendered line says
    so.
    """
    resolved = {name: (value, "default") for name, value in telltales.DEFAULTS["sections"].items()}
    for layer in layers(project_dir, draft):
        for name, value in layer.sections.items():
            if name in resolved:
                resolved[name] = (bool(value), layer.scope)
    return resolved


def option_provenance(
    project_dir: str | None = None, draft: Draft | None = None
) -> dict[str, tuple[str, str]]:
    """`{option: (value, source)}` — which layer decided each one.

    The last layer to declare an option wins, exactly as the merge does. A word
    the statusline does not recognise is not an error to it — `option()` reads
    it as the default — so a layer declaring one is reported as deciding
    nothing, which is what will actually render.
    """
    resolved = {name: (values[0], "default") for name, values in OPTIONS.items()}
    for layer in layers(project_dir, draft):
        for name, value in layer.options.items():
            if name in resolved:
                resolved[name] = (value, layer.scope)
    return {
        name: (value, source) if value in OPTIONS[name] else (OPTIONS[name][0], "default")
        for name, (value, source) in resolved.items()
    }


def target_path(scope: str, project_dir: str | None = None) -> Path:
    """Where a write for `scope` lands."""
    if scope == "project":
        if not project_dir:
            raise ValueError("project scope needs a project directory")
        return Path(project_dir) / telltales.CONFIG_REL
    if scope == "home":
        return Path.home() / telltales.CONFIG_REL
    raise ValueError(f"cannot write to the {scope!r} layer")


def _load(yaml: YAML, path: Path):
    """The document to edit, and its line ends. A new file starts with the header, so
    the layer explains itself to whoever opens it next."""
    if not path.exists():
        return yaml.load(HEADER + "\nsections: {}\n"), "\n"
    text = telltales.read_file(path, telltales.MAX_CONFIG_BYTES).decode("utf-8")
    try:
        doc = yaml.load(text.replace("\r\n", "\n"))
    except YAMLError as exc:
        raise ValueError(f"{path}: {exc}") from exc
    if not isinstance(doc, dict):
        raise ValueError(f"{path} is not a mapping")
    return doc, "\r\n" if "\r\n" in text else "\n"


def _validate(key: str, value: bool | str) -> None:
    if isinstance(value, bool):
        if key not in SECTION_NAMES:
            raise ValueError(f"unknown section: {key}")
    elif key not in OPTIONS:
        raise ValueError(f"unknown option: {key}")
    elif value not in OPTIONS[key]:
        raise ValueError(f"{key} takes {' or '.join(OPTIONS[key])}, not {value!r}")


def _edit(doc, key: str, value: bool | str) -> tuple[bool, bool | str | None]:
    """Change one key of the document. Returns `(changed, previous_value)`."""
    holder = doc
    if isinstance(value, bool):
        if not isinstance(doc.get("sections"), dict):
            doc["sections"] = {}
        holder = doc["sections"]
    previous = holder.get(key)
    if previous is not None:
        previous = type(value)(previous)
    if previous == value:
        return False, previous
    holder[key] = value
    return True, previous


def set_many(
    path: Path, changes: dict[str, bool | str], project: str | None = None
) -> tuple[int, dict]:
    """Apply several changes with a single write: all of them or none.

    Returns how many were different in the file, and the previous values. Comments
    in an existing file survive. `project` is the one `path` belongs to, if any.
    """
    path = settings.follow(path, project)
    for key, value in changes.items():
        _validate(key, value)
    yaml = _yaml()
    doc, line_end = _load(yaml, path)
    results = {key: _edit(doc, key, value) for key, value in changes.items()}
    changed = sum(different for different, _ in results.values())
    if changed:
        text = io.StringIO()
        yaml.dump(doc, text)
        settings.replace_text(path, text.getvalue().replace("\n", line_end))
    return changed, {key: previous for key, (_, previous) in results.items()}


def set_section(
    path: Path, section: str, value: bool, project: str | None = None
) -> tuple[bool, bool | None]:
    """Set one section in `path`. Returns `(changed, previous_value)`."""
    changed, previous = set_many(path, {section: bool(value)}, project)
    return changed > 0, previous[section]


def set_option(
    path: Path, key: str, value: str, project: str | None = None
) -> tuple[bool, str | None]:
    """Set one option in `path`. Returns `(changed, previous_value)`."""
    changed, previous = set_many(path, {key: str(value)}, project)
    return changed > 0, previous[key]
