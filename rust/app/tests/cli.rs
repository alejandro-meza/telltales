use serde_json::{Value, json};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use toml_edit::DocumentMut;

const RESOURCE: &str = "ui://telltales/footer";
const SERVER: &str = "telltales-statusline";

struct Sandbox {
    root: TempDir,
    executable: PathBuf,
    codex_home: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for dir in ["home", "codex home", "project", "bin with spaces"] {
            fs::create_dir(root.path().join(dir)).unwrap();
        }
        let built = Path::new(env!("CARGO_BIN_EXE_telltales"));
        let executable = root
            .path()
            .join("bin with spaces")
            .join(built.file_name().unwrap());
        if fs::hard_link(built, &executable).is_err() {
            fs::copy(built, &executable).unwrap();
        }
        let codex_home = root.path().join("codex home");
        Self {
            root,
            executable,
            codex_home,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn run(&self, args: &[&str], input: &str, code: i32) -> String {
        self.run_with_codex_home(args, input, code, true)
    }

    fn run_without_codex_home(&self, args: &[&str], input: &str, code: i32) -> String {
        self.run_with_codex_home(args, input, code, false)
    }

    fn run_with_codex_home(
        &self,
        args: &[&str],
        input: &str,
        code: i32,
        set_codex_home: bool,
    ) -> String {
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .current_dir(self.path("project"))
            .env_clear()
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env("PATH", self.path("bin with spaces"))
            .env("COLUMNS", "200")
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if set_codex_home {
            command.env("CODEX_HOME", &self.codex_home);
        }
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        // If we needed to copy across filesystems, a concurrent spawn can
        // briefly inherit the file's writable descriptor before exec closes it.
        let mut retries = 0;
        let mut child = loop {
            match command.spawn() {
                Ok(child) => break child,
                Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && retries < 10 => {
                    retries += 1;
                    thread::sleep(Duration::from_millis(20));
                }
                Err(error) => panic!(
                    "could not spawn {} for {args:?}: {error}",
                    self.executable.display()
                ),
            }
        };
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            output.status.code(),
            Some(code),
            "{args:?}\nstdout: {stdout}\nstderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty(), "{args:?}: {:?}", output.stderr);
        stdout
    }
}

#[test]
fn standalone_render_reads_claude_stdin_and_config() {
    let sandbox = Sandbox::new();
    let input =
        r#"{"model":{"display_name":"Claude Opus 5"},"context_window":{"used_percentage":39.5}}"#;
    let config = "home/.claude/telltales.yaml";
    sandbox.write(config, "sections: {prompt: false}\n");
    let line = sandbox.run(&["render"], input, 0);
    assert!(line.contains("Opus 5"), "{line}");
    assert!(line.contains("40%"), "{line}");

    sandbox.write(config, "sections: {prompt: false, model: false}\n");
    let line = sandbox.run(&["render"], input, 0);
    assert!(!line.contains("Opus 5"), "{line}");
    assert!(line.contains("40%"), "{line}");
    assert!(sandbox.run(&["render"], "{broken", 0).is_empty());
}

#[test]
fn only_installed_tools_are_shown() {
    let sandbox = Sandbox::new();
    let input = r#"{"model":{"display_name":"Claude Opus 5"}}"#;
    sandbox.write("home/.claude/telltales.yaml", "disabled: grey\n");
    sandbox.write(
        "home/.claude/settings.json",
        r#"{"enabledPlugins":{"codex@mp":true,"kimi@mp":false}}"#,
    );
    // Without a registry, the settings say what is installed.
    let line = sandbox.run(&["render"], input, 0);
    assert!(line.contains("codex") && line.contains("kimi"), "{line}");
    assert!(
        !line.contains("lumo") && !line.contains("handoff"),
        "{line}"
    );

    sandbox.write(
        "home/.claude/plugins/installed_plugins.json",
        r#"{"plugins":{"kimi@mp":[{}],"pi@mp":[]}}"#,
    );
    for args in [&["render"][..], &["status"]] {
        let shown = sandbox.run(args, input, if args == ["render"] { 0 } else { 3 });
        assert!(shown.contains("kimi"), "{shown}");
        for name in ["codex", "pi ", "lumo", "handoff"] {
            assert!(!shown.contains(name), "{name}: {shown}");
        }
    }
}

#[test]
fn codex_mcp_registration_preserves_other_settings_and_uses_the_binary() {
    let sandbox = Sandbox::new();
    let manage = |args: &[&str], code| {
        let mut command = vec!["--backend", "codex-mcp", "--plain"];
        command.extend(args);
        sandbox.run(&command, "", code)
    };
    let path = "codex home/config.toml";
    let others = "# Keep\n[tui]\nstatus_line = ['model']\n[mcp_servers.other]\ncommand = 'other'\n";
    sandbox.write(path, others);
    let status =
        |code| -> Value { serde_json::from_str(&manage(&["status", "--json"], code)).unwrap() };
    assert_eq!(status(3)["registered"], false);
    assert!(manage(&["install"], 0).contains("dry run"));
    assert_eq!(sandbox.read(path), others);

    let foreign = format!("{others}[mcp_servers.{SERVER}]\ncommand = 'foreign'\n");
    sandbox.write(path, &foreign);
    assert!(manage(&["install", "--write"], 1).contains("--force"));
    manage(&["uninstall", "--write"], 0);
    assert_eq!(sandbox.read(path), foreign);

    manage(&["install", "--write", "--force"], 0);
    let installed = sandbox.read(path);
    assert!(installed.contains(others), "{installed}");
    let config: DocumentMut = installed.parse().unwrap();
    let server = &config["mcp_servers"][SERVER];
    let registered = Path::new(server["command"].as_str().unwrap());
    assert_eq!(
        registered.canonicalize().unwrap(),
        sandbox.executable.canonicalize().unwrap()
    );
    let args = server["args"].as_array().unwrap();
    assert_eq!(args.len(), 1);
    assert_eq!(
        args.get(0).and_then(toml_edit::Value::as_str),
        Some("codex-mcp")
    );
    let env_vars = server["env_vars"].as_array().unwrap();
    assert_eq!(env_vars.len(), 1);
    assert_eq!(
        env_vars.get(0).and_then(toml_edit::Value::as_str),
        Some("CODEX_HOME")
    );
    assert_eq!(status(0)["enabled"], true);
    assert!(manage(&["install", "--write"], 0).contains("already registered"));
    assert_eq!(sandbox.read(path), installed);

    let preferences = "codex home/telltales.yaml";
    sandbox.write(preferences, "# Keep\nsections:\n  duration: true # keep\n");
    manage(&["disable", "duration", "--global"], 0);
    let yaml = sandbox.read(preferences);
    assert!(yaml.contains("duration: false # keep"), "{yaml}");
    assert_eq!(status(0)["sections"]["duration"]["enabled"], false);
    assert_eq!(status(0)["sections"]["goal"]["enabled"], true);
    manage(&["disable", "goal", "--global"], 0);
    let yaml = sandbox.read(preferences);
    assert!(yaml.contains("goal: false"), "{yaml}");
    assert_eq!(status(0)["sections"]["goal"]["enabled"], false);

    assert!(manage(&["uninstall"], 0).contains("dry run"));
    assert_eq!(sandbox.read(path), installed);
    manage(&["uninstall", "--write"], 0);
    assert_eq!(status(3)["registered"], false);
    assert_eq!(sandbox.read(path).trim(), others.trim());
    assert!(!sandbox.path("home/.codex").exists());
}

#[test]
fn codex_mcp_reinstall_adds_forwarding_and_preserves_existing_environment() {
    let sandbox = Sandbox::new();
    let install = || {
        sandbox.run(
            &["--backend", "codex-mcp", "--plain", "install", "--write"],
            "",
            0,
        )
    };
    let path = "codex home/config.toml";
    install();
    let mut config: DocumentMut = sandbox.read(path).parse().unwrap();
    let server = config["mcp_servers"][SERVER].as_table_mut().unwrap();
    server["env_vars"] = toml_edit::value(toml_edit::Array::from_iter(["KEEP_ME"]));
    server["enabled"] = toml_edit::value(false);
    sandbox.write(path, &config.to_string());
    assert!(install().contains("update MCP server"));
    let upgraded: DocumentMut = sandbox.read(path).parse().unwrap();
    let server = &upgraded["mcp_servers"][SERVER];
    let forwarded: Vec<_> = server["env_vars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert_eq!(forwarded, ["KEEP_ME", "CODEX_HOME"]);
    assert_eq!(server["enabled"].as_bool(), Some(false));

    let server = config["mcp_servers"][SERVER].as_table_mut().unwrap();
    server["env"]["CODEX_HOME"] = toml_edit::value("/explicit/home");
    let explicit = config.to_string();
    sandbox.write(path, &explicit);
    assert!(install().contains("already registered"));
    assert_eq!(sandbox.read(path), explicit);
}

#[test]
fn codex_mcp_registration_forwards_default_home_and_is_idempotent() {
    let sandbox = Sandbox::new();
    let args = ["--backend", "codex-mcp", "--plain", "install", "--write"];
    let path = "home/.codex/config.toml";
    sandbox.run_without_codex_home(&args, "", 0);
    let mut config: DocumentMut = sandbox.read(path).parse().unwrap();
    // Keep the executable path reported by the spawned process, which can
    // spell the sandbox path differently from the parent process.
    let server = config["mcp_servers"][SERVER].as_table_mut().unwrap();
    assert!(server.remove("env_vars").is_some());
    sandbox.write(path, &config.to_string());

    assert!(
        sandbox
            .run_without_codex_home(&args, "", 0)
            .contains("update MCP server")
    );
    let installed = sandbox.read(path);
    let config: DocumentMut = installed.parse().unwrap();
    let server = &config["mcp_servers"][SERVER];
    assert_eq!(
        server["env_vars"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml_edit::Value::as_str)
            .collect::<Vec<_>>(),
        ["CODEX_HOME"]
    );
    assert!(server.get("env").is_none());

    assert!(
        sandbox
            .run_without_codex_home(&args, "", 0)
            .contains("already registered")
    );
    assert_eq!(sandbox.read(path), installed);
}

#[test]
fn inventory_opt_out_can_run_without_codex() {
    let sandbox = Sandbox::new();
    sandbox.write("project/.codex/telltales.yaml", "{}\n");
    sandbox.run(
        &["inventory", "--no-auto", "--thread-id", "unused/id"],
        "",
        0,
    );
}

#[test]
fn mcp_stdio_serves_discovery_errors_and_thread_scoped_inventory() {
    let sandbox = Sandbox::new();
    sandbox.write(
        "project/.codex/telltales.yaml",
        "sections: {prompt: false, handoff: false, duration: false}\n",
    );
    let cache = json!({
        "version": 1,
        "refreshedAt": chrono::Utc::now().timestamp(),
        "sections": {
            "skills": {"user": 3, "repo": 0, "plugin": 0, "system": 0, "admin": 0},
            "mcp": [
                {"name":"blender","status":"connected"},
                {"name":"codex_apps","tools":30},
                {"name":"github","status":"failed"}
            ],
            "delegations": {
                "threadId": "parent-a", "active": 2, "error": 0,
                "idle": 0, "notLoaded": 0, "unknown": 0
            }
        }
    });
    sandbox.write(
        "project/.codex/telltales-inventory.json",
        &cache.to_string(),
    );

    let rpc =
        |id, method, params| json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
    let footer = |id, thread| {
        rpc(
            id,
            "resources/read",
            json!({
                "uri": RESOURCE,
                "_meta": {"com.openai/codex-statusline-state": {"thread": {
                    "id": thread, "model": {"display_name": "Test Model"},
                    "workspace": {"cwd": sandbox.path("project")}
                }}}
            }),
        )
    };
    let mut input = [
        rpc(1, "initialize", json!({})),
        json!({"jsonrpc":"2.0", "method":"notifications/initialized"}),
        rpc(2, "tools/list", json!({})),
        rpc(3, "resources/list", json!({})),
        footer(4, "parent-a"),
        footer(5, "parent-b"),
        rpc(6, "resources/read", json!({"uri":"invalid"})),
    ]
    .map(|message| message.to_string())
    .join("\n");
    input.push_str("\n{broken\n");
    let output = sandbox.run(&["codex-mcp"], &input, 0);
    let replies: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let ids: Vec<_> = replies.iter().map(|reply| &reply["id"]).collect();
    assert_eq!(
        ids,
        [
            &json!(1),
            &json!(2),
            &json!(3),
            &json!(4),
            &json!(5),
            &json!(6),
            &Value::Null
        ]
    );
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    let tool = &replies[1]["result"]["tools"][0];
    assert_eq!(
        tool["_meta"]["openai/ui"]["entrypoints"][0]["resourceUri"],
        RESOURCE
    );
    assert_eq!(replies[2]["result"]["resources"][0]["uri"], RESOURCE);
    for (reply, parent_matches) in [(&replies[3], true), (&replies[4], false)] {
        let resource = &reply["result"]["contents"][0];
        assert_eq!(resource["uri"], RESOURCE);
        let text = resource["text"].as_str().unwrap();
        let tree: Value = serde_json::from_str(text).unwrap();
        assert_eq!(tree["type"], "row");
        assert!(text.contains("Test Model") && text.contains("G3"), "{text}");
        assert!(text.contains("mcp:") && text.contains("gh!"), "{text}");
        assert!(text.contains("bl") && text.contains("apps"), "{text}");
        assert_eq!(text.contains("agents:"), parent_matches, "{text}");
        assert_eq!(text.contains("●2"), parent_matches, "{text}");
    }
    assert_eq!(replies[5]["error"]["code"], -32602);
    assert_eq!(replies[6]["error"]["code"], -32700);
}
