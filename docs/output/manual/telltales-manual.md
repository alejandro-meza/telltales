---
title: telltales
subtitle: Technical documentation
author: Documentación técnica
date: September 2026
lang: en-US
---

A Claude Code statusline for your project's rig: delegation plugins, handoff freshness, and which skills are actually loaded.


```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Contenido

1. Design notes: why it reads other tools' state

2. The colour contract

3. Integration: the delegation plugins

4. Integration: the HANDOFF kit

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

## Why `project_dir` and not the cwd

`workspace.project_dir` is the session root. It does not move when you `cd` into
a subdirectory; `cwd` does.

Every section that answers "what is true of this *project*" — plugin enablement,
job state, handoff, local skills — must key off `project_dir`. Keying off the cwd
produces a specific and confusing bug: descend two directories and your skills
drop to zero, your handoff goes grey, and the tool appears to have forgotten
about a rig that is still perfectly in place.

The only section that legitimately follows the cwd is the prompt, which is
showing you where you are.

## Why declared beats inferred

Handoff age could come from `HANDOFF.md`'s mtime. It does not, for two reasons.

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
- **No truncation.** A long cwd can push the line past the terminal width and
  leave the wrapping to Claude Code. Abbreviating intermediate path components
  (`~/w/d/status`) past a threshold is the likely answer, but it needs the actual
  terminal width, which the payload does not provide.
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
| `bright_black` | `90` | The system is not fitted in this project |
| `white` | `37` | Fitted, nothing to report |
| `cyan` | `36` | Healthy / current |
| `bold yellow` | `1;33` | Attend to it — work in progress, or gone stale |
| `bold red` | `1;31` | Broken, or actively losing information |
| `bold magenta` | `1;35` | A state this version does not recognise |
| `magenta` | `35` | Cancelled / neutral terminal state |

The convention is the automotive dashboard: **red means you cannot continue as
you are, amber means it needs attention, grey means the system is absent.**

## `codex` / `kimi`

The colour communicates two things in cascade: first whether the plugin is
enabled for this project, and if it is, the status of its last job. The job type
(rescue / review / adversarial) is deliberately not shown.

| Colour | Meaning |
|---|---|
| `bright_black` | **Plugin disabled** in this project |
| `white` | Enabled, no jobs in this workspace |
| `bold yellow` | `queued` or `running` — work in flight |
| `cyan` | `completed` |
| `bold red` | `failed` |
| `magenta` | `cancelled` |
| `bold magenta` | Some other status — the plugin's vocabulary has moved ahead of ours |

When the plugin is disabled, the job state is not even read: grey wins over any
stale job left on disk.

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

replicating `resolveStateDir` from the plugins. **Both** the slug and the hash
derive from the canonical (`realpath`) form of the workspace root — deriving one
from each yields two different directories for the same workspace whenever a
symlink is involved.

## `handoff`

The kit persists session context into a `HANDOFF.md` at the project root,
reinjected by a `SessionStart` hook. This section warns when that file has
stopped representing the session.

| Colour | State | Meaning |
|---|---|---|
| `bright_black` | `absent` | Kit not installed in this project |
| `white` | `unregistered` | Installed, but its hooks are not registered — it reinjects nothing |
| `cyan` | `fresh` | Active and current (mark under 45 minutes old) |
| `bold yellow` | `stale` | Active but **old** — time to run `/handoff` |
| `bold red` | `missing` | Active with no `HANDOFF.md` — context is being lost |
| `bold red` | `unreadable` | Mark absent, malformed, or in the future |

**Installing and activating are separate axes**, and the section distinguishes
them: the scripts in `.claude/hooks/` decide grey vs. the rest, and their
registration decides white vs. the rest.

Registration is validated **by content** — the registered command has to name
`load_handoff.py` / `precompact_check.py` — not by the mere presence of the
event key: other plugins register their own `SessionStart` too. Both
`settings.local.json` and `settings.json` are read.

Age comes from the mark **declared in the body**
(`_Last updated: YYYY-MM-DD HH:MM_` or `_Última actualización: …_`, searched in
the first 30 lines), never from the mtime: that is what the kit itself does, and
it stops a `touch` from passing a stale handoff off as fresh. A mark in the
future describes no age at all — it betrays a skewed clock or a hand edit — and
counts as unreadable.

> `HANDOFF_TIMESTAMP_RE` and `HANDOFF_STALE_MINUTES` mirror the kit's
> `precompact_check.py`. If they change there, they change here.

## Bars (`ctx`, `5h`, `7d`)

| Fill | Colour |
|---|---|
| `< 40%` | `green` |
| `40–59%` | `yellow` |
| `≥ 60%` | `red` |

Filled and empty use **different glyphs** (`━` and `╌`), so the fill level stays
readable under `NO_COLOR`, in high-contrast themes, and when the line is copied
as plain text. A same-glyph bar reads as 100% full in all three cases.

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

# Integration: delegation plugins (`codex`, `kimi`)

## What is read

```
~/.claude/plugins/data/<data_dir>/state/<slug>-<sha256[:16]>/state.json
```

| Section | `enabledPlugins` key | `data_dir` |
|---|---|---|
| `codex` | `codex@<marketplace>` | `codex-openai-codex` |
| `kimi` | `kimi@<marketplace>` | `kimi-kimi-plugin-cc` |

Note that the plugin name and the marketplace name are different things. The
data directory encodes both (`<plugin>-<marketplace>`), while `enabledPlugins`
keys them as `<plugin>@<marketplace>`. Only the plugin half is ever compared, so
a marketplace can be renamed without breaking detection.

In `telltales.py` the visible label and the enablement key are separate fields of
`DELEGATION_PLUGINS`, even though they currently hold the same string —
otherwise renaming a label would silently and permanently grey out a section.

## The state directory name

Reproduces `resolveStateDir` from the plugins' `state.mjs`:

```python
canonical = os.path.realpath(workspace_root)
slug = re.sub(r"[^a-zA-Z0-9._-]+", "-", os.path.basename(canonical)).strip("-") or "workspace"
digest = hashlib.sha256(canonical.encode()).hexdigest()[:16]
name = f"{slug}-{digest}"
```

Both halves derive from `canonical`. Taking the slug from the uncanonicalised
path and the hash from the canonical one produces two different directory names
for the same workspace as soon as a symlink is in the path — the state is
written under one and looked for under the other.

## Status vocabulary

Shared with the plugins: `queued`, `running`, `completed`, `failed`,
`cancelled`. Anything else renders in the "unknown" style rather than falling
through to idle, so a drift between the two repos shows up instead of hiding.

## Known limit: the tmpdir fallback

The plugins resolve their state root from `CODEX_PLUGIN_DATA` /
`KIMI_PLUGIN_DATA`, which their `SessionStart` hooks export. A job that runs
**without** those variables set — invoking the companion by hand, or enabling
the plugin mid-session — writes its state to a fallback under:

```
<tmpdir>/{codex,kimi}-companion/
```

`telltales` does not read that path, so the section stays idle (white) even
though the job completed.

**Status:** open. Reading the fallback as a secondary location would close it
without changing the contract, at the cost of one more stat per render and some
ambiguity about which of two states is newer.

## Keeping in sync

If the plugins change any of the following, this file and `telltales.py` change
with them:

- the `resolveStateDir` algorithm
- the status vocabulary
- the shape of `state.json` (`{"jobs": [...]}` with a per-job `status`)
- the data directory naming convention

`tests/test_rig.py` pins the current behaviour of all four.

```{=openxml}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
```

# Integration: the HANDOFF kit

The kit persists session context into a `HANDOFF.md` at the project root and
reinjects it through a `SessionStart` hook. The `handoff` telltale answers one
question: **is that file still representing this session?**

## Four independent conditions

The section resolves them in order and stops at the first failure.

| # | Condition | Checked by | Failing state |
|---|---|---|---|
| 1 | Installed | `.claude/hooks/{load_handoff,precompact_check}.py` both exist | `absent` (grey) |
| 2 | Registered | a registered hook command *names* each script | `unregistered` (white) |
| 3 | Present | `HANDOFF.md` exists at the project root | `missing` (bold red) |
| 4 | Fresh | declared mark is under 45 minutes old | `stale` (bold yellow) |

Installing and activating are separate axes in the kit, and the section keeps
them separate. A kit whose scripts are in place but whose hooks were never
registered reinjects nothing — that is a real and easily-missed condition, and it
deserves its own colour rather than being lumped in with "not installed".

## Why registration is validated by content

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "command": "python3 .claude/hooks/load_handoff.py" }] }],
    "PreCompact":   [{ "hooks": [{ "command": "python3 .claude/hooks/precompact_check.py" }] }]
  }
}
```

