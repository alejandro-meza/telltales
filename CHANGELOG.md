# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning follows [SemVer](https://semver.org/spec/v2.0.0.html).

None of these versions has been published on PyPI yet, and the ones up to
0.5.0 were internal milestones.

## Unreleased

### Added

- A new full-screen menu, the same in Rust and Python. It previews the line while
  you edit, changes several sections with one save, says which file wins and
  installs or uninstalls after showing the plan. The Rust one also has the
  Codex custom footer and its inventory settings.
- The READMEs show the menu and the line in colour.
- The menu speaks English and Spanish. Switch with `L`, with
  `tell language en|es` or with `TELLTALES_LANG`.

### Changed

- Shorter READMEs, with a colour key, a Python and Rust comparison and how to
  uninstall. The details moved to `docs/configuration.md`.
- The Python package depends on prompt_toolkit directly instead of on
  questionary.
- `NO_COLOR` keeps the full-screen menu, without colour. `--plain` still
  opens the numbered one.
- A new logo in the menu.
- A tool that is not installed no longer appears in the line, the menu or the
  table of `tell status`, whether it is a plugin or the handoff kit. `disabled:
  grey` now applies to installed plugins that are not enabled.
- The management command is now `tell`. `telltales` still works as an alias,
  and existing registrations need no change.
- The automatic Rust footer for Codex starts with `user@host:path`, model
  and reasoning level, followed by the context and quota bars.
- CI also runs the Python tests on 3.14.
- The Python package requires Typer 0.13 or newer. With older versions every
  command printed the version and exited.

### Security

- Opening a project can no longer hang the line or fill the memory with a pipe, a
  device, a huge file or nested YAML merges in its `.claude` or `.codex` folder. A
  bad YAML tag only skips its file.
- Names and values that come from a project are printed without terminal codes.
- `install`, `uninstall`, `enable`, `disable` and `set` refuse a project file that is
  a link to somewhere outside the project. They used to copy the private file into
  the repository, or change it.
- A link to your own dotfiles is followed instead of replaced with a file.
- Git and Codex are looked up only in absolute PATH entries, so a project cannot
  provide them.
- The Codex footer ignores project markers that another user left in a shared folder.

### Fixed

- `tell install` and `tell uninstall` leave alone a status line that only
  mentions `telltales.py`, in another file name or as another tool's argument.
- `examples/render.py --sweep` runs again.
- The READMEs describe the skill count and the hidden sections accurately.
- The READMEs install the Python package from GitHub. They pointed at PyPI,
  where Telltales has not been published yet.
- The architecture map covers the Rust executable, its Codex provider and the
  background inventory. Its `telltales.py` line references are current again. It
  is now in English.

## 0.5.0 · 2026-12-16

### Added

- The Rust Codex footer shows the current thread's goal status and token
  budget. An optional `tokens` section reports cumulative thread usage.
- Automatic layout puts context, goal and agent activity first and lets
  Codex wrap each quota window independently.
- On compatible Unix profiles, inventory refreshes use local Codex turn
  metadata for direct children. Active groups refresh as often as every
  five seconds. Model counts include recorded token usage when available.
- A standalone Rust build for Claude Code, Codex MCP and the management CLI.
  The Python implementation remains available as the reference.
- Rust commands for registering the Codex MCP provider and configuring its
  sections. `inventory --auto` enables background refreshes per project.
  `inventory --no-auto` stops them and `--write` saves a one-time sample.
- Compact colour indicators for individual MCP servers, enabled skill
  counts and a breakdown of child threads by model and latest turn state.
- Global Codex inventory refresh for trusted projects with
  `inventory --global --auto`. Exclude a project with `inventory --no-auto`
  and restore inheritance with `inventory --inherit`.
- The Linux Rust MCP provider reloads after an atomic binary replacement
  at the registered path while keeping the Codex connection open.
- The Codex MCP provider shows HANDOFF freshness for the displayed thread
  and thread age for UUIDv7 IDs. It reads Codex-specific YAML layers for
  section visibility, path and layout. The native preset is unchanged.
- A `disabled` option. The default, `hide`, leaves plugins that are not enabled
  for the project off the line, so only the ones you can use show up (`codex`,
  `kimi`, `kilo`, `api`, `cline`, `lumo`, `pi`, `agy`, `jev`). `grey` restores
  the previous grey label. **Behaviour change:** the default used to be grey.
- `lumo`, `pi` and `agy` tell-tales for lumo-plugin-cc, pi-plugin-cc and
  antigravity-plugin-cc. They share the delegation plugins' `state.json` schema
  and render like `codex`. The status vocabulary grows to cover what they write:
  `cancelling` (yellow), `timeout` (red), and `interrupted` / `abandoned`
  (magenta, like `cancelled`).
