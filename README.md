<div align="center">

# telltales

**A status line for Claude Code and Codex CLI.**

Context, quotas and skills at a glance, and whether this project's tools are set up and working.

[![CI](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml/badge.svg)](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-blue)](https://www.python.org/)
[![Rust 1.97+](https://img.shields.io/badge/Rust-1.97%2B-orange)](https://github.com/alejandro-meza/telltales/blob/main/rust/README.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](https://github.com/alejandro-meza/telltales/blob/main/LICENSE)

[Español](https://github.com/alejandro-meza/telltales/blob/main/README.es.md) · [Install](#install) · [Configuration](https://github.com/alejandro-meza/telltales/blob/main/docs/configuration.md) · [Codex CLI](https://github.com/alejandro-meza/telltales/blob/main/docs/integrations/codex-native.md) · [Colours](https://github.com/alejandro-meza/telltales/blob/main/docs/colors.md)

</div>

---

<p align="center">
  <img src="https://raw.githubusercontent.com/alejandro-meza/telltales/main/docs/img/menu.png" width="800" alt="The tell menu: a colour preview of the status line above the options to install, customise and set it up">
</p>

`tell` opens this menu, with a preview of the line. The picture has every
supported tool installed; yours shows only the ones you have. In Claude Code the line
reads:

```
dev@laptop:~/work/api | Opus 5 | ctx:━━╌╌╌╌╌╌╌╌╌╌ 17% · 165k | 5h:━━╌╌╌╌╌╌╌╌╌╌ 18% 7d:╌╌╌╌╌╌╌╌╌╌╌╌ 1% | codex | skills:G0 L2 +6 | ⏱ 8m
```

## Why another one

Most status lines tell you how the session is going. `telltales` does that too,
and adds a second question: **is this project set up correctly?**

- Is your delegation plugin enabled *here*, and how did its last job end?
- How many skills are available here, leaving out disabled plugins and old
  versions in the plugin cache?
- Is the saved context for this session still fresh, or about to go stale?

None of that is in the data Claude Code hands to a status line. `telltales`
works it out from your settings, the plugin data and the project tree.

**What works for everyone:** the path, model, context, quotas, skills, session
clock, the menu, and `codex`, which reads the public
[codex-plugin-cc](https://github.com/openai/codex-plugin-cc). The other tools it
knows (`kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev` and the kit
behind `handoff`) are not publicly available. A tool that is not installed
never shows up, in the line or in the menu.

## Install

You need Python 3.10 or newer and [uv](https://docs.astral.sh/uv/):

```bash
uv tool install telltales
tell install            # shows what would change
tell install --write    # registers the line in ~/.claude/settings.json
```

It never replaces a status line that belongs to another tool unless you pass
`--force`. Add `--project-path <dir>` to register it in a single project.

To remove it:

```bash
tell uninstall --write
uv tool uninstall telltales
```

`pipx install telltales` works too. From a checkout, use `uv tool install .`.

The tests pass on Linux, macOS and Windows. Daily use has only been on Linux, so
reports from the other two are welcome.

### Python or Rust

There are two implementations with the same `tell` command and menu:

| | Python | Rust |
|---|---|---|
| Install | One command, above | [Build from source](https://github.com/alejandro-meza/telltales/blob/main/rust/README.md) with Rust 1.97+ |
| Claude Code status line | Yes | Yes |
| Codex built-in footer | Yes | Yes |
| Codex custom footer with bars | Yes, [registered by hand](https://github.com/alejandro-meza/telltales/blob/main/docs/integrations/codex-native.md#python-provider) | Yes |
| Codex goals, agents, skills and MCP servers | No | Yes |

Start with Python. Choose Rust if you want the full Codex footer.

### Codex CLI

The quickest option selects items of Codex's own footer: host, directory,
model, context and quotas.

```bash
tell install --backend codex-native --write
```

The custom footer draws the same bars as the Claude Code line. The Rust version
also shows the goal and the agents at work:

```text
ctx:━━━━━╌╌╌╌╌╌╌ 42% · 112k  🎯 active 18k/100k tokens
agents: Sol×3/1.2M Luna×2/240k · ●2 ✓3
```

The [Codex guide](https://github.com/alejandro-meza/telltales/blob/main/docs/integrations/codex-native.md) covers both.

## Reading the line

| Section | Shows |
|---|---|
| `user@host:path` | The project root, with `$HOME` shortened to `~` |
| `Opus 5` | Active model |
| `ctx:━━╌ N% · Nk` | Context used, with the token count when Claude Code reports it |
| `5h:━━╌ N% 7d:━━╌ N%` | Quotas used, on Pro and Max subscriptions |
| `codex` and the other plugins | Whether it is enabled here and how its last job ended |
| `handoff` | Whether the saved context of this session is fresh |
| `skills:G0 L2 +6` | Skills available: **G**lobal, **L**ocal and from **+**plugins |
| `⏱ 8m` | Session duration |

A section that is off, or has nothing to say, leaves no gap.

### What the colours mean

A *tell-tale* is a warning light on a dashboard. The tool names work the same
way: only the name is printed, and its colour is the state.

| Colour | A plugin, such as `codex` | `handoff` |
|---|---|---|
| Grey | Installed, but not enabled here (hidden by default) | — |
| White | Enabled, no jobs yet | Installed, but its hooks are not registered |
| Cyan | Last job completed | Up to date |
| **Amber** | A job is queued or running | Getting old: time to update it |
| **Red** | Last job failed | Missing or unreadable |
| Magenta | Last job was cancelled; in bold, a state this version does not know | — |

The bars are green below 40%, yellow from 40% and red from 60%. Filled and
empty cells use different characters, so they read well without colour.

`jev` has its own states. [docs/colors.md](https://github.com/alejandro-meza/telltales/blob/main/docs/colors.md)
defines every colour, and the tests check against it.

## Configure

Run `tell` and use the menu: it previews the line while you turn sections on
and off, and saves to this project or to your global file. It speaks English
and Spanish; press `L` to switch.

The same from the command line:

| Command | Does |
|---|---|
| `tell status` | Every section, its state, and which file decided it |
| `tell enable <section>` / `tell disable <section>` | Turns a section on or off |
| `tell set layout auto\|single` | Splits the line into rows to fit the terminal, or keeps one row |
| `tell set path project\|cwd` | Shows the project root, or the current directory |
| `tell set disabled hide\|grey` | Hides installed plugins that are not enabled here, or shows them in grey |
| `tell config path` / `tell config show` | The files that apply, and the result of merging them |
| `tell language [en\|es]` | Shows or changes the language of the menu |

`enable`, `disable` and `set` write to the current project. Add `--global` for
your own defaults. `--plain` gives a numbered menu without colour.

Settings live in `~/.claude/telltales.yaml` and `<project>/.claude/telltales.yaml`,
and you only write what you want to change:

```yaml
sections:
  duration: false
layout: single
```

[docs/configuration.md](https://github.com/alejandro-meza/telltales/blob/main/docs/configuration.md)
has every option, how rows and bars adapt to the width, and how to use
`telltales.py` as a single file.

## What you can count on

- **It never prints a traceback** into your terminal, even with corrupt input.
- **Moving to a subdirectory does not change the project**: it is always the
  session root.
- **Unknown states are visible**: they get their own colour instead of passing
  for idle.
- **Your files are safe**: `install` and `uninstall` show the change before
  writing it, comments in YAML and TOML survive, and another tool's status line
  is left alone.

The reasons are in the [design notes](https://github.com/alejandro-meza/telltales/blob/main/docs/design.md).

## Known limits

A plugin job that runs without the environment its `SessionStart` hook exports
(`CODEX_PLUGIN_DATA`, for example) saves its state where `telltales` cannot see
it, so the section looks idle. See
[the plugin notes](https://github.com/alejandro-meza/telltales/blob/main/docs/integrations/delegation-plugins.md).

## Develop

```bash
pip install -e ".[dev]"
pytest
ruff check .
python3 examples/render.py examples/payloads/full.json   # render without a session
```

See [CONTRIBUTING.md](https://github.com/alejandro-meza/telltales/blob/main/CONTRIBUTING.md) before sending a change.

## License

MIT © Alejandro Meza
