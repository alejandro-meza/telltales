use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

const CALL_TIMEOUT: Duration = Duration::from_secs(5);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_MESSAGE: u64 = 16 * 1024 * 1024;
pub(super) const CHILD_ENV: &str = "TELLTALES_INVENTORY_CHILD";

pub(super) struct Client {
    child: Child,
    requests: Option<Sender<Vec<u8>>>,
    replies: Receiver<Value>,
    deadline: Instant,
    id: u64,
    available: bool,
}

impl Client {
    pub(super) fn connect(project: &Path) -> Result<Self, String> {
        Self::spawn(
            Command::new("codex").args(["app-server", "--stdio"]),
            project,
            TOTAL_TIMEOUT,
        )
    }

    pub(super) fn connect_auto(project: &Path) -> Result<Self, String> {
        let original_path = std::env::var_os("PATH").unwrap_or_default();
        let directories = codex_path(project, &original_path);
        let executable = directories
            .iter()
            .find_map(|directory| {
                let filename = if cfg!(windows) { "codex.exe" } else { "codex" };
                let path = directory.join(filename);
                let target = path.canonicalize().ok()?;
                if target.starts_with(project) {
                    return None;
                }
                let metadata = target.metadata().ok()?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if metadata.permissions().mode() & 0o111 == 0 {
                        return None;
                    }
                }
                metadata.is_file().then_some(path)
            })
            .ok_or("could not find Codex app-server outside the project")?;
        let path = std::env::join_paths(directories).map_err(|error| error.to_string())?;
        Self::spawn(
            Command::new(executable).env("PATH", path).args([
                "app-server",
                "--stdio",
                "-c",
                r#"mcp_servers.telltales-statusline={enabled=false,command="telltales",args=["codex-mcp"]}"#,
            ]),
            project,
            TOTAL_TIMEOUT,
        )
    }

    #[cfg(all(test, unix))]
    pub(super) fn start(
        command: &mut Command,
        project: &Path,
        timeout: Duration,
    ) -> Result<Self, String> {
        Self::spawn(command, project, timeout)
    }

    fn spawn(command: &mut Command, project: &Path, timeout: Duration) -> Result<Self, String> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .current_dir(project)
            .env(CHILD_ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start Codex app-server: {error}"))?;
        let mut input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (requests, outgoing) = mpsc::channel::<Vec<u8>>();
        let (incoming, replies) = mpsc::sync_channel(2);
        let mut client = Self {
            child,
            requests: Some(requests),
            replies,
            deadline: Instant::now() + timeout,
            id: 0,
            available: true,
        };
        thread::Builder::new()
            .name("inventory-write".into())
            .spawn(move || {
                for request in outgoing {
                    if input.write_all(&request).is_err() || input.flush().is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| "could not create app-server writer".to_owned())?;
        thread::Builder::new()
            .name("inventory-read".into())
            .spawn(move || {
                let mut output = BufReader::new(output);
                let mut frame = Vec::new();
                loop {
                    frame.clear();
                    match (&mut output)
                        .take(MAX_MESSAGE + 1)
                        .read_until(b'\n', &mut frame)
                    {
                        Ok(len) if len > 0 && len as u64 <= MAX_MESSAGE => {}
                        _ => break,
                    }
                    if let Ok(message) = serde_json::from_slice::<Value>(&frame)
                        && message["id"].is_u64()
                        && (message.get("result").is_some() || message.get("error").is_some())
                        && incoming.send(message).is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|_| "could not create app-server reader".to_owned())?;
        client.call("initialize", json!({
            "clientInfo": {"name": "telltales-inventory", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true},
        })).map_err(str::to_owned)?;
        client
            .send(json!({"method": "initialized"}))
            .map_err(str::to_owned)?;
        Ok(client)
    }

    fn send(&self, message: Value) -> Result<(), &'static str> {
        let mut frame = message.to_string().into_bytes();
        frame.push(b'\n');
        self.requests
            .as_ref()
            .ok_or("app-server input unavailable")?
            .send(frame)
            .map_err(|_| "app-server input unavailable")
    }

    pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value, &'static str> {
        if !self.available || Instant::now() >= self.deadline {
            return Err("app-server unavailable");
        }
        self.id += 1;
        let result = self.exchange(method, params);
        // A rejected method leaves the transport usable for the other sections.
        if matches!(
            result,
            Err("app-server timed out or disconnected" | "app-server input unavailable")
        ) {
            self.available = false;
        }
        result
    }

    fn exchange(&self, method: &str, params: Value) -> Result<Value, &'static str> {
        self.send(json!({"id": self.id, "method": method, "params": params}))?;
        let deadline = self.deadline.min(Instant::now() + CALL_TIMEOUT);
        loop {
            let mut message = self
                .replies
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "app-server timed out or disconnected")?;
            if message["id"].as_u64() != Some(self.id) {
                if Instant::now() >= deadline {
                    return Err("app-server timed out or disconnected");
                }
                continue;
            }
            if message.get("error").is_some() || message.get("result").is_none() {
                return Err("app-server rejected request");
            }
            return Ok(message["result"].take());
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.requests.take();
        if !matches!(
            self.child.wait_timeout(Duration::from_millis(250)),
            Ok(Some(_))
        ) {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process_group};
                // The stdio child started a fresh process group. A Codex launcher
                // and its descendants may otherwise survive killing the launcher.
                let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn codex_path(project: &Path, path: &std::ffi::OsStr) -> Vec<PathBuf> {
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .filter_map(|directory| directory.canonicalize().ok())
        .filter(|directory| directory.is_dir() && !directory.starts_with(project))
        .collect()
}
