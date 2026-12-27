# Configuration

Everything here can be edited from the menu, `tell`, or by hand. This page
covers the Claude Code status line. The Codex custom footer has its own files
and sections, described in the
[Codex guide](integrations/codex-native.md#settings-and-project-scope).

## Layers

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

## Sections and options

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
The rig sections (plugins, `handoff` and `skills`) always scope to the current project — there is no global
mode.

The options can be set from the CLI: `tell set layout single`,
`tell set path cwd`, `tell set disabled grey`. Sections keep their own verbs,
`enable` and `disable`. `status` and `config show` take `--json`, and `NO_COLOR`
drops the colour.

`disabled` decides what an installed plugin that is not enabled in this project
looks like: `hide` leaves it out and `grey` shows it in grey.

A tool that is not installed appears neither in the line, nor in the menu, nor
in the table of `tell status`. `tell enable` and `tell disable` still accept its
name, and `status --json` lists every section.

## Layout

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

## Path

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
resizes the bars with it. Use `path: cwd` if you want the line to
track the working directory.

## Reading the state from the CLI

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

## What the CLI writes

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
- **Links are followed, never replaced**, so settings kept in dotfiles stay there.
  In a project, a link that leaves it is refused: it could bring a private file
  into the repository, or change one outside.
- **The Codex backend has the same ownership rule.** It round-trips TOML
  comments and formatting, touches only `tui.status_line`, and removes only the
  exact Telltales preset. A foreign list requires `--force` to replace and is
  never removed.

## Using the single file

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
