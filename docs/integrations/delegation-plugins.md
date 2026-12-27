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
[the colour contract](../colors.md#how-installation-is-detected).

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
