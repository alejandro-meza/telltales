<div align="center">

# telltales

**A Claude Code statusline for your project's rig.**

Delegation plugins, handoff freshness, and which skills are *actually* loaded.
State lives in the colour, not in the width.

[![CI](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml/badge.svg)](https://github.com/alejandro-meza/telltales/actions/workflows/ci.yml)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-blue)](https://www.python.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Español](README.es.md) · [Colour contract](docs/colors.md) · [Design notes](docs/design.md)

</div>

---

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
  it about to hand you a stale `HANDOFF.md`?
- How many skills are genuinely loaded, as opposed to sitting in the plugin cache?

None of that is in the session JSON. It is inferred from the settings chain, the
plugin data directories and the project tree — the same way Claude Code itself
resolves them.

## What a tell-tale is

> *An indicator of malfunction or operation of a system, indicated by a binary
> (on/off) illuminated light, symbol or text legend.* — FMVSS 101

That is the design in one sentence. The `codex`, `kimi` and `handoff` sections
print **only their name**. No icons, no job types, no counters. The entire state
is the colour, following the dashboard convention: red means stop, amber means
attend to it, grey means the system is not fitted.

Terminal width is the scarcest resource on the line. A tell-tale costs six
characters and carries six states.

## Install

```bash
pip install rich          # required
pip install pyyaml        # optional: without it, all sections are on
```

Drop `telltales.py` anywhere and point Claude Code at it in
`~/.claude/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "python3 /path/to/telltales.py"
  }
}
```

Configuration is read in layers, lowest priority first. Each layer overrides
only the keys it declares, so a project that turns one section off keeps your
global preferences for the other eight:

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
| `user@host:cwd` | PS1-style, `$HOME` abbreviated to `~` |
| `Opus 5` | Active model, `Claude` prefix stripped |
| `ctx:━━╌ N% · Nk` | Context used. `· Nk` only when the payload carries `current_usage` |
| `5h:━━╌ N% 7d:━━╌ N%` | Rate limits — Pro/Max subscriptions only |
| `codex` | Delegation plugin: enabled here, and its last job — all by colour |
| `kimi` | Same |
| `handoff` | Context-persistence kit state in this project, by colour |
| `skills:G0 L2 +6` | Skill counter: **G**lobal, **L**ocal, **+**Plugins |
| `⏱ 8m` | Session duration, from the first transcript timestamp |

A disabled section, or one with nothing to say, leaves no dangling separator.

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
  handoff: true
  skills: true
  duration: true
```

Only the `sections:` key is read; anything else is ignored. The three rig
sections always scope to the current project — there is no global mode.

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
