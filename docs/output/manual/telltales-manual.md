---
title: telltales
subtitle: Technical documentation
author: Alejandro Meza
date: December 2026
lang: en-US
---

A Claude Code statusline and Codex-native status preset for your project's rig: delegation plugins, handoff freshness, and active skills.


```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Contents

1. Design notes: why it reads other tools' state

2. The colour contract

3. Integration: the delegation plugins

4. Integration: the jev judgment plugin

5. Integration: the HANDOFF kit

6. Integration: the Codex status line

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Design notes

## The question this answers

Claude Code hands a statusline a JSON payload describing the *session*: model,
context window, rate limits, cwd, transcript path. Practically every statusline
in the ecosystem renders that payload prettily and stops there.

`telltales` treats the payload as a starting point rather than the subject. The
interesting question, once you run more than one agent-adjacent tool in a repo,
is not "how many tokens have I used" — the answer is on screen already — but
**"is the apparatus around this session actually wired up?"**

Three failures motivated it, all silent:

1. A delegation plugin was enabled globally but off in the repo I was in, so
   `/codex` did nothing and I did not find out for twenty minutes.
2. A `HANDOFF.md` was two days old. The `SessionStart` hook dutifully reinjected
   it, and I spent a while acting on stale context.
3. A skill I was sure was loaded was actually an old version sitting in
   `~/.claude/plugins/cache/`, from a plugin I had since disabled.

None of those are session state. All three are one filesystem read away, and all
three are exactly the kind of thing a dashboard warning light is for.

## Why the sections show only a name

The obvious design is `codex:completed` or `⚡ codex (review, 2m)`. Both were
tried and both are wrong for the same reason: **the line has a width budget and
this information has a very low duty cycle.** Ninety-five percent of the time the
right answer is "fine, carry on", which deserves zero characters of explanation.
The remaining five percent needs to be impossible to miss.

That is precisely what an automotive tell-tale is optimised for, and the
regulatory definition (FMVSS 101, ECE) says so outright: *a binary indicator of
malfunction or operation.* The oil light does not print a pressure reading. It is
dark, or it is red.

So each rig section costs a fixed six-or-seven characters and carries its whole
state in the colour. `codex` in grey is a different sentence from `codex` in bold
red, and neither one costs more than the other.

The corollary is that **the colour vocabulary is the API**, which is why
colors.md is normative and the tests assert against it.

## Why the line breaks between blocks and never inside one

A terminal too narrow for one row gets several, and the break lands only
between identity, session and rig. The alternative — filling each row to the
column and letting the break fall wherever it lands — reads as wrapped text,
not as a dashboard: `codex` and `kimi` and `handoff` mean what they mean
against each other, and a row boundary through the middle of them costs more
than the row it saves.

So a block is the atom. Packing is greedy, which keeps the layout monotonic in
the width: widen the terminal and rows merge, narrow it and they split, with no
threshold where the whole line rearranges itself. A block wider than the
terminal keeps its row and wraps — the honest failure, and the one the
truncation question above is still open on.

The width itself cannot be measured from inside the script: Claude Code
captures stdout into a pipe, so `tput cols` and every language-level equivalent
see nothing. It exports `$COLUMNS` and `$LINES` from its own terminal before
running the command, and that is the only handle there is. When it is absent
the line falls back to a single row, because a wrong guess about the terminal
is worse than the long line every earlier version printed.

## Why `project_dir` and not the cwd

`workspace.project_dir` is the session root. It does not move when you `cd` into
a subdirectory; `cwd` does.

Every section that answers "what is true of this *project*" — plugin enablement,
job state, handoff, local skills — must key off `project_dir`. Keying off the cwd
produces a specific and confusing bug: descend two directories and your skills
drop to zero, your handoff disappears, and the tool appears to have forgotten
about a rig that is still perfectly in place.

The prompt is the one section that could legitimately follow the cwd, since it
is showing you where you are — and for two versions it did. It now pins to
`project_dir` by default, because in practice the cwd moves for reasons that
have nothing to do with where you are working: a command run against another
tree, a tool that leaves you somewhere else. Each move rewrites the widest
block on the line, which after the reflow landed also re-splits the rows and
resizes the bars. A line that rearranges itself because of a `cd` is reporting
on the shell, not on the project.

`path: cwd` restores the old behaviour for anyone who wants the line to track
the working directory. With the default, every section on the line now answers
for the same place.

## Why declared beats inferred

Handoff age could come from the state file's mtime. It does not, for two reasons.

The first is correctness: any tool that rewrites the file — a formatter, a
`touch`, a git checkout — resets the mtime without the content having been
refreshed, and a stale handoff starts reading as fresh. The failure is silent and
in the dangerous direction.

The second is that the kit itself reads the mark declared in the body. Two
components disagreeing about what "stale" means is worse than either definition
being slightly wrong, so `telltales` mirrors the kit rather than inventing its
own measure. The mirrored constants are called out in the source with a note to
keep them in sync.

The same reasoning makes a *future* mark unreadable rather than fresh. A stamp
an hour ahead does not describe an age; it describes a skewed clock or a hand
edit. Treating it as "very recently written" would be inferring the most
optimistic thing from evidence that something is wrong.

## Why unknown gets its own colour

Job statuses are a contract between two repositories that version independently.
If the plugin adds `timed_out` and this file has never heard of it, the old
behaviour — falling through to the idle style — makes the divergence invisible,
and worse, makes a timed-out job look like a quiet workspace.

Giving unknown states a loud colour of their own turns a silent drift into a
visible one. The cost of a false alarm here is a moment of confusion; the cost of
the silence is trusting a wrong reading.

## Why the bar uses two glyphs

The original used `━` for both filled and empty, distinguished only by the `dim`
attribute. That is invisible under `NO_COLOR`, invisible in high-contrast
terminal themes that flatten `dim`, and invisible the moment anyone copies the
line into an issue — in every one of those cases a 1% bar reads as 100% full.

Two glyphs cost nothing and make the fill level survive the loss of colour. The
colour then carries severity, which is a separate axis and degrades gracefully.

It also survives compression. The bars are the only part of the line whose
width is negotiable — every other character is a value or a label — so a
terminal that cannot fit the session block takes it out of them rather than
truncating the row. `BAR_WIDTH` is a maximum, not a size, and the floor is four
cells: 25% per cell still separates "just started" from "half" from "nearly
full", and below that the bar has stopped carrying the reading. All bars narrow
by the same amount, because they are read against each other and two scales on
one line would be a lie.

## Why it never tracebacks

A statusline runs on every render. If it throws, the user sees a stack trace
where their prompt should be, on every keystroke, and their only recourse is to
go edit `settings.json`. The blast radius of a bug is therefore much larger than
the bug.

So: bad stdin returns an empty line, a section that raises is dropped and the
rest of the line still renders, and every filesystem read is guarded. A missing
section is a small, self-explanatory degradation. A traceback is not.

## Open questions

- **Rich costs about 56 ms of the ~89 ms render.** It is used only to
  concatenate styled text into one line. All of it is confined to the render
  primitives block so it can be swapped for hand-rolled ANSI without touching a
  single section. Whether to do that is a question of whether ~60 ms per render
  is felt in practice.
- **No truncation of text.** The line reflows between blocks when `$COLUMNS`
  says it must, and the bars compress, but no *text* is abbreviated: a long cwd
  still pushes the identity block past the width and leaves the wrap to Claude
  Code — that block has no bars to give. Abbreviating intermediate path components (`~/w/d/status`) past a
  threshold is the likely answer. Width is no longer the obstacle it was — the
  payload still does not carry it, but Claude Code exports `$COLUMNS` before
  running the command.
- **The tmpdir fallback.** See
  integrations/delegation-plugins.md.

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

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
the integration notes.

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

The Codex MCP provider uses the same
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
> change here — see the integration notes.

## Codex inventory

The Rust provider shows a cyan active goal, green completion, red blockage
and yellow for pauses or limits. The number beside 🎯 counts tokens used
by the goal. When a budget exists it follows the slash.

The Rust inventory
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

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Integration: delegation plugins (`codex`, `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`)

Only [codex-plugin-cc](https://github.com/openai/codex-plugin-cc) is public. The
other plugins are not publicly available; this page records what `telltales`
expects from them.

## What is read

```
~/.claude/plugins/data/<data_dir>/state/<slug>-<sha256[:16]>/state.json
```

| Section | `enabledPlugins` key | `data_dir` |
|---|---|---|
| `codex` | `codex@<marketplace>` | `codex-openai-codex` |
| `kimi` | `kimi@<marketplace>` | `kimi-kimi-plugin-cc` |
| `kilo` | `kilo@<marketplace>` | `kilo-kilo-plugin-cc` |
| `api` | `api@<marketplace>` | `api-api-plugin-cc` |
| `cline` | `cline@<marketplace>` | `cline-cline-plugin-cc` |
| `lumo` | `lumo@<marketplace>` | `lumo-lumo-plugin-cc` |
| `pi` | `pi@<marketplace>` | `pi-pi-plugin-cc` |
| `agy` | `agy@<marketplace>` | `agy-antigravity-agy` |

A section exists only if the plugin is installed. That comes from
`~/.claude/plugins/installed_plugins.json`; see
the colour contract.

Note that the plugin name and the marketplace name are different things. The
data directory encodes both (`<plugin>-<marketplace>`), while `enabledPlugins`
keys them as `<plugin>@<marketplace>`. Only the plugin half is ever compared, so
a marketplace can be renamed without breaking detection.

In `telltales.py` the visible label and the enablement key are separate fields of
`DELEGATION_PLUGINS`, even though they currently hold the same string —
otherwise renaming a label would silently and permanently grey out a section.

## The state directory name

Reproduces `workspaceStateSegment` from the plugins' `state.mjs`:

```python
canonical = os.path.realpath(workspace_root)
slug = re.sub(r"[^a-zA-Z0-9._-]+", "-", os.path.basename(workspace_root)).strip("-") or "workspace"
digest = hashlib.sha256(canonical.encode()).hexdigest()[:16]
name = f"{slug}-{digest}"
```

The slug comes from the root **as given** and only the hash from its `realpath`.
That is what the fleet does, except pi (codex, kimi, kilo, api and jev
were checked in their installed `state.mjs` / `data-dir.mjs` on 2026-10-28, and
cline 0.1.1 on 2026-12-03), so
`telltales` copies it rather than correcting it. Canonicalising both halves
would look under the target's name while the plugin writes under the alias's
whenever the root is reached through a symlink.

In practice the two only diverge outside a git repo: `git rev-parse
--show-toplevel` already returns a resolved path.

## Status vocabulary

Shared with the plugins: `queued`, `running`, `completed`, `failed`,
`cancelled`. Anything else renders in the "unknown" style rather than falling
through to idle, so a drift between the two repos shows up instead of hiding.

## Known limit: the tmpdir fallback

The plugins resolve their state root from `CODEX_PLUGIN_DATA` /
`KIMI_PLUGIN_DATA` / `KILOCC_PLUGIN_DATA` / `CLAUDEAPI_PLUGIN_DATA` /
`CLINECC_PLUGIN_DATA` / `LUMOCC_PLUGIN_DATA` / `PICC_PLUGIN_DATA` (kilo, api,
cline, lumo and pi do not follow the `<PLUGIN>_`
prefix the other two suggest — check `state.mjs` before assuming otherwise),
which their `SessionStart` hooks export. A job that runs **without** those
variables set — invoking the companion by hand, or enabling the plugin
mid-session — writes its state to a fallback under:

```
<tmpdir>/{codex,kimi,kilo,api}-companion/
<tmpdir>/cline-companion-<uid>/
<tmpdir>/{lumo,pi}-companion-<uid>/
```

`telltales` does not read that path, so the section stays idle (white) even
though the job completed.

**Status:** open. Reading the fallback as a secondary location would close it
without changing the contract, at the cost of one more stat per render and some
ambiguity about which of two states is newer.

### cline before 0.3.0

Up to 0.2.0, cline had no variable of its own: its hook re-exported the host's
`CLAUDE_PLUGIN_DATA` into the shared session environment, where goose, kiro and
opencode export the same name. With any of them enabled in the same session,
a cline job could land in another plugin's data directory and the `cline`
section stayed idle. From 0.3.0 the state root is `CLINECC_PLUGIN_DATA`, then
`CLAUDE_PLUGIN_DATA` only when it names cline's own directory, then
`~/.claude/plugins/data/cline-cline-plugin-cc`; jobs that 0.2.0 wrote elsewhere
are imported into that index on first load. The path `telltales` reads did not
change.

## Keeping in sync

If the plugins change any of the following, this file and `telltales.py` change
with them:

- the `resolveStateDir` algorithm
- the status vocabulary
- the shape of `state.json` (`{"jobs": [...]}` with a per-job `status`)
- the data directory naming convention

`tests/test_rig.py` pins the current behaviour of all four.

## lumo, pi and agy

Added 2026-12-16. Checked against lumo 0.1.0 and agy 0.8.5 as installed, and
pi-plugin-cc 0.1.0 from its source (pi was not installed when this was written, so its
`enabledPlugins` key and data directory were read from `plugin.json` and
`state.mjs`, not observed).

- All three write `state/<slug>-<sha256[:16]>/state.json` with a `jobs` array
  stamped with `updatedAt`, so they use the shared reader unchanged.
- **Statuses beyond the original five:** agy writes `cancelling`, `timeout` and
  `interrupted`; lumo writes `abandoned` (a session ended with the job running).
  They are in `STATUS_STYLES`; see `docs/colors.md`.
- **pi canonicalises the slug too.** Its `workspaceSegment` takes the basename of
  the `realpath`ed root, while the fleet (and `telltales`) take the basename of
  the root as given. The two differ only when the project is reached through a
  symlink with a different name; there the `pi` section stays idle.
- **agy's marketplace is `antigravity-agy`**, which is why its data directory
  reads `agy-antigravity-agy` rather than `agy-agy-plugin-cc`.

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Integration: the jev judgment plugin

The plugin is not publicly available. This page records the state `telltales`
reads from it.

`jev-plugin-cc` asks Jev (TypeSafe) a typed question about a state —
`noul`, `choice` or `score` — logs the decision, and expects the outcome to be
logged once it has been acted on (`/jev:log --outcome <id> --accepted` or
`--override <value>`). It runs no jobs, so the `jev` telltale cannot reuse the
delegation plugins' job vocabulary. It answers two other questions instead:
**can Jev be consulted from here, and was the last decision closed?**

## The cascade

| # | Condition | Checked by | Failing state |
|---|---|---|---|
| 1 | Enabled | `jev@<marketplace>` in the settings chain | hidden, or grey with `disabled: grey` |
| 2 | Can be consulted | a credential in the environment | `bold red` |
| 3 | Has decided here | a decision in this workspace's log | `white` |
| 4 | Closed | the newest decision has an outcome | `bold yellow` |

A closed decision is `cyan`, or `magenta` when a human overrode Jev.

Enablement is resolved exactly as for the delegation plugins — see
delegation-plugins.md. Grey wins over everything: a
disabled plugin's log is not even opened.

## Credentials

Mirrors `resolveConfig` in the plugin's `client.mjs`:

| Environment | Can be consulted |
|---|---|
| `JEV_PLUGIN_BACKEND=openrouter` | only with `OPENROUTER_API_KEY` |
| `JEV_PLUGIN_BACKEND=typesafe` | only with `TYPESAFE_API_KEY` |
| `JEV_PLUGIN_BACKEND` set to anything else | no — the plugin rejects it |
| unset | with either key |

An empty value counts as absent. A missing credential paints red even over a
log full of closed decisions: nothing logged matters if Jev cannot be asked
anything now.

The statusline sees **the environment Claude Code was launched with**. The
plugin's commands run through the Bash tool, which also loads the shell
profile, so a key that is only set in `~/.bashrc` can reach the plugin and still
read red here. Export it before launching Claude Code.

## The decision log

```
~/.claude/plugins/data/jev-jev-plugin-cc/state/<slug>-<hash16>/decisions.jsonl
```

The `<slug>-<hash16>` segment is the same one the delegation plugins use,
slug from the git root as given, hash from its `realpath`; `JEV_PLUGIN_DATA`, when set, replaces the
data dir as it does in the plugin.

The log is append-only: one row per answered question, all rows of one
decision written together, and `{"type": "outcome", …}` rows that only ever
follow their decision. Every row carries the full `state`, so the file is read
**from the end**, a block at a time, until the newest decision turns up. By
then every outcome of that decision has been seen; a later outcome wins, as in
the plugin's `groupDecisions`. A cut or foreign line is skipped.

## Mirrored constants

| Constant | Value | Mirrors |
|---|---|---|
| `JEV_DATA_DIR` | `jev-jev-plugin-cc` | `PLUGIN_DATA_DIR_NAME` in `data-dir.mjs` |
| `JEV_DATA_ENV` | `JEV_PLUGIN_DATA` | `PLUGIN_DATA_ENV_OWN` |
| `JEV_LOG_NAME` | `decisions.jsonl` | `LOG_FILE_NAME` in `decision-log.mjs` |
| `JEV_BACKEND_ENV`, `JEV_BACKEND_KEYS` | `JEV_PLUGIN_BACKEND`, `{openrouter, typesafe}` | `BACKENDS` / `resolveConfig` in `client.mjs` |

Verified against jev-plugin-cc v0.5.0 (2026-10-07), including the newest
decision's state in five real workspace logs against the plugin's own
`groupDecisions`. **If they change in the plugin, they change here.**
`tests/test_jev.py` pins the cascade, the log reading and the credential rules.

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Integration: the HANDOFF kit

The kit is not publicly available. This page records the state `telltales`
reads from it.

The kit persists session context into one state file **per session** —
`.handoff/claude-<session id>.md` — and reinjects it through a `SessionStart`
hook. The `handoff` telltale answers one question: **is this session's state
still representing it?**

Up to kit v0.32 the state was a single `HANDOFF.md` at the project root. Since
v0.33.0 that file belongs to nobody: `handoff update` moves it to
`.handoff/legacy.md`, and the telltale reads neither.

## Codex

The MCP provider reads the Codex installation of the kit. It checks
`.codex/hooks/{load_handoff,precompact_check}.py` and the corresponding
`SessionStart` and `PreCompact` commands in `.codex/hooks.json`. The two
checks describe registration on disk. Codex also requires project trust
and hook approval. Check those in Codex with `/hooks`.

The only eligible state file is `.handoff/codex-<thread.id>.md`, keyed to
the displayed thread on each resource read. The threshold comes from
`antiguedad` in `.codex/handoff.json`. The validation, timestamp and colour
rules below apply to both harnesses. The Codex paths were checked against
HANDOFF 0.37.0.

## Four independent conditions

The section resolves them in order and stops at the first failure. The
paths in this table are for Claude Code.

| # | Condition | Checked by | Failing state |
|---|---|---|---|
| 1 | Installed | `.claude/hooks/{load_handoff,precompact_check}.py` both exist | `absent` (not drawn) |
| 2 | Registered | a registered hook command *names* each script | `unregistered` (white) |
| 3 | Present | `.handoff/claude-<session_id>.md` exists | `missing` (bold red) |
| 4 | Fresh | declared mark is younger than the project's threshold | `stale` (bold yellow) |

Installing and activating are separate axes in the kit, and the section keeps
them separate. A kit whose scripts are in place but whose hooks were never
registered reinjects nothing — that is a real and easily-missed condition, and it
deserves its own colour rather than being lumped in with "not installed".

## Whose state

The session id comes from the statusline payload's `session_id`, the same id the
kit's hooks read from `CLAUDE_CODE_SESSION_ID`. It is validated against
`[A-Za-z0-9_-]+` before any path is formed, exactly as the kit does: an id with
a separator must not reach any other file.

Without a valid id there is no state to speak of, and the section shows
`unreadable`. It never falls back to another session's file or to
`legacy.md` — that would report on somebody else's work. A session that has not
written its state yet is `missing` even when `legacy.md` exists; the kit offers
`handoff copy legacy --escribir` to seed it.

## Why registration is validated by content

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "command": "${CLAUDE_PROJECT_DIR}/.claude/hooks/load_handoff.py" }] }],
    "PreCompact":   [{ "hooks": [{ "command": "${CLAUDE_PROJECT_DIR}/.claude/hooks/precompact_check.py" }] }]
  }
}
```

