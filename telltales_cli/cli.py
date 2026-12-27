"""The `tell` command, also installed as `telltales`.

Declarations only: every command delegates to `config`, `settings` or
`interactive`. Keeping logic out of this file is what lets the tests exercise
the behaviour without going through Typer.
"""

from __future__ import annotations

import json as jsonlib
from pathlib import Path

import tomlkit
import typer

import telltales

from . import _ui, codex_settings, config, settings

app = typer.Typer(
    name="tell",
    help="Configure the telltales statusline: sections, layers and registration.",
    no_args_is_help=False,
    add_completion=False,
)

config_app = typer.Typer(help="Inspect the configuration layers.")
app.add_typer(config_app, name="config")

#: `status` reports through its exit code as well as its output, so a script
#: can branch without parsing anything.
EXIT_OK = 0
EXIT_NOT_REGISTERED = 3
EXIT_NO_YAML = 4

BACKENDS = ("claude", "codex-native")


def _backend(value: str) -> str:
    if value not in BACKENDS:
        _ui.fail(f"unknown backend: {value}")
        _ui.say(f"known: {', '.join(BACKENDS)}", "dim")
        raise typer.Exit(2)
    return value


def _project(project_path: str | None) -> str:
    return str(Path(project_path).resolve() if project_path else Path.cwd())


@app.callback(invoke_without_command=True)
def main(
    ctx: typer.Context,
    plain: bool = typer.Option(False, "--plain", help="No colour, no interactive menu."),
    version: bool = typer.Option(False, "--version", help="Print the version and exit."),
) -> None:
    _ui.PLAIN = plain
    if version:
        _ui.console.print(f"telltales {telltales.__version__}")
        raise typer.Exit(EXIT_OK)
    if ctx.invoked_subcommand is None:
        from .interactive import menu

        raise typer.Exit(menu(plain=plain))


@app.command()
def language(
    code: str = typer.Argument(None, metavar="[en|es]", help="The language to save."),
) -> None:
    """Show or change the language of the menu."""
    from .menu import texts

    if code is None:
        print(texts.current())
        return
    if code not in texts.LANGUAGES:
        _ui.fail(f"unknown language: {code}")
        _ui.say(f"known: {', '.join(texts.LANGUAGES)}", "dim")
        raise typer.Exit(2)
    try:
        texts.save(code)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        raise typer.Exit(1) from exc
    _ui.ok(f"menu language → {texts.LANGUAGES[code]}")
    if texts.override() not in (None, code):
        _ui.warn("but $TELLTALES_LANG overrides it.")


