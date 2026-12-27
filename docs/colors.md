# The colour contract

This file is normative. `tests/` asserts against it; if a colour changes here it
changes in `telltales.py`, and vice versa.

## Palette

| Style | ANSI | Meaning across the whole line |
|---|---|---|
| `bright_black` | `90` | Installed, but not enabled in this project |
| `white` | `37` | Fitted, nothing to report |
| `cyan` | `36` | Healthy / current |
| `bold yellow` | `1;33` | Attend to it — work in progress, or gone stale |
| `bold red` | `1;31` | Broken, or actively losing information |
| `bold magenta` | `1;35` | A state this version does not recognise |
| `magenta` | `35` | Cancelled / neutral terminal state |

The convention is the automotive dashboard: **red means you cannot continue as
you are, amber means it needs attention, grey means the system is switched off here.** A tool
that is not installed is not drawn at all.

## `codex` / `kimi` / `kilo` / `api` / `cline` / `lumo` / `pi` / `agy`

The colour communicates two things in cascade: first whether the plugin is
enabled for this project, and if it is, the status of its last job. The job type
(rescue / review / adversarial) is deliberately not shown.

| Colour | Meaning |
|---|---|
| `bright_black` | **Plugin installed but disabled** in this project — only with `disabled: grey`; by default (`disabled: hide`) a disabled plugin is left off the line |
| `white` | Enabled, no jobs in this workspace |
| `bold yellow` | `queued`, `running` or `cancelling` — work in flight |
| `cyan` | `completed` |
| `bold red` | `failed` or `timeout` |
| `magenta` | `cancelled`, `interrupted` (agy: killed by a signal) or `abandoned` (lumo: its session ended first) — stopped from outside, not a job error |
| `bold magenta` | Some other status — the plugin's vocabulary has moved ahead of ours |

When the plugin is disabled, the job state is not even read: grey wins over any
stale job left on disk.

### How installation is detected

A plugin is installed when Claude Code's own registry,
`~/.claude/plugins/installed_plugins.json`, has an entry for it. If that file
cannot be read, a plugin named in any `enabledPlugins` counts. A plugin that is
not installed is not drawn, even when a shared project file enables it or
`disabled: grey` is set.

### How enablement is resolved

The `enabledPlugins` maps of the whole settings chain are merged, lowest
priority first:

```
~/.claude/settings.json                    (global)
<project_dir>/.claude/settings.json        (project — overrides global)
<project_dir>/.claude/settings.local.json  (project, ungitted)
/etc/claude-code/managed-settings.json     (enterprise)
```

Enabling per project is the normal case — you keep the delegation plugins on in
the repos where you use them and off everywhere else — so reading only the
global file gives the wrong answer.

`<project_dir>` comes from `workspace.project_dir` in the stdin payload: the
session root, which does **not** move when the cwd descends into a
subdirectory.

Keys are shaped `<plugin>@<marketplace>`; only the plugin half is compared, so
renaming a marketplace cannot break detection.

### How the job status is resolved

The workspace is resolved with `git rev-parse --show-toplevel`; with no git repo
it falls back to `workspace.project_dir` — not to the cwd, because then
descending into a subdirectory would change the workspace identity and the state
would appear to vanish. With a git repo the two coincide.

`telltales` then reads:

```
~/.claude/plugins/data/<plugin>/state/<slug>-<sha256[:16]>/state.json
```

replicating `workspaceStateSegment` from the plugins: the slug from the
workspace root as given, the hash from its `realpath`. Canonicalising both
halves would miss the plugin's directory whenever the root is a symlink.

## `jev`

The judgment plugin runs no jobs. The colour cascades through enablement, then
whether Jev can be consulted at all, then whether the newest decision logged in
this workspace was closed with `/jev:log --outcome`.

| Colour | Meaning |
|---|---|
| `bright_black` | **Plugin disabled** in this project |
| `bold red` | Enabled, but no credential in the environment — it cannot be consulted |
| `white` | Enabled, no decisions in this workspace |
| `bold yellow` | The newest decision has no outcome logged yet |
| `cyan` | The newest decision was closed |
| `magenta` | The newest decision was closed by a human overriding Jev |

Credentials and the log are detailed in
[the integration notes](integrations/jev-plugin.md).

## `handoff`

The kit persists session context into one state file per session,
`.handoff/claude-<session id>.md`, reinjected by a `SessionStart` hook. This
section warns when this session's file has stopped representing it.