Other plugins register their own `SessionStart`. The mere presence of the event
key proves nothing, so the check requires that some registered command for that
event contains the kit's script filename. The kit's third hook,
`prompt_check.py` (`UserPromptSubmit`), is not required.

Both `.claude/settings.local.json` and `.claude/settings.json` are read, so it
does not matter whether the registration is gitted.

## Why the mark, not the mtime

```
_Última actualización: 2026-08-12 14:30_
```

Searched in the first 10 lines of the body. A line whose date cannot exist is
skipped and the search goes on, as the kit does.

The kit itself writes and reads this mark, and mirroring it is the point: two
components disagreeing about what "stale" means is worse than either being
slightly wrong. It also stops a `touch`, a formatter, or a `git checkout` from
resetting the mtime and passing a two-day-old handoff off as fresh.

A mark in the **future** counts as `unreadable`, not `fresh`. It describes no age
at all — it betrays a skewed clock or a hand edit — and reading it optimistically
would mean inferring "just written" from evidence that something is broken.

## The project's threshold

The default is 45 minutes. A project can choose its own with `antiguedad` in
`.claude/handoff.json`:

```json
{ "antiguedad": 90 }
```

It is read the way the kit reads it: a positive integer, booleans excluded, and
anything broken — the file, its shape, or the knob — falls back to the default.

