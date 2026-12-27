# Native Telltales

Build from the repository root with Rust 1.97 or newer and a C compiler
for the bundled SQLite library. The normal build
uses neither Python nor PyO3. Its menu logo is embedded. You can copy just
the executable to another directory. The Claude renderer can use Git to
resolve workspaces. The optional inventory command requires Codex on PATH.

```sh
cargo build --release --locked --manifest-path rust/app/Cargo.toml
T="$PWD/rust/app/target/release/telltales"
"$T" render < examples/payloads/full.json
"$T" --help
"$T" install --backend claude
"$T" install --backend codex-native
"$T" install --backend codex-mcp
```

All three install commands above preview changes. A registration made with
`--write` points to the executable's current path for Claude and Codex MCP.
The built-in Codex preset is a list of items. See the
[provider and inventory guide](../docs/integrations/codex-native.md#rust-provider).
The two implementations share the command names, `tell` and its alias
`telltales`. Cargo names the executable `telltales`; `tell` is a link to it. Use an explicit path while
comparing them.

## Install it as `tell`

Copy the executable to a permanent place and link it from a directory on your
PATH. If you also installed the Python package, the first `tell` on the PATH
is the one that runs.

```sh
mkdir -p ~/.local/share/telltales/bin ~/.local/bin
install -m 0755 "$T" ~/.local/share/telltales/bin/telltales
ln -s ~/.local/share/telltales/bin/telltales ~/.local/bin/tell
tell install --write                      # Claude Code
tell install --backend codex-mcp --write  # Codex custom footer
```

## Checks

Run the native tests with Cargo. The comparison script also needs the Python
project's dependencies. It starts each implementation in an isolated work
directory and compares output, exit codes and resulting file contents.

```sh
cargo test --locked --manifest-path rust/app/Cargo.toml
cargo test --locked --manifest-path rust/telltales-core/Cargo.toml --no-default-features
cargo clippy --locked --manifest-path rust/app/Cargo.toml --all-targets -- -D warnings
python rust/compare.py "$T"
```

### Rust Anything verification

Use Rust Anything 5.2.0 with the project's Python development dependencies.
Only run `record.py` in a checkout without the local recording.

```sh
. .venv/bin/activate
python -m pytest
python rust/record.py
rust-anything app replay .
rust-anything gate rust/telltales-core
cargo build --locked --manifest-path rust/app/Cargo.toml --features reference
rust-anything app replay . --build "$PWD/rust/app/target/debug/telltales"
rust-anything app replay . --build "$T"
rust-anything obligations . --evidence
rust-anything obligations . --check
```

The optional `reference` build instruments fallbacks and supports
`RUST_ANYTHING_MODE=old` for comparison. The default executable has no
Python fallback. The standalone core crate enables its PyO3 verification
bindings by default. The application disables those features in Cargo.
Rust Anything generated the bridge and the original command dispatcher.
Keep the [Telltales license](../LICENSE) and the
[Rust Anything license](LICENSE-rust-anything) with redistributed copies.

The core fixtures are versioned.
The source fingerprint in [recorded-from.json](telltales-core/recorded-from.json)
identifies the exact Python file used, including uncommitted edits. Use
LF line endings when reproducing the fingerprint.

The 0.5.0 Linux checkpoint with Rust 1.100.1 and Python 3.13 matched 59/59 direct
comparisons and 359/359 recorded CLI cases in both executable builds. The
instrumented build used zero fallbacks. A negative control with empty output
failed the `full-53` case. The core gate matched all 342 cases for seven
helpers, including 245 exceptions compared by class. The CLI and rich
terminal output are compared at the process boundary. The directory-wide
Python bridge cannot distinguish the two exports named `config_path`.

The last command still reports open coverage decisions. As of 2026-12-16,
the fresh 0.5.0 recording leaves 267 items without automatic evidence
(195 Python exports, 46 error paths, 24 flags and two commands), plus five families
requiring review. For example, the recorder exercises `--backend`, but the
detector cannot resolve its scope alongside direct `sys.argv` parsing.
No waivers, attestations or manual bindings were applied. The formal
`app lift` is pending.

Known limits include differing help and interactive formatting, substitution
of lone Unicode surrogates in malformed RPC string IDs and a 45-minute
fallback for HANDOFF thresholds above the unsigned 64-bit range. The native
CI matrix passes on Linux, macOS and Windows. Only Linux is used daily.

## Reproducing the recording

[reference.py](reference.py) routes `render` to the Claude stdin renderer,
`codex-mcp` to the Codex stdio provider and all other arguments to the
management CLI. [inputs.py](inputs.py) supplies 63 inputs. The 0.5.0 recording
used the first 59, before the four `language` ones existed, and Rust Anything
generated another 300 cases from them.
[obligations-source.toml](obligations-source.toml) identifies the two
commands dispatched before the Python CLI parser. This lets the detector
recognise the identity tests for `LOGNAME`, `LNAME` and `USERNAME`.
Record and replay on the same host because the prompt contains its name.
An older 0.4.0 recording includes the previous version string and omits
these cases. A new recording covers the 63 inputs, so its totals differ.

[record.py](record.py) copies the reference to a temporary directory and
records only the specified inputs and generated cases. Direct discovery in
the checkout also finds examples that write to an absolute project path or
the user's home. Each case here has a disposable working directory and
relative home. Examples that need a project use a relative directory.
The script checks the original against the recording before moving it to
`rust/app-cases/`. The generated directory stays local. Keep it unchanged
throughout the port. The script refuses to overwrite it.

The recording covers text output, exit codes, JSON-RPC messages and file
changes. It does not exercise an interactive TTY, every possible plugin
state, the live clock or the full set of Python exports. Keep the original
tests and add native tests for those cases. Compare registration commands
separately since the executable path is installation-specific.