| Colour | State | Meaning |
|---|---|---|
| not drawn | `absent` | Kit not installed in this project |
| `white` | `unregistered` | Installed, but its hooks are not registered — it reinjects nothing |
| `cyan` | `fresh` | Active and current (mark younger than the threshold, 45 minutes by default) |
| `bold yellow` | `stale` | Active but **old** — time to run `/handoff` |
| `bold red` | `missing` | Active with no state for this session — context is being lost |
| `bold red` | `unreadable` | No valid session id in the payload, or mark absent, malformed, or in the future |

The [Codex MCP provider](integrations/handoff-kit.md#codex) uses the same
states for the displayed Codex thread and checks registration on disk. Codex shows
hook approval separately in `/hooks`. Use `$handoff` to update the state.

**Installing and activating are separate axes**, and the section distinguishes
them: the scripts in `.claude/hooks/` decide whether it is drawn at all, and their
registration decides white vs. the rest.

Registration is validated **by content** — the registered command has to name
`load_handoff.py` / `precompact_check.py` — not by the mere presence of the
event key: other plugins register their own `SessionStart` too. Both
`settings.local.json` and `settings.json` are read.

The session id comes from the payload's `session_id` and is validated before
any path is formed; neither another session's state nor `.handoff/legacy.md`
counts for this one.

Age comes from the mark **declared in the body**
(`_Última actualización: YYYY-MM-DD HH:MM_`, searched in the first 10 lines),
never from the mtime: that is what the kit itself does, and
it stops a `touch` from passing a stale handoff off as fresh. A mark in the
future describes no age at all — it betrays a skewed clock or a hand edit — and
counts as unreadable. The threshold is 45 minutes unless the project sets
`antiguedad` in `.claude/handoff.json`.

> The `HANDOFF_*` constants mirror the kit's hooks. If they change there, they
> change here — see [the integration notes](integrations/handoff-kit.md).

## Codex inventory

The Rust provider shows a cyan active goal, green completion, red blockage
and yellow for pauses or limits. The number beside 🎯 counts tokens used
by the goal. When a budget exists it follows the slash.

The Rust [inventory](integrations/codex-native.md#optional-rust-inventory)
uses short server names. The built-in labels include `bl` for Blender,
`apps` for Codex Apps, `gh` for GitHub, `obs` for Obsidian Vault and
`rust` for Rust Anything.

| Server colour | Observation |
|---|---|
| Green | Codex reports a connected server |
| Cyan | A tool catalog is available but the connection state is unknown |
| Red with `!` | Connection, authentication or tool catalog error |
| Yellow | Neither a connection state nor a catalog is available |
| Grey | Starting, inactive, cancelled or disabled |

Each child thread contributes one status count. The model totals describe
the same set of children. A suffix such as `/1.2M` on `Sol×3` gives the
recorded token total for those three children. It appears only if all
three have a positive count.

| Agent indicator | Meaning |
|---|---|
| Yellow `●` | Active |
| Cyan `○` | Idle |
| Red `!` | Thread error |
| Grey `◌` | Unloaded with no turn status available |
| Grey `?` | Unknown or missing evidence of completion |
| Green `✓` | Last turn completed |
| Red `✗` | Last turn failed |
| Magenta `⊘` | Last turn interrupted |

## Bars (`ctx`, `5h`, `7d`)

| Fill | Colour |
|---|---|
| `< 40%` | `green` |
| `40–59%` | `yellow` |
| `≥ 60%` | `red` |

Filled and empty use **different glyphs** (`━` and `╌`), so the fill level stays
readable under `NO_COLOR`, in high-contrast themes, and when the line is copied
as plain text. A same-glyph bar reads as 100% full in all three cases.

The bar is 12 cells at full size and narrows to as few as 4 when the terminal
cannot fit the row otherwise. Colour is unaffected: the thresholds are read off
the percentage, never off the number of filled cells.

## `skills:G L +P`

Each counter is `cyan` when non-zero and `dim` when zero — a zero should recede,
not compete for attention.

## Verifying colours by hand

Colours do not survive a plain-text copy. To check them, look at the ANSI codes:

```bash
python3 examples/render.py examples/payloads/full.json \
  | cat -v | grep -oE '\^\[\[[0-9;]+m(codex|kimi|handoff)'
```

To sweep every state without depending on what is on disk, see
`examples/render.py --sweep`.
