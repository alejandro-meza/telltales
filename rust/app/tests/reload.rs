#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::fs::{self, Metadata};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use wait_timeout::ChildExt;

const BINARY: &str = env!("CARGO_BIN_EXE_telltales");
const TIMEOUT: Duration = Duration::from_secs(5);
static RELOAD_TESTS: Mutex<()> = Mutex::new(());

struct Provider {
    root: TempDir,
    path: PathBuf,
    process: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
    _serial: MutexGuard<'static, ()>,
}

impl Provider {
    fn start() -> Self {
        // Keep copies and execs in separate tests from overlapping. A fork can
        // inherit another test's writable descriptor and briefly block exec,
        // including the provider's probe of a replacement binary.
        let serial = RELOAD_TESTS.lock().unwrap_or_else(PoisonError::into_inner);
        let root = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let path = root.path().join("telltales");
        copy_binary(Path::new(BINARY), &path);
        let mut process = Command::new(&path)
            .arg("codex-mcp")
            .env_clear()
            .env("HOME", root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take();
        let stdout = process.stdout.take().unwrap();
        let (send, output) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            root,
            path,
            process,
            input,
            output,
            _serial: serial,
        }
    }

    fn send(&mut self, content: &str) {
        self.input
            .as_mut()
            .unwrap()
            .write_all(content.as_bytes())
            .unwrap();
    }

    fn response(&self) -> Value {
        serde_json::from_str(&self.output.recv_timeout(TIMEOUT).unwrap()).unwrap()
    }

    fn ping(&mut self, id: &str) {
        self.send(&request(id, "ping"));
        assert_eq!(
            self.response(),
            json!({"jsonrpc": "2.0", "id": id, "result": {}})
        );
    }

    fn image(&self) -> (u64, u64) {
        image(&fs::metadata(format!("/proc/{}/exe", self.process.id())).unwrap())
    }

    fn replacement(&self) -> PathBuf {
        self.root.path().join("replacement")
    }

    fn replace_with(&self, source: &Path) -> (u64, u64) {
        let replacement = self.replacement();
        copy_binary(source, &replacement);
        fs::rename(replacement, &self.path).unwrap();
        image(&fs::metadata(&self.path).unwrap())
    }

    fn finish(mut self) {
        drop(self.input.take());
        assert!(
            self.process
                .wait_timeout(TIMEOUT)
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(matches!(
            self.output.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn request(id: &str, method: &str) -> String {
    format!(
        "{}\n",
        json!({"jsonrpc": "2.0", "id": id, "method": method})
    )
}

fn copy_binary(source: &Path, destination: &Path) {
    fs::copy(source, destination).unwrap();
    fs::set_permissions(destination, fs::Permissions::from_mode(0o755)).unwrap();
}

fn image(metadata: &Metadata) -> (u64, u64) {
    (metadata.dev(), metadata.ino())
}

#[test]
fn reload_keeps_the_same_connection_and_pipelined_requests() {
    let mut provider = Provider::start();
    provider.send(&request("before", "initialize"));
    assert_eq!(
        provider.response()["result"]["serverInfo"]["name"],
        "telltales-statusline"
    );
    let old = provider.image();

    let new = provider.replace_with(Path::new(BINARY));
    assert_ne!(old, new);
    let batch = format!(
        "{}{}{}{{malformed}}\n",
        request("trigger", "resources/list"),
        request("über", "tools/list"),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
    );
    provider.send(&batch);
    assert_eq!(provider.response()["id"], "trigger");
    assert_eq!(provider.image(), new);
    assert_eq!(provider.response()["id"], "über");
    assert_eq!(provider.response()["error"]["code"], -32700);

    let next = provider.replace_with(Path::new(BINARY));
    assert_ne!(next, new);
    provider.ping("after another replacement");
    assert_eq!(provider.image(), next);
    provider.finish();
}

#[test]
fn reload_drains_partial_read_ahead_before_replacing_the_image() {
    let mut provider = Provider::start();
    let partial = request("partial", "ping");
    let (prefix, suffix) = partial.split_at(25);
    provider.send(&format!("{}{prefix}", request("first", "ping")));
    assert_eq!(provider.response()["id"], "first");
    let old = provider.image();

    let new = provider.replace_with(Path::new(BINARY));
    provider.send(suffix);
    assert_eq!(provider.response()["id"], "partial");
    assert_eq!(provider.image(), old);
    provider.ping("after partial");
    assert_eq!(provider.image(), new);
    provider.finish();
}

#[test]
fn reload_keeps_serving_when_the_replacement_is_missing_or_incompatible() {
    let mut provider = Provider::start();
    provider.ping("starting");
    let old = provider.image();

    fs::remove_file(&provider.path).unwrap();
    provider.ping("missing");
    assert_eq!(provider.image(), old);

    symlink(BINARY, &provider.path).unwrap();
    provider.ping("symlink");
    assert_eq!(provider.image(), old);

    let replacement = provider.replacement();
    fs::write(&replacement, b"Invalid executable\n").unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o755)).unwrap();
    fs::rename(&replacement, &provider.path).unwrap();
    provider.ping("invalid format");
    assert_eq!(provider.image(), old);

    provider.replace_with(Path::new("/bin/true"));
    provider.ping("foreign executable");
    provider.ping("same foreign executable");
    assert_eq!(provider.image(), old);

    provider.replace_with(Path::new(BINARY));
    fs::set_permissions(&provider.path, fs::Permissions::from_mode(0o775)).unwrap();
    provider.ping("group writable");
    assert_eq!(provider.image(), old);

    let valid = provider.replace_with(Path::new(BINARY));
    provider.ping("recovered");
    assert_eq!(provider.image(), valid);
    provider.finish();
}
