"""Expose the three original Python entry points to rust-anything app record."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


def main():
    if sys.argv[1:2] == ["render"]:
        from telltales import main as render

        return render(sys.argv[2:])
    if sys.argv[1:2] == ["codex-mcp"]:
        from telltales_cli.codex_statusline import main as serve

        return serve()

    from telltales_cli.cli import app

    app(prog_name="telltales")


if __name__ == "__main__":
    sys.exit(main())
