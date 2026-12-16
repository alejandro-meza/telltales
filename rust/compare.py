"""Compare the Python and standalone Rust CLIs using the checked-in inputs."""

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

RUST = Path(__file__).resolve().parent


def run(command, case, workspace):
    workspace.mkdir()
    for name, contents in case["files"].items():
        path = workspace / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents, encoding="utf-8")

    process = subprocess.run(
        [*command, *case["args"]],
        cwd=workspace,
        env=case["env"],
        input=case["stdin"].encode(),
        capture_output=True,
        check=False,
        timeout=10,
    )
    result = {"exit": process.returncode, "stdout": process.stdout, "stderr": process.stderr}
    result["files"] = {
        path.relative_to(workspace).as_posix(): path.read_bytes()
        for path in workspace.rglob("*")
        if path.is_file()
    }
    shutil.rmtree(workspace)
    return result


def main():
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python rust/compare.py PATH_TO_TELLTALES_BINARY")
    native = [Path(sys.argv[1]).resolve(strict=True)]
    python = [sys.executable, "-B", "-I", "-X", "utf8", RUST / "reference.py"]
    inputs = subprocess.check_output(
        [sys.executable, "-X", "utf8", RUST / "inputs.py"], encoding="utf-8"
    )
    cases = [json.loads(line) for line in inputs.splitlines()]
    failures = 0
    with tempfile.TemporaryDirectory() as directory:
        workspace = Path(directory) / "work"
        for case in cases:
            expected = run(python, case, workspace)
            actual = run(native, case, workspace)
            if expected == actual:
                continue
            failures += 1
            for field in expected:
                if expected[field] != actual[field]:
                    print(f"{case['name']} {field}")
                    print(f"  Python: {expected[field]!r}")
                    print(f"  Rust:   {actual[field]!r}")
    print(f"Matched {len(cases) - failures}/{len(cases)} cases")
    return int(failures > 0)


if __name__ == "__main__":
    sys.exit(main())