@app.command()
def status(
    json: bool = typer.Option(False, "--json", help="Machine-readable output."),
    project_path: str = typer.Option(None, "--project-path", help="Project to inspect."),
    backend: str = typer.Option("claude", "--backend", help="claude or codex-native."),
) -> None:
    """Which section is on, which layer decided it, and is the line registered."""
    backend = _backend(backend)
    project = _project(project_path)
    if backend == "codex-native":
        path = _settings_file(codex_settings.config_path, project_path)
        try:
            items = codex_settings.current_items(codex_settings.read_config(path))
        except (OSError, ValueError, tomlkit.exceptions.ParseError) as exc:
            _ui.fail(f"{path}: {exc}")
            raise typer.Exit(1) from exc
        registered = codex_settings.is_ours(items)
        if json:
            print(
                jsonlib.dumps(
                    {
                        "version": telltales.__version__,
                        "backend": backend,
                        "path": str(path),
                        "registered": registered,
                        "items": list(items) if items is not None else None,
                    },
                    indent=2,
                )
            )
        else:
            _ui.say(f"backend     {backend}")
            _ui.say(f"config      {path}")
            _ui.say(f"items       {', '.join(items) if items else '—'}")
            if registered:
                _ui.ok("native status line registered with Codex")
            elif items is None:
                _ui.warn(
                    "native status line not registered — run `tell install --backend codex-native`"
                )
            else:
                _ui.warn("Codex has a native status line that is not the Telltales preset")
        raise typer.Exit(EXIT_OK if registered else EXIT_NOT_REGISTERED)

    resolved = config.provenance(project)
    options = config.option_provenance(project)
    chain = config.layers(project)
    registered = settings.registered(settings.home_settings())

    if json:
        # Machine-readable output must not go through Rich: the console wraps at
        # the terminal width and would break a long path across two lines.
        print(
            jsonlib.dumps(
                {
                    "version": telltales.__version__,
                    "script": str(settings.script_path()),
                    "registered": registered,
                    "yaml": telltales._YAML_OK,
                    "sections": {n: {"enabled": v, "source": s} for n, (v, s) in resolved.items()},
                    "options": {n: {"value": v, "source": s} for n, (v, s) in options.items()},
                    "layers": [
                        {
                            "scope": layer.scope,
                            "path": str(layer.path),
                            "exists": layer.exists,
                            "readable": layer.readable,
                            "declares": sorted([*layer.sections, *layer.options]),
                        }
                        for layer in chain
                    ],
                },
                indent=2,
            )
        )
    else:
        _ui.say(f"script      {settings.script_path()}")
        _ui.say(f"project     {project}")
        _ui.console.print()

        t = _ui.table("section", "state", "decided by")
        for name in config.installed_sections(project):
            value, source = resolved[name]
            state = "on" if value else "off"
            style = "" if _ui.plain() else ("green" if value else "bright_black")
            label = config.LAYER_LABELS.get(source, source)
            t.add_row(name, f"[{style}]{state}[/{style}]" if style else state, label)
        _ui.console.print(t)
        _ui.console.print()

        t = _ui.table("option", "value", "decided by")
        for name, (value, source) in options.items():
            t.add_row(name, value, config.LAYER_LABELS.get(source, source))
        _ui.console.print(t)
        _ui.console.print()

        for layer in chain:
            mark = "·" if not layer.exists else ("✓" if layer.readable else "✗")
            declares = ", ".join(sorted([*layer.sections, *layer.options])) or "—"
            _ui.say(f"{mark} {layer.label:20s} {layer.path}")
            if layer.exists:
                _ui.say(f"    declares: {declares}", "dim")
        _ui.console.print()

        if not telltales._YAML_OK:
            _ui.warn("pyyaml is missing: the statusline ignores every layer and uses defaults.")
        if registered:
            _ui.ok("statusLine registered in ~/.claude/settings.json")
        else:
            _ui.warn("statusLine not registered — run `tell install`")

    if not telltales._YAML_OK:
        raise typer.Exit(EXIT_NO_YAML)
    raise typer.Exit(EXIT_OK if registered else EXIT_NOT_REGISTERED)


def _settings_file(locate, project_path: str | None) -> Path:
    """Where to register, or an error if a link takes it out of the project."""
    try:
        return locate(_project(project_path) if project_path else None)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        raise typer.Exit(1) from exc


def _toggle(section: str, value: bool, use_global: bool, project_path: str | None) -> None:
    if section not in config.SECTION_NAMES:
        _ui.fail(f"unknown section: {section}")
        _ui.say(f"known: {', '.join(config.SECTION_NAMES)}", "dim")
        raise typer.Exit(2)

    scope = "home" if use_global else "project"
    project = None if use_global else _project(project_path)
    path = config.target_path(scope, project)

    try:
        changed, _previous = config.set_section(path, section, value, project)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        raise typer.Exit(1) from exc

    word = "on" if value else "off"
    if not changed:
        _ui.say(f"{section} is already {word} in the {config.LAYER_LABELS[scope]} layer", "dim")
    else:
        _ui.ok(f"{section} → {word}  ({config.LAYER_LABELS[scope]}: {path})")

    # The layer that was written is not necessarily the one that wins.
    effective, source = config.provenance(_project(project_path))[section]
    if effective != value:
        _ui.warn(
            f"but {section} still renders {'on' if effective else 'off'}: "
            f"the {config.LAYER_LABELS[source]} layer overrides this one."
        )