Other plugins register their own `SessionStart`. The mere presence of the event
key proves nothing, so the check requires that some registered command for that
event contains the kit's script filename.

Both `.claude/settings.local.json` and `.claude/settings.json` are read, so it
does not matter whether the registration is gitted.

## Why the mark, not the mtime

```
_Last updated: 2026-08-12 14:30_
_Última actualización: 2026-08-12 14:30_
```

Searched in the first 30 lines of the body, both spellings accepted.

The kit itself writes and reads this mark, and mirroring it is the point: two
components disagreeing about what "stale" means is worse than either being
slightly wrong. It also stops a `touch`, a formatter, or a `git checkout` from
resetting the mtime and passing a two-day-old handoff off as fresh.

A mark in the **future** counts as `unreadable`, not `fresh`. It describes no age
at all — it betrays a skewed clock or a hand edit — and reading it optimistically
would mean inferring "just written" from evidence that something is broken.

## Mirrored constants

| Constant | Value | Mirrors |
|---|---|---|
| `HANDOFF_TIMESTAMP_RE` | see source | the kit's `precompact_check.py` |
| `HANDOFF_STALE_MINUTES` | `45` | idem |
| `HANDOFF_SCAN_LINES` | `30` | idem, relaxed |
| `HANDOFF_HOOKS` | `{SessionStart: load_handoff.py, PreCompact: precompact_check.py}` | the kit's installer |

**If they change in the kit, they change here.** `tests/test_handoff.py` pins
every state transition, including the future-mark and touch-resistance cases.
