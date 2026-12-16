"""Record in a disposable tree so documentation examples cannot write to absolute paths."""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    dest = ROOT / "rust/app-cases"
    if dest.exists():
        raise SystemExit(f"{dest} already exists. Move it aside before replacing the baseline.")
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    env["PATH"] = str(Path(sys.executable).parent) + os.pathsep + env["PATH"]
    # Keep HOME relative to each case's fresh directory, including generated cases.
    env.update(HOME="home", USERPROFILE="home", CODEX_HOME="home/.codex")
    with tempfile.TemporaryDirectory(dir=ROOT / "rust") as work:
        folder = Path(work)
        (folder / "rust").mkdir()
        for path in ("telltales.py", "telltales.yaml", "rust/reference.py"):
            shutil.copyfile(ROOT / path, folder / path)
        shutil.copytree(
            ROOT / "telltales_cli",
            folder / "telltales_cli",
            ignore=shutil.ignore_patterns("__pycache__"),
        )
        with (folder / "inputs.jsonl").open("wb") as inputs:
            subprocess.run([sys.executable, ROOT / "rust/inputs.py"], stdout=inputs, check=True)
        subprocess.run(
            [
                "rust-anything",
                "app",
                "record",
                ".",
                "--name",
                "telltales",
                "--fresh",
                "telltales.yaml",
                "--inputs",
                "inputs.jsonl",
                "--",
                "python3",
                "rust/reference.py",
            ],
            env=env,
            cwd=folder,
            check=True,
        )
        subprocess.run(["rust-anything", "app", "replay", "."], env=env, cwd=folder, check=True)
        (folder / "rust/app-cases").rename(dest)


if __name__ == "__main__":
    main()
