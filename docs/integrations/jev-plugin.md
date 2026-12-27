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
[delegation-plugins.md](delegation-plugins.md). Grey wins over everything: a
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
