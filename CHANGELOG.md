# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning follows [SemVer](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] — 2026-08-30

First public release. Renamed from an internal `statusline.py`; the sections and
the colour vocabulary are carried over, everything below is new or fixed.

### Added

- `handoff` telltale: four independent conditions (installed / registered /
  present / fresh), each with its own colour.
- `codex` and `kimi` telltales: plugin enablement resolved through the full
  settings chain, then the last job's status — all encoded in colour.
- `skills:G L +P` counter, counting only genuinely active plugin skills.
- Config lookup via `$TELLTALES_CONFIG` → `~/.claude/telltales.yaml` → sibling
  file, so the script can live anywhere.
- A distinct style for job statuses this version does not recognise, instead of
  degrading them to idle.
- `examples/render.py`, with `--sweep` to exercise every rig state without
  touching the disk.
- Test suite covering every handoff state transition, the enablement chain,
  workspace identity under symlinks, and the render contract.
- `NO_COLOR` support.
- `--version`.

### Fixed

- Malformed or empty stdin no longer raises; the line renders blank instead.
- A section that raises is dropped without taking the rest of the line with it.
- `sections:` present but empty in the YAML no longer crashes on startup.
- `$HOME` is abbreviated by path component, not string prefix — `/rootkit` no
  longer renders as `~kit`.
- Local skills key off `project_dir`, so descending into a subdirectory no
  longer reports zero.
- The last job is selected by timestamp rather than array position.
- `workspace_root` is memoised, so `codex` and `kimi` no longer spawn one
  `git rev-parse` each on every render.
- The state directory's slug and hash both derive from the canonical path, so a
  symlinked workspace resolves to one directory rather than two.
- The context percentage prefers the reported `used_percentage` (what
  `/context` shows) over one recomputed from the window size, and is clamped.
- Handoff hook registration is read from `settings.json` as well as
  `settings.local.json`.
- The timestamp scan covers 30 body lines rather than 10, so a longer header no
  longer reads as unreadable.
- The bar uses distinct glyphs for filled and empty, so fill level survives
  `NO_COLOR`, high-contrast themes and plain-text copies.
- `USER` falling back to `getpass.getuser()`.
- Token formatting keeps a decimal below 10k (`1.5k`, not `2k`).

### Removed

- `statusline.sh`, the early bash variant. It had drifted (it rendered
  `Claude Opus 5` as `Claude`) and covered four of nine sections. The
  dependency-free variant is a goal for the Python script itself, tracked
  against the Rich removal.

[Unreleased]: https://github.com/alejandro-meza/telltales/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/alejandro-meza/telltales/releases/tag/v0.1.0
