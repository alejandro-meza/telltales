#!/usr/bin/env python3
"""Render telltales from a fixture, without a live Claude Code session.

python3 examples/render.py examples/payloads/full.json
python3 examples/render.py --sweep          # every rig state, no disk needed
python3 examples/render.py --ansi FILE      # show the escape codes
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def load_telltales():
    spec = importlib.util.spec_from_file_location("telltales", ROOT / "telltales.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules["telltales"] = module
    spec.loader.exec_module(module)
    return module


def sweep(tt) -> None:
    """Every rig state, forced.

    Every step must be patched: what is installed and enabled is decided *before*
    the job status is ever read.
    """
    from rich.console import Console

    console = Console(force_terminal=True, markup=False, highlight=False)
    data = {"cwd": "/tmp", "workspace": {"project_dir": "/tmp"}}

    console.print("\n[bold]codex / kimi[/bold]", markup=True)
    tt.installed_plugins = lambda *a, **k: {"codex"}
    tt.is_plugin_enabled = lambda *a, **k: False
    grey = {"disabled": "grey"}  # the default hides a disabled plugin
    console.print(tt.render_delegation("codex", data, grey).append("   disabled", style="dim"))

    tt.is_plugin_enabled = lambda *a, **k: True
    for status in ["queued", "running", "completed", "failed", "cancelled", "timed_out", None]:
        tt.latest_job_status = lambda *a, _s=status, **k: _s
        label = status or "no jobs"
        console.print(tt.render_delegation("codex", data).append(f"   {label}", style="dim"))

    console.print("\n[bold]jev[/bold]", markup=True)
    console.print(tt.Segment("jev", style=tt.STYLE_DISABLED).append("   disabled", style="dim"))
    for state, style in tt.JEV_STYLES.items():
        console.print(tt.Segment("jev", style=style).append(f"   {state}", style="dim"))

    console.print("\n[bold]handoff[/bold]", markup=True)
    for state, style in tt.HANDOFF_STYLES.items():
        console.print(tt.Segment("handoff", style=style).append(f"   {state}", style="dim"))

    console.print("\n[bold]bars[/bold]", markup=True)
    for pct in (0, 1, 17, 39, 40, 59, 60, 85, 100):
        line = tt.Segment()
        line.append_text(tt.bar(pct, color=tt.level_color(pct)))
        line.append(f" {pct}%", style=tt.level_color(pct))
        console.print(line)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("payload", nargs="?", help="path to a JSON fixture")
    parser.add_argument("--sweep", action="store_true", help="render every rig state")
    parser.add_argument("--ansi", action="store_true", help="print escape codes literally")
    args = parser.parse_args()

    tt = load_telltales()
    tt.utf8_stdout()

    if args.sweep:
        sweep(tt)
        return 0

    if not args.payload:
        parser.error("give a payload path, or --sweep")

    data = json.loads(Path(args.payload).read_text(encoding="utf-8"))
    # Resolve the config exactly as `main()` does, so a fixture pointing at a
    # project with its own `.claude/telltales.yaml` renders like the real thing.
    _, project_dir = tt.session_paths(data)
    line = tt.build_line(data, tt.load_config(project_dir))

    if args.ansi:
        from rich.console import Console

        buffer = Console(force_terminal=True, markup=False, highlight=False, width=9999)
        with buffer.capture() as capture:
            buffer.print(line, end="")
        print(capture.get().replace("\x1b", "^["))
    else:
        tt.emit(line)
        print()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