- A `cline` tell-tale for cline-plugin-cc, which delegates to Cline CLI. It
  shares the delegation plugins' `state.json` schema and status vocabulary, so
  it renders like `codex`, `kimi`, `kilo` and `api`.
- An experimental MCP status line provider for Codex CLI 0.172.0. Select
  **Telltales** in `/statusline` to see the current directory, model, reasoning
  effort, and coloured bars for context usage and available quota windows.
- An `api` tell-tale for api-plugin-cc, which delegates to `claude -p` billed
  to API credits. It shares the delegation plugins' `state.json` schema and
  status vocabulary, so it renders like `codex`, `kimi` and `kilo`.
- A `jev` tell-tale for jev-plugin-cc, the judgment plugin. It runs no jobs,
  so the colour cascades through enablement, a credential in the environment
  (red without one), and whether the newest decision in this workspace's
  `decisions.jsonl` has its outcome logged: yellow while open, cyan once
  closed, magenta when a human overrode Jev. The log is read from the end, so
  its size does not slow the line down.

### Fixed

- The per-workspace state directory now takes its slug from the workspace
  root as given and only the hash from its `realpath`, as every delegation
  plugin and jev do. Canonicalising both halves missed the plugin's directory
  when the root was reached through a symlink, leaving the section idle.
- The `handoff` telltale follows the kit's per-session state (kit v0.33.0).
  It read a root `HANDOFF.md` that the kit no longer writes, so it showed
  `missing` in every session. It now reads `.handoff/claude-<session_id>.md`
  for the payload's `session_id`, validated as the kit validates it; neither
  another session's state nor `.handoff/legacy.md` counts, and without a valid
  id the section is `unreadable`.
- The staleness threshold honours the project's `antiguedad` in
  `.claude/handoff.json` (kit v0.32.0) instead of a fixed 45 minutes.
- The mark is read as the kit reads it: only `_Última actualización: …_`, in
  the first 10 lines, skipping a date that cannot exist.

## 0.4.0 · 2026-09-24

### Added

- A `codex-native` installation backend. Codex CLI does not expose Claude
  Code's external-command protocol, so Telltales configures the closest native
  preset through `tui.status_line`: hostname, current directory, model and
  reasoning, context usage, and both account windows. `install`, `uninstall`
  and `status` select it with `--backend codex-native`; the default remains
  `claude`, preserving every existing command line.
- Safe TOML ownership for the Codex backend. Global installs target
  `~/.codex/config.toml`, `--project-path` targets the trusted project's
  `.codex/config.toml`, comments and unrelated settings survive round-trip,
  writes are atomic and mode-preserving, and a foreign `tui.status_line` is
  neither replaced without `--force` nor removed at all.

### Fixed

- `telltales install` registers the interpreter it runs under instead of a
  bare `python3`. On Windows `python3` is the Microsoft Store stub, and on any
  system it can be a Python without `rich`. Paths are quoted, and on Windows
  written with forward slashes, so the command survives Git Bash — where an
  unquoted backslash is an escape — as well as cmd.
- The line no longer stops at `ctx:` on Windows. The bars are box-drawing
  glyphs that a legacy code page such as cp1252 cannot encode; stdout is now
  written as UTF-8. The CLI does the same, so its `✓` no longer crashes a
  command whose output is piped.
- The line is coloured on Windows. Rich took the pipe for a legacy console
  and coloured through Win32 calls that never reach Claude Code; colour is
  now always ANSI escape codes.
- `install --write` and `uninstall --write` no longer fail with
  `PermissionError` on Windows, which cannot open a directory to fsync it.
- CI runs the test suite on Windows too.

## 0.3.0 · 2026-09-09

### Added

- The line reflows. Sections are grouped into blocks — identity (`prompt`,
  `model`), session (`context`, `rate_limits`), rig (`codex`, `kimi`,
  `handoff`, `skills`) and `duration` on its own — and a terminal too narrow
  row gets as many rows as it needs, breaking only between blocks. Packing is
  greedy, so the layout is monotonic in the width: widening merges rows,
  narrowing splits them, and there is no threshold where the whole line
  rearranges. A block never splits; one wider than the terminal keeps its row
  and wraps, because a break through the middle of the three rig tell-tales
  costs more than the row it saves.
- `layout:` in the configuration, a sibling of `sections:` rather than a key
  inside it. `auto` is the default and reflows; `single` keeps one row at any
  width, which is what every earlier version did.
- `path:`, deciding which path the prompt draws. `project`, the new default,
  pins it to the session root — the same anchor the rig sections already key
  off, so every section on the line answers for one place. `cwd` follows the
  working directory, which is what 0.2.x drew.
