# Integration: delegation plugins (`codex`, `kimi`, `kilo`, `api`)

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
`KIMI_PLUGIN_DATA` / `KILOCC_PLUGIN_DATA` / `CLAUDEAPI_PLUGIN_DATA` (kilo and
api do not follow the `<PLUGIN>_` prefix the other two suggest — check
`state.mjs` before assuming otherwise),
which their `SessionStart` hooks export. A job that runs **without** those
variables set — invoking the companion by hand, or enabling the plugin
mid-session — writes its state to a fallback under:

```
<tmpdir>/{codex,kimi,kilo,api}-companion/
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