@app.command()
def enable(
    section: str = typer.Argument(..., help="Section to turn on."),
    use_global: bool = typer.Option(False, "--global", help="Write the global layer."),
    project_path: str = typer.Option(None, "--project-path", help="Project to write."),
) -> None:
    """Turn a section on. Writes the project layer unless --global."""
    _toggle(section, True, use_global, project_path)


@app.command()
def disable(
    section: str = typer.Argument(..., help="Section to turn off."),
    use_global: bool = typer.Option(False, "--global", help="Write the global layer."),
    project_path: str = typer.Option(None, "--project-path", help="Project to write."),
) -> None:
    """Turn a section off. Writes the project layer unless --global."""
    _toggle(section, False, use_global, project_path)


@app.command("set")
def set_option(
    key: str = typer.Argument(..., help="Option to set."),
    value: str = typer.Argument(..., help="Value to set it to."),
    use_global: bool = typer.Option(False, "--global", help="Write the global layer."),
    project_path: str = typer.Option(None, "--project-path", help="Project to write."),
) -> None:
    """Set an option. Writes the project layer unless --global."""
    if key not in config.OPTIONS:
        _ui.fail(f"unknown option: {key}")
        _ui.say(f"known: {', '.join(config.OPTIONS)}", "dim")
        raise typer.Exit(2)
    if value not in config.OPTIONS[key]:
        _ui.fail(f"{key} takes {' or '.join(config.OPTIONS[key])}, not {value!r}")
        raise typer.Exit(2)

    scope = "home" if use_global else "project"
    project = None if use_global else _project(project_path)
    path = config.target_path(scope, project)

    try:
        changed, _previous = config.set_option(path, key, value, project)
    except (OSError, ValueError) as exc:
        _ui.fail(str(exc))
        raise typer.Exit(1) from exc

    if not changed:
        _ui.say(f"{key} is already {value} in the {config.LAYER_LABELS[scope]} layer", "dim")
    else:
        _ui.ok(f"{key} → {value}  ({config.LAYER_LABELS[scope]}: {path})")

    # The layer that was written is not necessarily the one that wins.
    effective, source = config.option_provenance(_project(project_path))[key]
    if effective != value:
        _ui.warn(
            f"but {key} still renders as {effective}: "
            f"the {config.LAYER_LABELS.get(source, source)} layer overrides this one."
        )


@config_app.command("path")
def config_path(
    project_path: str = typer.Option(None, "--project-path", help="Project to inspect."),
) -> None:
    """List the layers in priority order and say which exist."""
    for layer in config.layers(_project(project_path)):
        mark = "✓" if layer.exists else "·"
        _ui.say(f"{mark} {layer.label:20s} {layer.path}")


@config_app.command("show")
def config_show(
    project_path: str = typer.Option(None, "--project-path", help="Project to inspect."),
) -> None:
    """The effective configuration, after all layers are merged."""
    resolved = telltales.load_config(_project(project_path))
    print(jsonlib.dumps(resolved, indent=2))