- `telltales set <option> <value>`, and an Options entry in the interactive
  menu. Sections are booleans and keep `enable`/`disable`; the options beside
  them take a word, so they get a verb that can carry one. `layout` shipped
  without any way to edit it from the CLI, and now has one. Both are validated
  against the values the statusline actually accepts, both report which layer
  decided the value, and both warn when the layer written is shadowed by a
  higher one — the same contract `enable`/`disable` already honoured.
- `telltales status` lists the options with their deciding layer, beside the
  sections table, and `--json` grows an `options` object alongside `sections`.
- `duration` is a block of its own, because it is the one section a row can
  shed. The rig block draws no bars, so when it overflows there is nothing to
  compress: at 53 columns it fits until the session crosses an hour and `52m`
  becomes `1h02m`, one cell too many. Alone, the clock rides with the rig
  whenever it fits and takes its own row when it does not.
- The bars compress when breaking into rows is not enough. `BAR_WIDTH` becomes
  a maximum rather than a size: 12 cells at full width, down to a floor of 4,
  taken only from the rows that overflow and only in the amount they overflow
  by. The bars are the sole negotiable width on the line — every other
  character is a value or a label — and the session block is what a narrow
  terminal truncates first. Every bar narrows by the same amount, since the
  three are read against each other and two scales on one line would misreport
  both. Below four cells the bar stops carrying the reading, so a block that
  needs more than that overflows instead, as does one with no bars to give.

### Changed

- The prompt no longer follows the cwd by default. It was the one section that
  legitimately could, being the one that says where you are, but in practice
  the cwd moves for reasons unrelated to where the work is: a command run
  against another tree, a tool that leaves you elsewhere. Each move rewrote the
  widest block on the line, and with the reflow in place that also re-split the
  rows and resized the bars — a line rearranging itself over a `cd` is
  reporting on the shell, not on the project. `path: cwd` restores it.
- The width comes from `$COLUMNS`. Claude Code captures the command's stdout
  into a pipe rather than wiring it to the terminal, so `os.get_terminal_size`,
  `tput cols` and every language-level equivalent are blind inside a statusline
  — Rich would have fallen back to 80 columns. Claude Code exports `$COLUMNS`
  and `$LINES` from its own terminal before running the command, and that is
  the only handle on the real geometry. When it is absent the line falls back
  to a single row: a wrong guess about the terminal is worse than the long line
  that shipped before.
- The compression is solved, not searched. `bar()` draws exactly its width in
  glyphs, so a row with `b` bars loses exactly `b` cells for every cell taken
  off the bar, and the reduction the widest row needs follows from one
  division. Stepping down a cell at a time would have re-rendered the whole
  line at each step, paying again for the disk work the rig sections do.
- Four columns are held back from `$COLUMNS`, which is the whole terminal and
  not the box the row lands in: Claude Code indents the status line by two and
  reserves two more on the right. The figure is measured rather than assumed —
  in a 53-column terminal every row Claude Code truncates ends at column 51
  with an ellipsis in the last cell, its own footer included, putting the
  content box at 49. Packing any wider hands Claude Code a row to truncate,
  which is the single failure the feature exists to prevent. The `padding`
  setting adds more on top and cannot be read from here, so setting it yields a
  narrower row than the budget, never a wider one.

## 0.2.2 · 2026-09-06

### Fixed

- The management CLI no longer crashes when `pyyaml` is absent. `_read_config`
  named `yaml.YAMLError` in its own `except` clause, so a missing import raised
  `NameError` *while handling* another exception — something no caller can
  catch. The statusline was safe because `load_config` checks `_YAML_OK` first;
  the CLI reaches `_read_config` directly and had no such guard. Any
  `telltales` command that resolves provenance — `status`, `enable`, `disable`,
  the interactive menu — aborted with a traceback as soon as a config file
  existed on disk. The guard now lives in `_read_config` itself.
- The interactive menu returns after showing the status instead of ending the
  session. `status` reports through its exit code, raised as a `typer.Exit`,
  and the menu suppressed only `SystemExit` — but `typer.Exit` derives from
  `RuntimeError`, so the exit escaped the loop and click terminated the
  process. Every menu action after the first status was unreachable.
- The Install section of both READMEs documented the 0.1.0 installation path
  and nothing since. It opened with `pip install rich` and a `telltales.py`
  copied somewhere by hand, called `pyyaml` optional without qualification,
  and never mentioned `telltales install` — which has registered the
  statusline since 0.2.0. A reader following it got the one route PEP 668
  breaks against a system Python, plus the impression that layered
  configuration works without `pyyaml` on an installed package, where it does
  not. The section now leads with `uv tool install` / `pipx install` followed
  by `telltales install --write`, documents that command's `--write`,
  `--project-path` and `--force`, and keeps the loose file as an explicit
  second rail — the only one where the `yaml` import is genuinely optional.