## Mirrored constants

| Constant | Value | Mirrors |
|---|---|---|
| `HANDOFF_TIMESTAMP_RE` | see source | `TIMESTAMP_RE` in the kit's hooks |
| `HANDOFF_SCAN_LINES` | `10` | `timestamp_from_body()` |
| `HANDOFF_STALE_MINUTES` | `45` (default) | `STALE_MINUTES` |
| `HANDOFF_CONFIG`, `HANDOFF_CONFIG_STALE_KEY` | `handoff.json`, `antiguedad` | `CONFIG_NAME`, `CONFIG_KEY_ANTIGUEDAD` |
| `HANDOFF_STATE_DIR`, `CLAUDE.name`, `HANDOFF_STATE_ID_RE` | `.handoff`, `claude`, `[A-Za-z0-9_-]+` | `session_state_path()` |
| `HANDOFF_HOOKS` | `{SessionStart: load_handoff.py, PreCompact: precompact_check.py}` | the kit's installer |

Verified against kit v0.34.0 (2026-10-07). **If they change in the kit, they
change here.** `tests/test_handoff.py` pins every state transition, including
the future-mark, touch-resistance, foreign-session and path-traversal cases.

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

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
tell install --backend codex-native

# Global registration
tell install --backend codex-native --write

# Project registration
tell install --backend codex-native \
  --project-path /work/project --write

# Inspect as text or JSON
tell status --backend codex-native
tell status --backend codex-native --json

# Remove only a preset owned by Telltales
tell uninstall --backend codex-native --write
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
| `handoff` | HANDOFF registration and freshness for the displayed thread. Omitted if the workspace is unavailable on the provider host |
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
  Run `tell inventory` to see the full names and tool counts.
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
colour and symbol key.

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