@app.command()
def install(
    write: bool = typer.Option(False, "--write", help="Apply. Without it, only the plan is shown."),
    force: bool = typer.Option(False, "--force", help="Replace a statusLine that is not ours."),
    project_path: str = typer.Option(
        None, "--project-path", help="Register in this project instead."
    ),
    backend: str = typer.Option("claude", "--backend", help="claude or codex-native."),
) -> None:
    """Register the statusline with Claude Code or Codex."""
    backend = _backend(backend)
    if backend == "codex-native":
        path = _settings_file(codex_settings.config_path, project_path)
        try:
            outcome, doc = codex_settings.plan_install(path)
        except (OSError, ValueError, tomlkit.exceptions.ParseError) as exc:
            _ui.fail(f"{path}: {exc}")
            raise typer.Exit(1) from exc

        if outcome == "already":
            _ui.ok(f"already registered in {path}")
            raise typer.Exit(EXIT_OK)
        if outcome == "foreign" and not force:
            current = codex_settings.current_items(codex_settings.read_config(path))
            _ui.warn(f"{path} already has a Codex status line that is not telltales:")
            _ui.say(f"    {list(current or ())}", "dim")
            _ui.say("Re-run with --force to replace it.", "dim")
            raise typer.Exit(1)
        if outcome == "foreign":
            doc = codex_settings.force_install(path)

        verb = {"install": "register", "update": "update", "foreign": "replace"}[outcome]
        _ui.say(f"{verb} native status line in {path}")
        _ui.say(f"    items: {', '.join(codex_settings.NATIVE_ITEMS)}", "dim")
        if not write:
            _ui.warn("dry run — nothing written. Re-run with --write.")
            raise typer.Exit(EXIT_OK)
        codex_settings.write_atomic(path, doc)
        _ui.ok("written")
        raise typer.Exit(EXIT_OK)

    path = _settings_file(settings.settings_path, project_path)
    try:
        outcome, doc = settings.plan_install(path)
    except (OSError, ValueError) as exc:
        _ui.fail(f"{path}: {exc}")
        raise typer.Exit(1) from exc

    if outcome == "already":
        _ui.ok(f"already registered in {path}")
        raise typer.Exit(EXIT_OK)

    if outcome == "foreign" and not force:
        current = settings.read_settings(path).get(settings.STATUSLINE_KEY, {})
        _ui.warn(f"{path} already has a statusLine that is not telltales:")
        shown = current.get("command", current) if isinstance(current, dict) else current
        _ui.say(f"    {shown}", "dim")
        _ui.say("Re-run with --force to replace it.", "dim")
        raise typer.Exit(1)

    if outcome == "foreign":
        doc = dict(settings.read_settings(path))
        doc[settings.STATUSLINE_KEY] = settings.desired_entry()

    verb = {"install": "register", "update": "update", "foreign": "replace"}[outcome]
    _ui.say(f"{verb} statusLine in {path}")
    _ui.say(f"    command: {settings.command_for()}", "dim")

    if not write:
        _ui.warn("dry run — nothing written. Re-run with --write.")
        raise typer.Exit(EXIT_OK)

    settings.write_atomic(path, doc)
    _ui.ok("written")


@app.command()
def uninstall(
    write: bool = typer.Option(False, "--write", help="Apply. Without it, only the plan is shown."),
    project_path: str = typer.Option(None, "--project-path", help="Unregister in this project."),
    backend: str = typer.Option("claude", "--backend", help="claude or codex-native."),
) -> None:
    """Remove the statusline registration, if it is ours."""
    backend = _backend(backend)
    if backend == "codex-native":
        path = _settings_file(codex_settings.config_path, project_path)
        try:
            outcome, doc = codex_settings.plan_uninstall(path)
        except (OSError, ValueError, tomlkit.exceptions.ParseError) as exc:
            _ui.fail(f"{path}: {exc}")
            raise typer.Exit(1) from exc
        if outcome == "absent":
            _ui.say(f"no native status line in {path}", "dim")
            raise typer.Exit(EXIT_OK)
        if outcome == "foreign":
            _ui.warn(f"the native status line in {path} is not telltales — leaving it alone")
            raise typer.Exit(EXIT_OK)
        _ui.say(f"remove native status line from {path}")
        if not write:
            _ui.warn("dry run — nothing written. Re-run with --write.")
            raise typer.Exit(EXIT_OK)
        codex_settings.write_atomic(path, doc)
        _ui.ok("removed")
        raise typer.Exit(EXIT_OK)

    path = _settings_file(settings.settings_path, project_path)
    try:
        outcome, doc = settings.plan_uninstall(path)
    except (OSError, ValueError) as exc:
        _ui.fail(f"{path}: {exc}")
        raise typer.Exit(1) from exc

    if outcome == "absent":
        _ui.say(f"no statusLine in {path}", "dim")
        raise typer.Exit(EXIT_OK)
    if outcome == "foreign":
        _ui.warn(f"the statusLine in {path} is not telltales — leaving it alone")
        raise typer.Exit(EXIT_OK)

    _ui.say(f"remove statusLine from {path}")
    if not write:
        _ui.warn("dry run — nothing written. Re-run with --write.")
        raise typer.Exit(EXIT_OK)

    settings.write_atomic(path, doc)
    _ui.ok("removed")
