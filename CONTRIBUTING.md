# Contributing

## Setup

```bash
pip install -e ".[dev]"
pytest
ruff check .
ruff format --check .
```

`ruff` is pinned in the `dev` extra. The formatter's output changes between
releases — 0.16 started reformatting fenced Python inside Markdown — so an
unpinned install makes CI disagree with a tree that is formatted locally.
Bumping the pin and reformatting is one commit.

## The shape of the project

`telltales.py` is a **single file**, deliberately. It is what users copy and what
`settings.json` points at, and a statusline is not worth an install step. Keep it
that way: no imports from sibling modules, no package layout.

The repo around it is tests, docs and fixtures.

Internally the file is ordered: config → render primitives → formatting helpers →
one block per section → registry → entry point. A new section is a
`render_*(data, cfg) -> Segment | None` function plus one line in `SECTIONS` and
one key in `DEFAULTS["sections"]`.

## Rules that are not negotiable

These are the reasons the project exists rather than being another
`claude-statusline`. A patch that breaks one will not be merged.

1. **Never traceback.** Every filesystem read, subprocess and parse is guarded.
   Bad input produces an empty line, never a stack trace in someone's terminal.
2. **Project-scoped means `project_dir`.** Anything answering "what is true of
   this project" reads `workspace.project_dir`, never the cwd. Only the prompt
   section follows the cwd.
3. **Colour is the contract.** [`docs/colors.md`](docs/colors.md) is normative.
   Change a colour there and in the source in the same commit, and update the
   test that pins it.
4. **The line must degrade without colour.** Anything conveying magnitude needs
   a non-colour channel too — that is why the bar has two glyphs.
5. **Rich stays behind the render primitives block.** Sections build `Segment`s
   and call `bar()`; they do not import from `rich` directly. Removing Rich
   should stay a one-block change.
6. **Declared beats inferred.** Where another tool declares its own state, mirror
   the declaration rather than guessing from the filesystem — and note the
   mirrored constants in a comment.

## Adding a telltale

A new rig section is worth adding when it satisfies all three:

- The condition is **silent** — the user would not otherwise find out it is wrong.
- It is **project-scoped** — the answer differs between repos.
- It fits in **one colour** — if you need to print a number, it is a gauge, not a
  tell-tale, and belongs in a different kind of section.

Document its colours in `docs/colors.md`, add an integration note under
`docs/integrations/` if it mirrors another tool's constants, and pin every state
transition in `tests/`.

## Tests

Tests import `telltales.py` by path (see `tests/conftest.py`) so they exercise
what actually ships. Use the `isolated_home` fixture whenever a test touches
settings or plugin data — nothing should read the developer's real `~/.claude`.

Every state a section can return needs a test, including the failure states.
Handoff, in particular, has six.

## Commits and releases

Conventional-ish subject lines (`fix:`, `feat:`, `docs:`, `test:`, `refactor:`).
Anything user-visible gets a `CHANGELOG.md` entry under `Unreleased` in the
same commit. `README.md` and `README.es.md` say the same thing and change together.

Releases: move the `Unreleased` block under a version heading, bump
`__version__` in `telltales.py` and `version` in `pyproject.toml`, tag `vX.Y.Z`.
