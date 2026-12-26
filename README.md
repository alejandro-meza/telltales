<div align="center">

# telltales

**A status line for Claude Code and Codex CLI.**

Delegation plugins, handoff freshness, and which skills your enabled plugins bring.
State lives in the colour, not in the width.

[![CI](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml/badge.svg)](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml)
[![Rust 1.97+](https://img.shields.io/badge/Rust-1.97%2B-orange)](rust/README.md)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-blue)](https://www.python.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Español](README.es.md) · [Colour contract](docs/colors.md) · [Design notes](docs/design.md) · [Codex backend](docs/integrations/codex-native.md)

[Build the standalone Rust executable](rust/README.md) · [Configure the Codex MCP provider](docs/integrations/codex-native.md#rust-provider)

</div>

---

<p align="center">
  <img src="docs/img/menu.png" width="800" alt="The tell menu: a colour preview of the status line above the options to install, customise and set it up">
</p>

The menu, `tell`, with a preview of the line. In Claude Code it reads:

```
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | kimi | handoff | skills:G0 L2 +6 | ⏱ 8m
```

## Why another one

There are 70-odd statuslines for Claude Code. Every one of them answers the same
question: **how is this session going?** — tokens, cost, rate limits, git branch,
model, duration.

`telltales` answers a different one: **is this project's rig set up correctly?**

- Are your delegation plugins enabled *here*, and what did their last job do?
- Is the context-persistence kit installed, registered, and still fresh — or is
  it about to hand this session stale state?
- How many skills are available here, leaving out disabled plugins and old
  versions in the plugin cache?

None of that is in the session JSON. It is inferred from the settings chain, the
plugin data directories and the project tree — the same way Claude Code itself
resolves them.

## What a tell-tale is

> *An indicator of malfunction or operation of a system, indicated by a binary
> (on/off) illuminated light, symbol or text legend.* — FMVSS 101

That is the design in one sentence. The `codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev` and `handoff` sections
print **only their name**. No icons, no job types, no counters. The entire state
is the colour, following the dashboard convention: red means stop, amber means
attend to it, grey means the system is not fitted.

Terminal width is the scarcest resource on the line. A tell-tale costs six
characters and carries six states.

## Install

### Install the Python package

The quickest way in. The package is not on PyPI yet, so this installs it from
GitHub. It covers the Claude Code status line, the native Codex preset and the
`tell` command.

```bash
uv tool install git+https://github.com/alejandro-meza/telltales
tell install --write     # register the statusline in Claude Code
tell install --backend codex-native --write  # configure Codex CLI
```

`tell install` writes the `statusLine` entry into
`~/.claude/settings.json` for you, pointing at the `telltales.py` that came
with the wheel and at the Python that installed it, which already has `rich`
and `pyyaml`. Without `--write` it prints the plan and touches nothing. Pass
`--project-path <dir>` to register it in one project instead of globally, or
`--force` to replace a `statusLine` that belongs to something else.

The Codex backend writes a native preset to `~/.codex/config.toml`:

```toml
[tui]
status_line = ["hostname", "current-dir", "model-with-reasoning", "context-used", "five-hour-limit", "weekly-limit"]
```

The `codex-native` backend configures Codex's built-in footer items. Add
`--project-path /path/to/project` to write `.codex/config.toml` in that trusted
project. An existing native list is left untouched unless you pass
`--force`. The complete implementation contract is in
[docs/integrations/codex-native.md](docs/integrations/codex-native.md).

From a checkout, use `uv tool install .` or `pipx install .`.
`pip install .` also works, but PEP 668 makes it fail against a system
Python. `uv tool` and `pipx` give the tool an environment of its own and
sidestep that.

### Build the Rust executable from source

The complete option. It adds the Codex footer with bars, goals and agent
activity, and the inventory of skills and MCP servers. Use Rust 1.97 or newer
to build one executable for Claude Code, Codex and the management menu. Try
it alongside Python without changing registrations.

```bash
cargo build --release --locked --manifest-path rust/app/Cargo.toml
T=./rust/app/target/release/telltales
"$T" render < examples/payloads/full.json
"$T" install --backend codex-mcp
"$T" inventory --json
```

To call the executable as `tell`, copy it to a permanent place and link it
from a directory on your PATH:

```bash
mkdir -p ~/.local/share/telltales/bin ~/.local/bin
install -m 0755 "$T" ~/.local/share/telltales/bin/telltales
ln -s ~/.local/share/telltales/bin/telltales ~/.local/bin/tell
```

`"$T" inventory --json` queries the local Codex app-server. Run
`"$T" inventory --global --auto` once to show enabled skills, MCP servers
and subagent activity across trusted projects. The provider refreshes
the inventory as Codex reads the footer and stores it in your profile.

In the Rust MCP provider, automatic layout starts with `user@host:path`,
model and reasoning level, then the context and quota bars. The thread goal
and agents follow. Codex wraps the groups to fit the terminal. This partial
example shows two active agents and three whose latest turn completed.

```text
ctx:━━━━━╌╌╌╌╌╌╌ 42% · 112k  🎯 active 18k/100k tokens
agents: Sol×3/1.2M Luna×2/240k · ●2 ✓3
```

The goal counter measures token consumption. The objective text stays
private. To add cumulative thread usage to the footer, run
`"$T" enable tokens --backend codex-mcp --global`. To hide the goal,
run `"$T" disable goal --backend codex-mcp --global`.

From a project root, run `"$T" inventory --no-auto` to exclude the project
or `"$T" inventory --inherit` to use the global setting again.
Use `"$T" inventory --auto` to enable just one project or
`"$T" inventory --write` for a single five-minute snapshot.
`"$T" inventory --global --no-auto` turns off the global default.
Explicit project settings stay in effect.

On Linux, the Rust provider detects atomic replacements of its executable
at the same path. For the first upgrade from an older provider, Codex
needs to load the new executable once.

Run `"$T" --backend codex-mcp` for the settings menu.
See [verification and limitations](rust/README.md) and the
[Codex provider setup](docs/integrations/codex-native.md#rust-provider).

### Codex CLI custom status line

The MCP provider displays user, host, path, model, reasoning effort, context
and quota bars, HANDOFF freshness for the current thread and thread age.
The native preset remains available separately.
If Codex supplies only a weekly window, the provider shows just `7d`.
The `5h` bar appears when Codex supplies a five-hour window.

```text
dev@host:~/api | GPT high | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 40k | handoff | ⏱ 8m
```

Follow the [provider setup](docs/integrations/codex-native.md#custom-status-line-over-mcp)
and select **Telltales** in `/statusline`. Configure it in
`~/.codex/telltales.yaml` or the project's `.codex/telltales.yaml`.
For example, this file follows the working directory and hides the clock.

```yaml
path: cwd
sections:
  duration: false
```

Thread age includes time between sessions on the same thread. The `handoff`
colour reflects local Codex files and the thread's update timestamp.
Check `/hooks` for permission to run the hooks. In Python, `enable`, `disable`
and `set` edit Claude's settings. The Rust CLI also accepts
`--backend codex-mcp` for these commands.

### Or: the single file

`telltales.py` is self-contained. It imports `rich` and nothing else of ours —
the management CLI is never loaded on the render path.

```bash
pip install rich
```

Drop the file anywhere and point Claude Code at it in
`~/.claude/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "python3 /path/to/telltales.py"
  }
}
```

On this rail `pyyaml` is optional: without it every configuration layer is
skipped and every section renders. The wheel ships it as a hard dependency
instead — a statusline that cannot import `yaml` ignores your configuration
entirely.

Configuration is read in layers, lowest priority first. Each layer overrides
only the keys it declares, so a project that turns one section off keeps your
global preferences for the rest:

1. `telltales.yaml` next to the script
2. `~/.claude/telltales.yaml` — your global preferences
3. `<project>/.claude/telltales.yaml` — this project only
4. `$TELLTALES_CONFIG` — an explicit override, above everything

The project layer keys off `project_dir`, like every other project-scoped
section: descending into a subdirectory does not change which file applies. A
layer that is missing, malformed or larger than 64 KB is skipped rather than
fatal.

## Sections

| Section | Shows |
|---|---|
| `user@host:path` | PS1-style, `$HOME` abbreviated to `~`. The project root by default |
| `Opus 5` | Active model, `Claude` prefix stripped |
| `ctx:━━╌ N% · Nk` | Context used. `· Nk` only when the payload carries `current_usage` |
| `5h:━━╌ N% 7d:━━╌ N%` | Rate limits — Pro/Max subscriptions only |
| `codex` | Delegation plugin: enabled here, and its last job — all by colour |
| `kimi` | Same |
| `kilo` | Same |
| `api` | Same |
| `cline` | Same |
| `lumo` | Same |
| `pi` | Same |
| `agy` | Same |
| `jev` | Judgment plugin: enabled here, can it be consulted, and was its last decision closed — by colour |
| `handoff` | Context-persistence kit state in this project, by colour |
| `skills:G0 L2 +6` | Skill counter: **G**lobal, **L**ocal, **+**Plugins |
| `⏱ 8m` | Session duration, from the first transcript timestamp |

A disabled section, or one with nothing to say, leaves no dangling separator.

`codex` reads the public [codex-plugin-cc](https://github.com/openai/codex-plugin-cc).
The other delegation plugins, `jev` and the HANDOFF kit behind `handoff` are
not publicly available. A plugin that is not enabled stays hidden. `handoff`
shows grey without the kit; turn it off with `tell disable handoff`.

Colours are documented in full in **[docs/colors.md](docs/colors.md)** — that
file is the contract, and it is what the tests assert against.

## Configure

```yaml
sections:
  prompt: true
  model: true
  context: true
  rate_limits: true
  codex: true
  kimi: true
  kilo: true
  api: true
  cline: true
  lumo: true
  pi: true
  agy: true
  jev: true
  handoff: true
  skills: true
  duration: true

layout: auto
disabled: hide
path: project
```

Only `sections:` and the options beside it are read; anything else is ignored.
The rig sections always scope to the current project — there is no global
mode.

The options can be set from the CLI: `tell set layout single`,
`tell set path cwd`, `tell set disabled grey`. Sections keep their own verbs, `enable` and `disable`.

### Layout

The sections are grouped into blocks:

| Block | Sections |
|---|---|
| identity | `prompt`, `model` |
| session | `context`, `rate_limits` |
| rig | `codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev`, `handoff`, `skills` |
| duration | `duration` |

The clock is a block of its own because it is the one section a row can
shed. The rig block draws no bars, so when it overflows there is nothing to
compress; alone, `duration` rides with the rig whenever it fits and drops to
its own row when it does not.

`layout: auto`, the default, gives the line as many rows as the terminal needs
and breaks only between blocks:

```
# 220 columns
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | kimi | handoff | skills:G0 L0 +40

# 120 — the rig drops to its own row
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1%
codex | kimi | handoff | skills:G0 L0 +40

# 90 — one block per row
dev@laptop:~/work/api | Opus 5
ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1%
codex | kimi | handoff | skills:G0 L0 +40
```

Packing is greedy: every row takes as many blocks as still fit. A block never
splits, so one wider than the terminal keeps its row and wraps — a break
through the middle of the rig tell-tales costs more than the row it would
save. Set `layout: single` to keep everything on one row at any width.

When a block still does not fit after that, the bars give up the difference.
`ctx:`, `5h:` and `7d:` draw 12 cells at full size and narrow to as few as 4 —
all by the same amount, since they are read against each other, and never by
more than the overflow needs:

```
# 100 columns — full size
ctx:━╌╌╌╌╌╌╌╌╌╌╌ 12% · 119k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 14% 7d:━━━━━╌╌╌╌╌╌╌ 45%

# 60
ctx:━╌╌╌╌╌╌╌ 12% · 119k | 5h:━╌╌╌╌╌╌╌ 14% 7d:━━━━╌╌╌╌ 45%

# 53
ctx:━╌╌╌╌╌ 12% · 119k | 5h:━╌╌╌╌╌ 14% 7d:━━━╌╌╌ 45%
```

Nothing else shrinks: every other character on the line is a value or a label.
A block with no bars to give — identity, rig — overflows and lets the terminal
wrap it.

The width comes from `$COLUMNS`, which Claude Code exports before running the
command. Nothing inside the script can measure the terminal itself: its stdout
is a pipe, not the terminal, so `tput cols` and every language-level equivalent
are blind there. Without `$COLUMNS` the line falls back to a single row.

### Path

`path: project`, the default, draws the session root — the same anchor the rig
sections key off. It does not move when the cwd descends into a subdirectory or
steps outside the tree:

```
# path: project (default)
cd examples/payloads  →  dev@laptop:/work/api

# path: cwd
cd examples/payloads  →  dev@laptop:/work/api/examples/payloads
```

The cwd moves for reasons that have nothing to do with where you are working —
a command run against another tree, a tool that leaves you elsewhere — and each
move rewrites the widest block on the line, which re-splits the rows and
resizes the bars with it. `path: cwd` restores the 0.2.x behaviour for anyone
who wants the line to track the working directory.

## The `tell` command

Installing the package gives you a management CLI, `tell`. The full name,
`telltales`, runs the same command. It is a separate module: the
statusline never imports it, so the render path stays as cheap as it was.

```bash
pip install -e .        # brings typer, prompt_toolkit and ruamel.yaml
tell                    # no subcommand: the interactive menu
```

The menu previews the line, with sample data, while you edit it. Mark as many
sections as you like and save them together, in the project or in your global
file. It also installs and uninstalls, after showing what will change, and
never replaces a status line that belongs to another tool.

It speaks English and Spanish. Press `L` in the menu, or run
`tell language es`. `TELLTALES_LANG=es` sets it for one run. Everything the
subcommands print stays in English.


| Command | Does |
|---|---|
| `tell status` | Every section, its state, and **which layer decided it** |
| `tell status --backend codex-native` | Inspect the Codex native preset |
| `tell enable <section>` | Turn a section on — the project layer, or `--global` |
| `tell disable <section>` | The same, off |
| `tell set <option> <value>` | Set `layout`, `path` or `disabled` — the project layer, or `--global` |
| `tell config path` | The four layers in priority order, and which exist |
| `tell config show` | The effective configuration, after merging |
| `tell install` | Register the Claude statusline in `settings.json` |
| `tell install --backend codex-native` | Register the native Codex preset |
| `tell language [en\|es]` | Show or change the language of the menu |
| `tell uninstall [--backend ...]` | Remove that backend's registration, if it is ours |

`status` answers the question the line itself cannot: a section can be off
because of a project file you forgot about, and nothing in the rendered output
says so. It also reports through its exit code — `0` registered, `3` not
registered, `4` no pyyaml — so a script can branch without parsing anything.

Toggling a section that a higher layer overrides tells you so instead of
silently doing nothing:

```
$ tell disable codex
✓ codex → off  (project: /work/api/.claude/telltales.yaml)
! but codex still renders on: the $TELLTALES_CONFIG layer overrides this one.
```

Writes are conservative by design:

- **Comments survive.** The config is edited with ruamel.yaml in round-trip
  mode; a PyYAML `safe_load`/`dump` cycle would delete every inline comment the
  shipped file uses to explain its own sections.
- **`install` and `uninstall` are dry runs** until you pass `--write`, for both
  backends.
- **A `statusLine` that is not ours is never touched.** `install` refuses and
  prints what is already there; `--force` is the only way past it. `uninstall`
  leaves a foreign entry alone.
- **`settings.json` is written atomically** — temp file, `fsync`, `os.replace` —
  and only the `statusLine` key changes. Everything else in the document is
  preserved, along with the file's mode.
- **The Codex backend has the same ownership rule.** It round-trips TOML
  comments and formatting, touches only `tui.status_line`, and removes only the
  exact Telltales preset. A foreign list requires `--force` to replace and is
  never removed.

`--plain` drops colour and replaces the full-screen menu with a numbered one,
for agents and for terminals that mangle either. `NO_COLOR` only drops colour. `status` and `config show` take `--json`.


## Design commitments

These are the invariants the test suite exists to protect:

1. **Never traceback.** Malformed stdin, a corrupt `state.json`, a missing
   `$HOME` — the line renders or it is blank. It never spills a stack trace into
   the terminal.
2. **The project is `project_dir`, not the cwd.** Descending into a
   subdirectory must not make skills, plugins or the handoff appear to vanish.
3. **The bar is legible without colour.** Filled and empty use different
   glyphs, so `NO_COLOR`, high-contrast themes and copy-paste all survive.
4. **Declared beats inferred.** Handoff age comes from the mark written in the
   body, never from the mtime — a `touch` must not make a stale handoff fresh.
5. **Unknown is visible.** A job status this version does not recognise gets its
   own colour instead of silently degrading to idle.

## Develop

```bash
pip install -e ".[dev]"
pytest
ruff check .
```

Render a fixture without a live session:

```bash
python3 examples/render.py examples/payloads/full.json
```

## Known limits

The delegation plugins resolve their state root from `CODEX_PLUGIN_DATA` /
`KIMI_PLUGIN_DATA`, exported by their `SessionStart` hooks. A job that runs
without those variables lands in a temp-directory fallback that `telltales`
cannot see: the section stays idle even though the job finished. See
[docs/integrations/delegation-plugins.md](docs/integrations/delegation-plugins.md).

## License

MIT © Alejandro Meza
