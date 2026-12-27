"""Registering the statusline in Claude Code's `settings.json`.

This is the only thing the CLI writes outside its own config, so it is the only
place that can damage something the user did not hand us. The rules, borrowed
from the handoff kit's installer:

- touch the `statusLine` key and nothing else, preserving the rest of the
  document byte-for-byte where JSON allows;
- write atomically (temp file, fsync, `os.replace`) so an interrupted run
  cannot leave a truncated `settings.json` behind;
- never remove a `statusLine` that is not ours;
- compare before writing, so a no-op run performs no I/O at all.
"""

from __future__ import annotations

import json
import os
import re
import shlex
import sys
import tempfile
from pathlib import Path, PureWindowsPath

import telltales

PROJECT_SETTINGS_REL = Path(".claude") / "settings.json"


def home_settings() -> Path:
    """Where Claude Code reads the user's settings.

    Resolved on each call, not at import: `$HOME` can change under us, and a
    constant bound at import time is invisible to anything that sets it later.
    """
    return Path.home() / ".claude" / "settings.json"


STATUSLINE_KEY = "statusLine"


def script_path() -> Path:
    """The statusline this CLI installs — the `telltales.py` it imported."""
    return Path(telltales.__file__).resolve()


def _windows() -> bool:
    return os.name == "nt"


def _shell_arg(path: str | Path) -> str:
    r"""One path, as a word the statusline shell will not split or mangle.

    On Windows the command can reach Git Bash, where an unquoted backslash is
    an escape and `C:\Users\me` collapses to `C:Usersme`. Forward slashes are
    valid Windows paths, and double quotes keep a space in `Program Files`
    together under both bash and cmd.
    """
    if _windows():
        return f'"{PureWindowsPath(path).as_posix()}"'
    return shlex.quote(str(path))


def command_for(script: Path | None = None) -> str:
    """Run the script with the interpreter running us — the one that has `rich`.

    A bare `python3` is whatever the shell finds first: a system Python without
    our dependencies, or on Windows the Microsoft Store stub.
    """
    python = sys.executable or "python3"
    return f"{_shell_arg(python)} {_shell_arg(script or script_path())}"


def desired_entry(script: Path | None = None) -> dict:
    return {"type": "command", "command": command_for(script)}


#: Far above any real settings file.
MAX_BYTES = 16 * 1024 * 1024


def follow(path: Path, project_dir: str | Path | None = None) -> Path:
    """The file to edit when `path`, or its folder, is a link.

    Replacing the link would cut a user's settings from their dotfiles. In a
    project, a link that leaves it could bring a private file into the
    repository or change one outside, so it is refused.
    """
    if not (path.is_symlink() or path.parent.is_symlink()):
        return path
    target = Path(os.path.realpath(path))
    if project_dir and not target.is_relative_to(os.path.realpath(project_dir)):
        raise ValueError(f"{path} is a link that leaves the project. Nothing was read or changed.")
    if not (target if path.is_symlink() else target.parent).exists():
        raise ValueError(f"{path} is a link to a file that does not exist")
    return target


def settings_path(project_dir: str | None = None) -> Path:
    if project_dir:
        return follow(Path(project_dir) / PROJECT_SETTINGS_REL, project_dir)
    return follow(home_settings())


def read_settings(path: Path) -> dict:
    """The document, or `{}` when absent. A corrupt file raises — refusing to
    write over something we cannot parse is safer than merging into a guess."""
    if not path.exists():
        return {}
    text = telltales.read_file(path, MAX_BYTES).decode("utf-8")
    if not text.strip():
        return {}
    doc = json.loads(text)
    if not isinstance(doc, dict):
        raise ValueError(f"{path} is not a JSON object")
    return doc


def is_ours(entry: object) -> bool:
    """A `statusLine` that runs the telltales script — under any path.

    The script has to be what runs, directly or through Python. Another tool that
    merely takes `telltales.py` as an argument is someone else's.
    """
    command = entry.get("command") if isinstance(entry, dict) else None
    if not isinstance(command, str):
        return False
    words = [word.strip("\"'") for word in re.findall(r""""[^"]*"|'[^']*'|\S+""", command)]
    names = [re.split(r"[/\\]", word)[-1] for word in words if not word.startswith("-")]
    if names and re.fullmatch(r"(python|pypy)[\d.]*w?(\.exe)?|py(\.exe)?", names[0], re.IGNORECASE):
        del names[0]
    return names[:1] == ["telltales.py"]


def write_atomic(path: Path, doc: dict) -> None:
    replace_text(path, json.dumps(doc, indent=2, ensure_ascii=False) + "\n")


def replace_text(path: Path, text: str) -> None:
    """Temp file in the same directory, fsync, then rename over the target."""
    path.parent.mkdir(parents=True, exist_ok=True)
    mode = path.stat().st_mode & 0o777 if path.exists() else 0o600
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=".telltales-")
    try:
        # As given: on Windows, translating would double the line ends the file had.
        with os.fdopen(fd, "w", encoding="utf-8", newline="") as f:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
        os.chmod(tmp, mode)
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise
    # The rename is only durable once the directory entry is flushed too.
    fsync_dir(path.parent)


def fsync_dir(directory: Path) -> None:
    """Flush a directory entry, so a rename inside it survives a crash.

    Windows cannot open a directory as a file descriptor — `os.open` raises
    `PermissionError` — and does not need to: NTFS journals the rename itself.
    """
    if os.name == "nt":
        return
    dir_fd = os.open(str(directory), os.O_RDONLY)
    try:
        os.fsync(dir_fd)
    finally:
        os.close(dir_fd)


def plan_install(path: Path, script: Path | None = None) -> tuple[str, dict]:
    """`(outcome, document)` without touching the disk.

    Outcomes: `already`, `install`, `update`, `foreign`.
    """
    doc = read_settings(path)
    current = doc.get(STATUSLINE_KEY)
    wanted = desired_entry(script)

    if current == wanted:
        return "already", doc
    if current is not None and not is_ours(current):
        return "foreign", doc

    doc = dict(doc)
    doc[STATUSLINE_KEY] = wanted
    return ("update" if current is not None else "install"), doc


def plan_uninstall(path: Path) -> tuple[str, dict]:
    """`(outcome, document)`. Outcomes: `absent`, `remove`, `foreign`."""
    doc = read_settings(path)
    current = doc.get(STATUSLINE_KEY)

    if current is None:
        return "absent", doc
    if not is_ours(current):
        return "foreign", doc

    doc = dict(doc)
    del doc[STATUSLINE_KEY]
    return "remove", doc


def registered(path: Path) -> bool:
    try:
        return is_ours(read_settings(path).get(STATUSLINE_KEY))
    except (OSError, ValueError):
        return False
