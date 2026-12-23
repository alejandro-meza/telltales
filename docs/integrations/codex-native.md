# Integration: Codex status line

## Scope

The `codex-native` backend sets the built-in footer items in
`tui.status_line`. The experimental MCP provider supplies a custom UI tree
with context and quota bars, HANDOFF freshness and thread age. Codex draws
and fits both footers. Claude Code sends its own session payload to
`telltales render` or the standalone `telltales.py` script.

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

### Rust provider

Build from the checkout on the machine running Codex. The commands below
use a shell variable to distinguish the executable from a Python installation
on the same PATH. On Windows the file is `telltales.exe`.

```bash
cargo build --release --locked --manifest-path rust/app/Cargo.toml
T="$PWD/rust/app/target/release/telltales"
"$T" install --backend codex-mcp
"$T" install --backend codex-mcp --write
"$T" status --backend codex-mcp --json
codex features list | grep tui_extensions_statusline
# Only if disabled
codex features enable tui_extensions_statusline
```

Registration stores the absolute executable path and the argument
`codex-mcp` under `mcp_servers.telltales-statusline` in
`$CODEX_HOME/config.toml` (default `~/.codex/config.toml`). Put the file
in a stable location before registering it. Moving the executable requires
repeating the install command. Add `--project-path DIR` for a project
registration. The preview shows whether this would update a previous
Python provider. Check for an explicit `enabled = false` if it stays disabled.
The native preset and other servers are preserved.
Run the installer in the profile you want to update. The registration
forwards `CODEX_HOME` when present so the provider reads that profile's
inventory preferences. An explicit server override takes precedence.

Restart Codex, open a chat, then select **Choose a status line provider →
Telltales** in `/statusline`. To revert, choose **Default status line**.
Use `"$T" uninstall --backend codex-mcp --write` to remove the registration
in the same scope.

#### Updating a running Linux provider

Keep the registered path stable. Install the replacement in the same
directory and rename it into place atomically. For example, if you
registered a private copy at `$HOME/.local/share/telltales/bin/telltales`,
run these commands after building the release above.

```bash
target="$HOME/.local/share/telltales/bin/telltales"
staged=$(mktemp "$target.XXXXXX") &&
  install -m 0755 "$T" "$staged" &&
  mv -T "$staged" "$target"
```

An updated Linux provider checks for replacements between MCP requests.
It finishes buffered requests and pending inventory work before switching.
The PID and standard input and output connection stay the same. An idle
provider can stay on the previous build until Codex reads the footer again.
Claude Code starts the renderer afresh on each invocation.

Use a private installation directory such as one with mode `0700`.
The directory must belong to the user or root. The replacement must be
a regular executable owned by the user. Neither can be writable by the
group or by others. The provider uses Linux `/proc` to verify the replacement
and checks for a compatible version of the reload protocol before switching.
If the check fails, the running provider keeps serving requests.

