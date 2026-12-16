#![cfg(unix)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CACHE: &str = ".codex/telltales-inventory.json";

struct Sandbox {
    root: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        Self { root }
    }

    fn project(&self, name: &str) -> PathBuf {
        let path = self.root.path().join("projects").join(name);
        fs::create_dir_all(path.join(".git")).unwrap();
        path.canonicalize().unwrap()
    }

    fn profile(&self) -> PathBuf {
        self.root.path().join(".codex")
    }

    fn state(&self) -> PathBuf {
        self.profile().join("telltales-inventory-auto")
    }

    fn project_state(&self, project: &Path, suffix: &str) -> PathBuf {
        let key = Sha256::digest(project.as_os_str().as_encoded_bytes());
        self.state().join(format!("{key:x}.{suffix}"))
    }

    fn command(&self, project: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_telltales"));
        cmd.current_dir(project)
            .env_clear()
            .env("HOME", self.root.path())
            .env("CODEX_HOME", self.profile())
            .env("PATH", self.root.path().join("bin"))
            .env("LOG", self.root.path().join("starts"));
        cmd
    }

    fn inventory(&self, project: &Path, args: &[&str]) {
        let output = self
            .command(project)
            .arg("inventory")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn footer(&self, project: &Path, parent: &str) -> String {
        let request = json!({
            "jsonrpc":"2.0", "id":1, "method":"resources/read",
            "params":{
                "uri":"ui://telltales/footer",
                "_meta":{"com.openai/codex-statusline-state":{"thread":{
                    "id":parent, "workspace":{"cwd":project}
                }}}
            }
        });
        let mut child = self
            .command(project)
            .arg("codex-mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        response["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn start_log(&self) -> String {
        fs::read_to_string(self.root.path().join("starts")).unwrap_or_default()
    }

    fn fake_codex(&self) {
        let executable = self.root.path().join("bin/codex");
        fs::write(&executable, r#"#!/bin/sh
printf '%s\n' "$PWD" >> "$LOG"
id=0
skill='{"scope":"repo","enabled":true}'
case "$PWD" in */beta) skill="$skill,$skill" ;; esac
while IFS= read -r request; do
    case "$request" in *'"method":"initialized"'*) continue ;; esac
    id=$((id + 1))
    case "$request" in
        *'"method":"initialize"'*) printf '{"id":%s,"result":{}}\n' "$id" ;;
        *'"method":"skills/list"'*) printf '{"id":%s,"result":{"data":[{"cwd":"%s","skills":[%s]}]}}\n' "$id" "$PWD" "$skill" ;;
        *'"method":"mcpServerStatus/list"'*) printf '{"id":%s,"result":{"data":[{"name":"blender","runtimeStatus":"connected"}]}}\n' "$id" ;;
        *'"method":"thread/list"'*)
            case "$request" in
                *'"parentThreadId":"alternate"'*) parent=alternate; model=gpt-6-luna ;;
                *) parent=parent; model=gpt-6.2-sol ;;
            esac
            printf '{"id":%s,"result":{"data":[{"id":"child","parentThreadId":"%s","model":"%s","status":{"type":"active"}}]}}\n' "$id" "$parent" "$model" ;;
        *) exit 1 ;;
    esac