### Changed

- `pyyaml` is a dependency of the distribution instead of an optional extra.
  It was only ever reachable through `pip install telltales[yaml]`, so the
  recommended installs — `uv tool install telltales`, `pipx install telltales`
  — shipped without it, and a statusline that cannot import `yaml` ignores
  every layer and renders the defaults. Layered configuration did not work for
  an installed user unless the system interpreter happened to carry `pyyaml`
  for unrelated reasons. `telltales.py` still treats the import as optional and
  still degrades to defaults without it: that contract is for the single file
  dropped somewhere by hand, not for the wheel.
- The `yaml` extra is gone, having become a no-op.
- The interactive menu no longer prefixes its prompts with questionary's
  default `?`. It uses the middle dot the rest of the tool already draws,
  in the terminal menu and in the numbered fallback alike.

### Added

- CI exercises the CLI without `pyyaml`, not just the statusline. The existing
  `no-yaml` job proved the rendered line survived; nothing covered the CLI,
  which is where the crash lived.

## 0.2.1 · 2026-09-05

Nothing in the wheel changed but the version number. This release exists to
give the new publishing pipeline a tag to build from.

### Added

- A release workflow. Pushing a `v*` tag publishes to PyPI through trusted
  publishing (OIDC, no API token in the repository); running it by hand
  publishes to TestPyPI, so the pipeline can be rehearsed without burning a
  version number on the real index.
- The release build refuses to ship a version that disagrees with itself: the
  tag, `pyproject.toml` and `telltales.py` are compared before anything is
  built. It also asserts the wheel carries both halves, and that the installed
  statusline still renders under an interpreter that has no `rich` — the
  property the whole `pipx` / `uv tool` install path rests on.
- An interactive architecture map, `docs/mapas/arquitectura.mjs`, generated to a
  single self-contained HTML page that opens offline.
- A PDF technical manual assembled from `docs/`, with its manifest in
  `docs/manual.yaml`.

### Changed

- `.gitignore` now covers local working files.

## 0.2.0 · 2026-09-03

### Added

- A management CLI: `telltales`, in the `telltales_cli` package. `status` (with
  `--json` and exit codes per scenario), `enable`/`disable` scoped to the
  project or `--global`, `config path`/`config show`, `install`/`uninstall`,
  and an interactive menu when invoked with no subcommand. `--plain` drops
  colour and interactivity for agents.
- `status` names the layer that decided each section — the one question the
  rendered line cannot answer. Toggling a section that a higher layer overrides
  now warns instead of appearing to succeed.
- The config is edited with ruamel.yaml in round-trip mode, so the inline
  comments documenting each section survive a write.
- `install` writes `settings.json` atomically (temp file, `fsync`,
  `os.replace`), touches only the `statusLine` key, preserves the file's mode,
  is idempotent, and refuses to replace a `statusLine` that is not ours without
  `--force`. `uninstall` leaves a foreign entry alone.
- An ASCII logo shown by the interactive menu, generated from pyfiglet and
  versioned as `telltales_cli/resources/telltales-logo.txt`.
- Project-scoped configuration: `<project>/.claude/telltales.yaml`, resolved
  from `project_dir` like every other project-scoped section, so descending
  into a subdirectory does not change which file applies.
- A 64 KB cap on any config layer. The project layer is read from a tree that
  is not trusted merely because it is open in the editor.

### Changed

- **Breaking.** The `telltales` entry point is now the management CLI
  (`telltales_cli.cli:app`), not the statusline. Claude Code invokes the
  statusline as `python3 /path/to/telltales.py`, which is what the README has
  always documented and what `telltales install` writes.
- The wheel ships the `telltales_cli` package alongside `telltales.py`, and the
  package now depends on typer, questionary and ruamel.yaml. `telltales.py`
  imports none of them: dropped on its own it still needs only rich.
- **Breaking.** Configuration is read in layers rather than first-hit-wins.
  Each layer overrides only the keys it declares, so a project that turns one
  section off keeps the user's global preferences for the other eight. Order,
  lowest priority first: sibling file, `~/.claude/telltales.yaml`, the project
  file, `$TELLTALES_CONFIG`. Previously the first readable file replaced the
  configuration wholesale and the rest fell back to the built-in defaults.

### Fixed

- A malformed config file is skipped instead of blanking the line. YAML parse
  errors are not `ValueError`, so they escaped the per-file guard and were
  caught only by the outer never-traceback net in `main()`.
- A payload whose `workspace` is not an object costs the fields that need it,
  not the whole line. Resolving the config moved `session_paths` into `main()`,
  outside the per-section guard, so it now tolerates the malformed shape.

## 0.1.0 · 2026-08-30

First tagged version. Renamed from an internal `statusline.py`; the sections and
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