For the first upgrade from a build without this feature, let Codex load
the new provider once. Re-run the MCP installer to update older registrations.
Clients using the [Codex app-server](https://developers.openai.com/codex/app-server/)
can request `config/mcpServer/reload` to apply the changed configuration.
This request covers the server registry. An unchanged MCP registration
can keep its existing process. If an older session keeps its original provider,
finish the active turn and [resume the session by ID](https://learn.chatgpt.com/docs/developer-commands?surface=cli).
On other operating systems, reload the provider through Codex after an upgrade.

### Python provider

The provider originally targeted Codex CLI 0.172.0. Discovery and resource
reads also work with the 0.177.4 app-server. Install the checkout on the host
running that server. To use a local checkout with `uv` on Unix, run the
following commands from its root.

```bash
uv tool install "$PWD"
codex mcp add telltales-statusline -- "$(uv tool dir)/telltales/bin/python" -I -u -m telltales_cli.codex_statusline
codex features list | grep tui_extensions_statusline
# If the feature is off
codex features enable tui_extensions_statusline
```

Use the absolute path to the Python interpreter that has Telltales installed.
On Windows the interpreter in that tool environment is `Scripts/python.exe`.
Keep the server name `telltales-statusline` so Codex can find the saved
selection. Restart the TUI, start a chat, open `/statusline` and choose
**Choose a status line provider → Telltales**. To switch back, select
**Default status line** in the same picker. The built-in preset is preserved.

With a remote TUI, register the MCP server and enable the feature on the
connected app-server. The terminal client saves the selection in its active
user configuration or profile. Only the provider host's files are visible.

### What the MCP provider can show

| YAML section | Source and meaning |
|---|---|
| `prompt` | Provider user and host plus the project directory or the thread's current directory |
| `model` | Display name and reasoning level from the thread |
| `context` | Percentage used, with a token count when available |
| `goal` | Rust only. Goal status and tokens used by the displayed thread's current goal, with its budget when set |
| `tokens` | Rust only, off by default. Cumulative input and output tokens for the thread |
| `rate_limits` | Usage of the available 5-hour and 7-day Codex windows. Bars fill at 100%, labels can exceed it |
| `handoff` | [HANDOFF registration and freshness](handoff-kit.md#codex) for the displayed thread. Omitted if the workspace is unavailable on the provider host |
| `skills` | Enabled skills by scope, from a fresh Rust inventory |
| `mcp` | Server connection and tool catalog information, from the same inventory |
| `delegations` | Direct child threads of the displayed parent, from the same inventory |
| `duration` | Time since thread creation, including idle time and time between resumes. Omitted for invalid, future or non-v7 IDs |

In `🎯 active 18k/100k tokens`, the goal has used about 18,000 of its
100,000 tokens. Codex does not supply a task completion percentage.
The Rust provider queries only the status and token counters for the
displayed UUID in `$CODEX_HOME/goals_1.sqlite`. It never selects the goal
text. A missing goal, incompatible local schema or unavailable database
leaves that block out. This works independently of inventory refresh.

The optional `tokens` block adds `total_input_tokens` and `output_tokens`
from `thread.usage.total` when Codex sends both. Cached input is already
included. The `ctx` counter describes the current context window. These
figures have different scopes and should be read separately.

For the `codex` quota, the provider matches each window by duration in
minutes. Either slot can carry the weekly window (10,080 minutes) or the
five-hour window (300 minutes). A snapshot containing only the weekly
window produces just `7d`. A reported five-hour value of zero produces a
visible `5h` bar at 0%. The inventory has no role in quota reporting.

Codex [creates UUIDv7 thread IDs](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/protocol/src/thread_id.rs).
The clock reads their [creation timestamp](https://www.rfc-editor.org/rfc/rfc9562.html#section-5.7)
without opening transcripts or a database. Switching threads changes the
clock and HANDOFF lookup together.

The [Codex footer snapshot](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts)
omits the inventory. Neither provider treats Claude plugin jobs or `jev`
as Codex activity.

### Optional Rust inventory

Run these commands on the provider host. Choose a profile default once,
then override it in individual projects if needed.

| Command | Effect |
|---|---|
| `"$T" inventory --global --auto` | Enable automatic refresh by default in trusted projects |
| `"$T" inventory --global --no-auto` | Turn off the default and keep project overrides |
| `"$T" inventory --auto` | Save a local sample and explicitly enable this project |
| `"$T" inventory --no-auto` | Exclude this project, even if global refresh is enabled later |
| `"$T" inventory --inherit` | Clear the project override and follow the profile default |

Global refresh starts disabled. Telltales checks the nearest explicit
[project trust setting](https://developers.openai.com/codex/config-reference/)
in the provider user's `$CODEX_HOME/config.toml`, starting at the canonical
project path and walking up its parents. The global default applies only
when that setting is `trusted`. A more specific `untrusted` setting wins.
The global switch changes only the profile preference. It does not scan
the machine or start Codex. The first footer read schedules the work.

The global cache lives under `$CODEX_HOME/telltales-inventory-auto/`,
keyed by the canonical project path. Explicit project activation keeps
using the existing project cache. A checkout cannot opt in on another host.
With a custom `inventory_path`, you manage that file yourself.

To preview the inventory or write a one-time project snapshot, use the
following commands from the project root.

```bash
"$T" inventory --json
"$T" inventory --write
"$T" inventory --project-path /work/project --thread-id "$CODEX_THREAD_ID" --write
```

The first command prints a preview. The other commands save a sample
without changing the refresh preference. Samples expire after five minutes.

An inventory query uses a short-lived `codex app-server --stdio` and can
start configured MCP servers. It sends no model requests. Automatic refresh
runs in the background while Codex polls the footer. The renderer reads
the local cache without waiting for the [Codex app-server](https://developers.openai.com/codex/app-server/).
There is no persistent service to manage.

Skills and servers are due after three
minutes, and child threads after 30 seconds or five seconds when activity
is confirmed. These are minimum intervals. The next footer read triggers
the work, so an idle client does not refresh on a timer. If one query
fails, the other sections can still update. A failed section retains its
own timestamp and expires normally.

- `skills/list` counts enabled entries. `G` means user, `L` repository,
  `+` plugin, `S` system and `A` administrator. A skill with a plugin ID
  counts only under `+`. Empty scopes are omitted in the footer.
- `mcpServerStatus/list` excludes Telltales itself. The footer shows up to
  six short server names, errors first, and a count for additional servers.
  Run `telltales inventory` to see the full names and tool counts.
- The footer scopes delegations to the displayed parent. The CLI uses
  `--thread-id` or `CODEX_THREAD_ID` and omits delegations without either.
  The three most common models get their own counters. Other children
  share one counter. In `Sol×3/1.2M`, three children report about 1.2
  million tokens in total. The counts use each child's recorded model and
  lifetime token count. They can include cached input and model changes.
  They do not measure billing or the parent goal budget.

On compatible Unix profiles the worker reads direct, unarchived children
from `state_5.sqlite` and their latest turn status from
`thread_history_1.sqlite` under the provider's Codex home. These local
schemas can change. The queries skip messages and tool calls. A running
turn needs a live writer to count as active. A terminal status needs a
completion timestamp. A completed turn can be one step of a longer task.
When this lookup is unavailable the provider uses `thread/list` and up to
64 recent turn probes through `thread/turns/list` with
`itemsView: "notLoaded"`. The app-server may report a running thread as
unloaded or uncertain.

For example, `mcp: gh! bl apps obs rust` flags a GitHub error. In
`agents: Sol×8 Astra×3 Luna×1 · ?3 ✓9`, three children have uncertain
status and nine have a completed last turn. See the
[colour and symbol key](../colors.md#codex-inventory).

With `--write`, Telltales stores counts, aggregate model usage when available, server names and status, the parent
ID if available, and a timestamp in `.codex/telltales-inventory.json`.
Keep this local file out of version control. The cache omits child messages
and tool descriptions. Automatic mode keeps separate summaries for up
to 16 recent parent threads. Delegations are scoped to the displayed parent.
The optional YAML setting `inventory_path` selects a different cache to
read inside the project. It never redirects writes. Manage that file
yourself if you choose a custom path.

### Settings and project scope

Each read merges the following layers, from lowest to highest priority.

1. `telltales.yaml` beside the executable or `telltales.py`, if present
2. `$CODEX_HOME/telltales.yaml`, defaulting to `~/.codex/telltales.yaml`
3. `<project>/.codex/telltales.yaml`
4. The file selected by `$TELLTALES_CONFIG` in the MCP process

All sections except `tokens` default to enabled when their data is available. Edit YAML
directly or use the Rust CLI. By default, edits target the project.
Pass `--global` for user settings.

```bash
"$T" config path --backend codex-mcp
"$T" config show --backend codex-mcp
"$T" disable duration --backend codex-mcp
"$T" enable skills --backend codex-mcp
"$T" enable tokens --backend codex-mcp --global
"$T" disable goal --backend codex-mcp
"$T" set path cwd --backend codex-mcp --global
```

For a compact footer with just the model, context and HANDOFF indicator,
use the following file.

```yaml
sections:
  prompt: false
  goal: false
  tokens: false
  rate_limits: false
  skills: false
  mcp: false
  delegations: false
  duration: false
```

Codex supplies only `thread.workspace.cwd`. Starting there, Telltales uses the
nearest ancestor (including that directory) containing a Git marker, a
`.codex/telltales.yaml` file or the kit's `.codex/hooks/load_handoff.py`.
The Rust executable also recognises `.codex/telltales-inventory.json`.
The search stops before the user's home directory. The working directory
itself is the fallback. `path: project` shows that root. `path: cwd` changes
only the displayed path. No project files are read for relative or missing
workspace paths.

With `layout: auto`, the Rust provider starts with `user@host:path`, model and
reasoning level on current Codex clients. The context bar and available
quota bars follow, then optional thread tokens, goal, agents, HANDOFF,
skills and MCP. Elapsed time comes last. Each quota window has its own block.
Codex can wrap the groups as space changes. The
`layout: single` option keeps the original order, pipe separators and one
row. Legacy snapshots without client information retain the original
order. Codex controls the available width and row limit and may truncate
the footer. The provider receives no terminal width, so bars stay at 12 cells.

If polling stops, use F2 to inspect the error and reselect **Telltales**.
See the [provider contract](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md).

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
It also pins thread age, project boundaries, configuration reloads and HANDOFF
colours.
