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
| 1 | Installed | `.claude/hooks/{load_handoff,precompact_check}.py` both exist | `absent` (hidden, or grey with `disabled: grey`) |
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
