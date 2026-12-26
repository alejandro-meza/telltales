"""Produce reproducible black-box inputs from the public Python interfaces."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def case(name, args, stdin="", files=None, **env):
    print(
        json.dumps(
            {
                "name": name,
                "args": args,
                "stdin": stdin,
                "env": {
                    "HOME": "home",
                    "USERPROFILE": "home",
                    "USER": "tester",
                    "CODEX_HOME": "home/.codex",
                    "COLUMNS": "200",
                    "NO_COLOR": "1",
                    "TELLTALES_CONFIG": "fixture.yaml",
                    **env,
                },
                "files": files or {},
            },
            ensure_ascii=False,
        )
    )


def render_cases():
    flags = {"fixture.yaml": "sections: {prompt: false}\n"}
    for path in sorted((ROOT / "examples/payloads").glob("*.json")):
        data = json.loads(path.read_text())
        data["cwd"] = "project/src"
        data["workspace"]["project_dir"] = "project"
        data.pop("transcript_path", None)
        for width in (53, 200):
            case(f"{path.stem}-{width}", ["render"], json.dumps(data), flags, COLUMNS=str(width))
    for i, raw in enumerate(
        ("", "[", "{}", "null", "[]", '{"model":{"display_name":"Claude 曲 🐍"}}')
    ):
        case(f"render-input-{i}", ["render"], raw, flags)
    for pct in (0, 2.5, 39.5, 59.5, 100, 108, 1050):
        data = {"context_window": {"used_percentage": pct}}
        case(f"percentage-{str(pct).replace('.', '-')}", ["render"], json.dumps(data), flags)
    for source, user, logname, lname in [
        ("user", "prompt-user", "prompt-logname", "prompt-lname"),
        ("logname", "", "prompt-logname", "prompt-lname"),
        ("lname", "", "", "prompt-lname"),
        ("username", "", "", ""),
    ]:
        case(
            f"prompt-{source}",
            ["render"],
            '{"cwd":"project/src","workspace":{"project_dir":"project"}}',
            {"fixture.yaml": "sections: {prompt: true}\n"},
            USER=user,
            LOGNAME=logname,
            LNAME=lname,
            USERNAME="prompt-username",
        )
    case(
        "plugins",
        ["render"],
        '{"cwd":"project"}',
        {
            **flags,
            "project/.claude/settings.json": '{"enabledPlugins":{"codex@test":true,"kimi@test":true}}',
            "project/.claude/skills/example/SKILL.md": "# Example\n",
        },
    )


def mcp_cases():
    uri = "ui://telltales/footer"
    key = "com.openai/codex-statusline-state"
    state = {
        "thread": {
            "model": {"display_name": "Model", "reasoning_level": "high"},
            "usage": {"context": {"used_percentage": 0, "used_tokens": 0}},
        },
        "account": {
            "rate_limits": [
                {"limit_id": "codex", "primary_limit": {"window_minutes": 300, "used_percent": 55}}
            ]
        },
    }
    for i, (method, params) in enumerate(
        [
            ("initialize", {}),
            ("tools/list", {}),
            ("resources/list", {}),
            ("resources/read", {"uri": uri, "_meta": {key: state}}),
            ("resources/read", {"uri": uri}),
            ("resources/read", {"uri": "other"}),
            ("tools/call", {"name": "statusline"}),
            ("ping", {}),
            ("unknown", {}),
        ]
    ):
        raw = json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
        case(f"mcp-{i}", ["codex-mcp"], raw + "\n")
    case("mcp-malformed", ["codex-mcp"], "{bad json}\n")


def cli_cases():
    # The README uses absolute example paths. Exercise those operations only
    # inside the per-case workspace, with no shared Claude or Codex settings.
    case("menu-default", [], "6\n")
    case("project-disable", ["disable", "codex"])
    case("language-default", ["language"])
    case(
        "language-save",
        ["language", "es"],
        files={"home/.config/telltales/config.json": '{"other":1}'},
    )
    case("language-unknown", ["language", "fr"])
    case(
        "language-broken",
        ["language"],
        files={"home/.config/telltales/config.json": "{"},
    )
    case(
        "claude-uninstall",
        ["uninstall", "--write"],
        files={
            "home/.claude/settings.json": '{"statusLine":{"command":"python3 telltales.py"},"other":true}'
        },
    )
    case(
        "claude-install-foreign",
        ["install", "--write"],
        files={"home/.claude/settings.json": '{"statusLine":{"command":"other"}}'},
    )
    case("native-preview", ["install", "--backend", "codex-native"])
    case(
        "project-install",
        ["install", "--backend", "codex-native", "--project-path", "project", "--write"],
    )
    case("native-missing", ["status", "--backend", "codex-native"])
    case("native-missing-json", ["status", "--backend", "codex-native", "--json"])
    case("native-unregistered", ["uninstall", "--backend", "codex-native", "--write"])
    case("version", ["--version"])
    case("menu-exit", ["--plain"], "6\n")
    case("bad-backend", ["status", "--backend", "invalid"])
    case("bad-section", ["enable", "unknown"])
    case("bad-option", ["set", "layout", "other"])
    case("config-show", ["config", "show", "--project-path", "project"])
    native = ["--backend", "codex-native"]
    path = "home/.codex/config.toml"
    ours = '[tui]\nstatus_line = ["hostname", "current-dir", "model-with-reasoning", "context-used", "five-hour-limit", "weekly-limit"]\n'
    foreign = '# Keep\n[tui]\nstatus_line = ["git-branch"]\n'
    case("native-status", ["status", *native, "--json"], files={path: ours})
    case("native-install", ["install", *native, "--write"])
    case("native-force", ["install", *native, "--write", "--force"], files={path: foreign})
    case("native-remove", ["uninstall", *native, "--write"], files={path: ours})
    case("native-foreign", ["uninstall", *native, "--write"], files={path: foreign})
    for command, args in [
        ("disable", ["duration"]),
        ("enable", ["model"]),
        ("set", ["path", "cwd"]),
    ]:
        case(
            command,
            [command, *args, "--global"],
            files={
                "home/.claude/telltales.yaml": "# Keep\nsections:\n  model: false\n  duration: true # note\npath: project\n",
            },
        )


if __name__ == "__main__":
    render_cases()
    mcp_cases()
    cli_cases()
