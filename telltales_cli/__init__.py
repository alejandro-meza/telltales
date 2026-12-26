"""Management CLI for the telltales statusline.

The statusline itself is `telltales.py`, a single file with one job: read the
session JSON and write one line. This package is everything the statusline
deliberately is not — Typer, prompt_toolkit, comment-preserving YAML — kept out of
its import path so the render stays cheap.
"""

from __future__ import annotations

__all__ = ["__version__"]

from telltales import __version__
