# Integration: Codex status line

## Scope

The `codex-native` backend sets the built-in footer items in
`tui.status_line`. The experimental MCP provider supplies a custom UI tree
with Telltales' context and quota bars. Codex draws and fits both footers.
Claude Code runs the standalone `telltales.py` script with its own session
payload.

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

With the native preset, Codex fits its built-in items to the available width
and footer row budget. The preset controls the selection and order of items.

## Custom status line over MCP

The provider targets Codex CLI **0.172.0**, where **Custom status line** is
experimental. Install Telltales on the machine running the Codex app-server.
For example, install from a local checkout with an absolute path:

```bash
uv tool install /absolute/path/to/telltales
codex mcp add telltales-statusline -- "$(uv tool dir)/telltales/bin/python" -u -m telltales_cli.codex_statusline
```

Use the absolute path to the Python interpreter that has Telltales installed.
On Windows the interpreter in that tool environment is `Scripts/python.exe`.
Keep the MCP server name `telltales-statusline` so Codex can find the saved
selection, and register it in the app-server's user configuration.

1. Open `/experimental`, enable **Custom status line** and restart the TUI.
2. Start a chat and open `/statusline`. Choose **Choose a status line provider**
   and select **Telltales**. Press Escape to close the setup screen.
3. Choose **Default status line** in the same picker to return to the
   configured built-in items.

With a remote TUI, register the MCP server and enable the experimental feature
on the connected app-server. The terminal client saves the provider selection
in its active user configuration or profile.

The provider formats each chat snapshot as `user@host:cwd`, model and reasoning
effort, `ctx`, `5h` and `7d`. The username and hostname are those of the
provider process. Context includes the token count when Codex supplies it.
Quota percentages show usage. A bar fills at 100% and its numeric label can
show a higher value. Missing context and quota windows are omitted. Codex wraps
the groups within its footer budget. On a narrow terminal it may truncate the
line when the footer has room for only one row.

A provider error or timeout stops polling and displays a notice in the footer.
Use `F2` to inspect the error and reselect **Telltales** to resume polling.
See the [Codex provider contract for 0.172.0](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md).

## Test contract

`tests/test_codex_settings.py` pins the storage boundary: install planning,
idempotency, foreign ownership, forced replacement, selective uninstall,
comment preservation, corrupt input and file modes. `tests/test_cli.py` covers
the public dry-run, install/status/uninstall cycle, JSON shape, foreign-list
refusal and backend validation.

The tests use temporary home and project directories. They never read or write
the developer's real `~/.codex/config.toml`.

`tests/test_codex_statusline.py` exercises provider discovery and resource
reads over stdio, including changes of chat, partial snapshots and quota data.
