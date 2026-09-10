# Integration: Codex native status line

## Scope

Codex CLI and Claude Code expose two different extension contracts. Claude Code
runs `telltales.py`, sends session JSON on stdin and prints whatever the script
returns. Codex CLI does not run an external renderer: it reads an ordered list
of built-in footer items from `tui.status_line` in `config.toml`.

The `codex-native` backend therefore makes the management CLI compatible with
Codex; it does not port the Claude renderer into Codex. Codex remains
responsible for drawing, refreshing, colouring and fitting the footer.

## Native preset

Telltales installs the closest native counterpart to its session blocks:

```toml
[tui]
status_line = [
  "hostname",
  "current-dir",
  "model-with-reasoning",
  "context-used",
  "five-hour-limit",
  "weekly-limit",
]
```

| Item | Native value | Telltales counterpart |
|---|---|---|
| `hostname` | Current machine | Host in `user@host:path` |
| `current-dir` | Current working directory | Prompt path with `path: cwd` |
| `model-with-reasoning` | Model and reasoning level | `model` |
| `context-used` | Context percentage consumed | `context` |
| `five-hour-limit` | Five-hour account window | First half of `rate_limits` |
| `weekly-limit` | Weekly account window | Second half of `rate_limits` |

The identifiers live in `NATIVE_ITEMS` in
`telltales_cli/codex_settings.py`. Before adding one, verify it against the
oldest supported Codex version: Codex warns about an unknown identifier and
drops it at startup.

Rig-only sections have no native equivalent. Codex cannot display the Claude
delegation state, HANDOFF freshness, the active-skills count or Telltales'
session clock through this interface.

## Command surface

The existing commands select the backend explicitly; `claude` remains the
default so every command line from earlier releases keeps its meaning.

```bash
# Preview; no file is written
telltales install --backend codex-native

# Global registration
telltales install --backend codex-native --write

# Project registration
telltales install --backend codex-native \
  --project-path /work/project --write

# Inspect as text or JSON
telltales status --backend codex-native
telltales status --backend codex-native --json

# Remove only a preset owned by Telltales
telltales uninstall --backend codex-native --write
```

Global registration targets `~/.codex/config.toml`. With `--project-path`, the
target is `<project>/.codex/config.toml`; Codex applies project configuration
only when that project is trusted.

`status` exits with `0` when the exact managed preset is present and `3` when
it is absent or foreign. Invalid TOML and I/O failures exit with `1`.

## Planning and ownership

`plan_install()` and `plan_uninstall()` are pure planning operations: they read
and parse the document but never write it. Their outcomes drive the CLI:

| Operation | State | Outcome |
|---|---|---|
| install | no `tui.status_line` | `install` |
| install | current `NATIVE_ITEMS` | `already` |
| install | an older entry in `MANAGED_PRESETS` | `update` |
| install | any other list | `foreign` |
| uninstall | no `tui.status_line` | `absent` |
| uninstall | an entry in `MANAGED_PRESETS` | `remove` |
| uninstall | any other list | `foreign` |

A foreign list is user-owned. Installation refuses to replace it unless the
user passes `--force`, and uninstallation never removes it. `MANAGED_PRESETS`
exists so a future Telltales release can recognise and upgrade its own previous
preset without claiming arbitrary lists.

The backend deliberately does not write a marker beside the setting. Exact
preset membership is the ownership record, which keeps the Codex configuration
valid for Codex itself and leaves no metadata behind after uninstalling.

## TOML preservation and atomic writes

`tomlkit` parses and serialises the document in round-trip mode. Updating the
status line changes only `tui.status_line`; comments, ordering, scalar styles
and unrelated tables survive. If `tui` does not exist, installation creates it.
If uninstalling removes its only key, the now-empty table is removed too.

The file is replaced atomically:

1. create a temporary file beside `config.toml`;
2. write and `fsync` its complete contents;
3. preserve the existing mode, or use `0600` for a new file;
4. replace the target with `os.replace`;
5. `fsync` the parent directory.

A malformed document is never overwritten. Parsing fails before a plan can be
produced, and the CLI reports the path and error.

## Dynamic behaviour and its boundary

The values are dynamic because Codex owns them. Context usage and account
windows update as the session progresses, and Codex redraws its footer when its
state or terminal geometry changes.

The composition is static. `tui.status_line` cannot run Telltales, inspect
`$COLUMNS`, reorder items at runtime, compress a bar or return multiple rows.
On a narrow terminal Codex decides how the single native line fits; Telltales
cannot apply the greedy block packing used by the Claude backend. Dynamic
multiline parity requires a future Codex interface for external renderers or
custom footer items.

## Test contract

`tests/test_codex_settings.py` pins the storage boundary: install planning,
idempotency, foreign ownership, forced replacement, selective uninstall,
comment preservation, corrupt input and file modes. `tests/test_cli.py` covers
the public dry-run, install/status/uninstall cycle, JSON shape, foreign-list
refusal and backend validation.

The tests use temporary home and project directories. They never read or write
the developer's real `~/.codex/config.toml`.
