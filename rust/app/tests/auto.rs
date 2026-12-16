#![cfg(unix)]

use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

struct Provider {
    process: Child,
    input: Option<ChildStdin>,
    replies: Receiver<Value>,
}

impl Provider {
    fn start(command: &mut Command) -> Self {
        let mut process = command
            .arg("codex-mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take();
        let output = process.stdout.take().unwrap();
        let (send, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let reply = serde_json::from_str(&line.unwrap()).unwrap();
                if send.send(reply).is_err() {
                    break;
                }
            }
        });
        Self {
            process,
            input,
            replies,
        }
    }

    fn footer(&mut self, project: &Path, id: u64) -> String {
        let request = json!({
            "jsonrpc":"2.0", "id":id, "method":"resources/read",
            "params":{
                "uri":"ui://telltales/footer",
                "_meta":{"com.openai/codex-statusline-state":{"thread":{
                    "id":"parent-a", "workspace":{"cwd":project}
                }}}
            }
        });
        writeln!(self.input.as_mut().unwrap(), "{request}").unwrap();
        let reply = self.replies.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(reply["id"], id);
        reply["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .into()
    }

    fn finish(mut self) {
        drop(self.input.take());
        assert!(
            self.process
                .wait_timeout(Duration::from_secs(5))
                .unwrap()
                .expect("provider did not exit on EOF")
                .success()
        );
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn eventually(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "background refresh did not reach the expected state"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn background_inventory_is_opt_in_and_survives_provider_eof() {
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("project");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let codex_home = sandbox.path().join("codex-home");
    let bin = sandbox.path().join("bin");
    fs::create_dir(&codex_home).unwrap();
    fs::create_dir(&bin).unwrap();
    let codex = bin.join("codex");
    fs::write(&codex, r#"#!/bin/sh
echo startup >> refresh-started
while [ -f hold ] && [ ! -f release ]; do
    /bin/sleep 0.02
done
id=0
while IFS= read -r request; do
    case "$request" in
        *'"method":"initialized"'*) continue ;;
    esac
    id=$((id + 1))
    case "$request" in
        *'"method":"initialize"'*) printf '{"id":%s,"result":{}}\n' "$id" ;;
        *'"method":"skills/list"'*) printf '{"id":%s,"result":{"data":[{"cwd":"%s","skills":[{"scope":"repo","enabled":true}]}]}}\n' "$id" "$PWD" ;;
        *'"method":"mcpServerStatus/list"'*) printf '{"id":%s,"result":{"data":[{"name":"blender","runtimeStatus":"connected"}]}}\n' "$id" ;;
        *'"method":"thread/list"'*) printf '{"id":%s,"result":{"data":[]}}\n' "$id" ;;
        *) exit 1 ;;
    esac
done
"#).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o755)).unwrap();
    let command = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_telltales"));
        command
            .current_dir(&project)
            .env_clear()
            .env("HOME", sandbox.path())
            .env("CODEX_HOME", &codex_home)
            .env("PATH", &bin);
        command
    };
    let marker = project.join("refresh-started");
    let cache = project.join(".codex/telltales-inventory.json");
    let config = project.join(".codex/telltales.yaml");
    fs::create_dir(config.parent().unwrap()).unwrap();
    fs::write(&config, "sections: {delegations: false}\n").unwrap();

    let mut provider = Provider::start(&mut command());
    assert!(!provider.footer(&project, 1).contains("mcp:"));
    provider.finish();
    assert!(!marker.exists());
    assert!(!cache.exists());

    fs::write(&config, "inventory_path: inventory.json\n").unwrap();
    let output = command().args(["inventory", "--auto"]).output().unwrap();
    assert!(!output.status.success());
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert!(
        diagnostic.contains("--auto requires the default inventory_path"),
        "{diagnostic}"
    );
    assert!(!marker.exists());
    assert!(!cache.exists());
    fs::write(&config, "sections: {delegations: false}\n").unwrap();

    assert!(
        command()
            .args(["inventory", "--auto", "--thread-id", "parent-a"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        command()
            .args(["inventory", "--write", "--thread-id", "parent-b"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let saved: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    for id in ["parent-a", "parent-b"] {
        assert_eq!(saved["threadDelegations"][id]["value"]["threadId"], id);
    }
    fs::remove_file(&cache).unwrap();
    fs::remove_file(&marker).unwrap();

    let other = sandbox.path().join("other");
    fs::create_dir(&other).unwrap();
    let mut provider = Provider::start(&mut command());
    assert!(!provider.footer(&other, 1).contains("mcp:"));
    provider.finish();
    assert!(!other.join("refresh-started").exists());

    fs::write(
        &config,
        "sections: {skills: false, mcp: false, delegations: false}\n",
    )
    .unwrap();
    let mut provider = Provider::start(&mut command());
    assert!(!provider.footer(&project, 1).contains("mcp:"));
    provider.finish();
    assert!(!marker.exists());

    fs::write(&config, "sections: {delegations: false}\n").unwrap();
    fs::write(project.join("hold"), b"").unwrap();
    let mut provider = Provider::start(&mut command());
    assert!(!provider.footer(&project, 1).contains("mcp:"));
    eventually(|| marker.exists());
    provider.finish();
    assert!(!cache.exists());

    fs::write(project.join("release"), b"").unwrap();
    eventually(|| cache.is_file());
    let mut provider = Provider::start(&mut command());
    let footer = provider.footer(&project, 2);
    assert!(
        footer.contains("mcp:") && footer.contains("bl") && footer.contains("L1"),
        "{footer}"
    );
    provider.finish();

    assert!(
        command()
            .args(["inventory", "--no-auto"])
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::remove_file(&cache).unwrap();
    fs::remove_file(&marker).unwrap();
    let mut provider = Provider::start(&mut command());
    assert!(!provider.footer(&project, 1).contains("mcp:"));
    provider.finish();
    assert!(!marker.exists());
}