done
"#).unwrap();
        fs::set_permissions(executable, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn eventually(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "background refresh timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

fn snapshot(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[test]
fn global_toggle_uses_only_the_profile_without_codex() {
    let sandbox = Sandbox::new();
    let project = sandbox.project("alpha");
    let another = sandbox.project("beta");
    let invalid = sandbox
        .command(&project)
        .args(["inventory", "--global"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(!sandbox.profile().exists());
    sandbox.inventory(&project, &["--global", "--auto"]);
    let global = sandbox.state().join("global.enabled");
    for (path, mode) in [(&global, 0o600), (&sandbox.state(), 0o700)] {
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            mode
        );
    }
    sandbox.inventory(&another, &["--global", "--no-auto"]);
    assert!(!global.exists());
    assert!(!project.join(".codex").exists());
    assert!(!another.join(".codex").exists());
    assert!(sandbox.start_log().is_empty());
}

#[test]
fn trusted_projects_inherit_global_refresh_and_keep_private_project_and_thread_caches() {
    let sandbox = Sandbox::new();
    sandbox.fake_codex();
    let alpha = sandbox.project("trusted/alpha");
    let beta = sandbox.project("trusted/beta");
    let blocked = sandbox.project("trusted/blocked");
    let excluded = sandbox.project("trusted/excluded");
    let custom = sandbox.project("trusted/custom");
    let unknown = sandbox.project("unknown");
    let root = alpha.parent().unwrap();

    sandbox.inventory(&excluded, &["--no-auto"]);
    fs::write(sandbox.profile().join("config.toml"), format!(
        "[projects.\"{}\"]\ntrust_level = \"trusted\"\n[projects.\"{}\"]\ntrust_level = \"untrusted\"\n",
        root.display(), blocked.display(),
    )).unwrap();
    fs::create_dir(unknown.join(".codex")).unwrap();
    fs::write(
        unknown.join(".codex/config.toml"),
        format!(
            "[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            unknown.display(),
        ),
    )
    .unwrap();
    fs::create_dir(custom.join(".codex")).unwrap();
    fs::write(
        custom.join(".codex/telltales.yaml"),
        "inventory_path: custom.json\n",
    )
    .unwrap();
    fs::write(
        custom.join("custom.json"),
        json!({
            "version":1,"refreshedAt":chrono::Utc::now().timestamp(),
            "sections":{"skills":{"user":0,"repo":9,"plugin":0,"system":0,"admin":0}}
        })
        .to_string(),
    )
    .unwrap();
    assert!(!sandbox.footer(&alpha, "parent").contains("mcp:"));
    assert!(sandbox.start_log().is_empty());

    sandbox.inventory(&unknown, &["--global", "--auto"]);
    for path in [&blocked, &excluded, &unknown] {
        assert!(!sandbox.footer(path, "parent").contains("mcp:"));
        assert!(!sandbox.project_state(path, "lock").exists());
    }
    assert!(sandbox.footer(&custom, "parent").contains("L9"));
    assert!(!sandbox.project_state(&custom, "lock").exists());

    let alpha_cache = sandbox.project_state(&alpha, "json");
    let beta_cache = sandbox.project_state(&beta, "json");
    sandbox.footer(&alpha, "parent");
    sandbox.footer(&beta, "parent");
    eventually(|| alpha_cache.is_file() && beta_cache.is_file());
    for (path, cache, displayed) in [(&alpha, &alpha_cache, "L1"), (&beta, &beta_cache, "L2")] {
        let rendered = sandbox.footer(path, "parent");
        assert!(
            rendered.contains(displayed) && rendered.contains("Sol"),
            "{rendered}"
        );
        assert!(!path.join(".codex").exists());
        assert_eq!(
            fs::metadata(cache).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let alias = sandbox.root.path().join("alias");
    symlink(&alpha, &alias).unwrap();
    assert!(sandbox.footer(&alias, "parent").contains("L1"));

    let first = sandbox.footer(&alpha, "alternate");
    assert!(!first.contains("Sol"));
    eventually(|| {
        sandbox.footer(&alpha, "alternate");
        snapshot(&alpha_cache)["threadDelegations"]["alternate"].is_object()
    });
    let saved = snapshot(&alpha_cache);
    assert_eq!(
        saved["threadDelegations"]["parent"]["value"]["models"]["Sol"],
        1
    );
    assert_eq!(
        saved["threadDelegations"]["alternate"]["value"]["models"]["Luna"],
        1
    );
    assert!(snapshot(&beta_cache)["threadDelegations"]["alternate"].is_null());
    assert!(sandbox.footer(&alpha, "alternate").contains("Luna"));

    // A fresh manual snapshot still wins for the sections it supplies.
    fs::create_dir(alpha.join(".codex")).unwrap();
    fs::write(
        alpha.join(CACHE),
        json!({
            "version":1,"refreshedAt":chrono::Utc::now().timestamp(),
            "sections":{"skills":{"user":0,"repo":8,"plugin":0,"system":0,"admin":0}}
        })
        .to_string(),
    )
    .unwrap();
    let rendered = sandbox.footer(&alpha, "parent");
    assert!(
        rendered.contains("L8") && rendered.contains("Sol"),
        "{rendered}"
    );
    fs::remove_file(alpha.join(CACHE)).unwrap();
    sandbox.inventory(&alpha, &["--write", "--thread-id", "alternate"]);
    assert_eq!(
        snapshot(&alpha.join(CACHE))["sections"]["delegations"]["threadId"],
        "alternate"
    );
    assert!(sandbox.footer(&alpha, "alternate").contains("Luna"));

    sandbox.inventory(&excluded, &["--inherit"]);
    sandbox.footer(&excluded, "parent");
    eventually(|| sandbox.project_state(&excluded, "json").is_file());
    assert!(sandbox.footer(&excluded, "parent").contains("Sol"));
    sandbox.inventory(&excluded, &["--no-auto"]);
    assert!(!sandbox.footer(&excluded, "parent").contains("Sol"));
    sandbox.inventory(&excluded, &["--auto", "--thread-id", "parent"]);
    assert!(excluded.join(CACHE).is_file());
    assert!(!sandbox.project_state(&excluded, "disabled").exists());
    assert!(sandbox.project_state(&excluded, "enabled").is_file());

    sandbox.inventory(&unknown, &["--global", "--no-auto"]);
    assert!(!sandbox.footer(&beta, "parent").contains("Sol"));
    assert!(sandbox.footer(&excluded, "parent").contains("Sol"));
    assert!(!beta.join(CACHE).exists());
    let starts = sandbox.start_log();
    assert!(!starts.contains(&*blocked.to_string_lossy()));
    assert!(!starts.contains(&*unknown.to_string_lossy()));
    assert!(!starts.contains(&*custom.to_string_lossy()));
}
