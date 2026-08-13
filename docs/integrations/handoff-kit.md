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
