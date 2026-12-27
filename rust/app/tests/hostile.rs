//! What a cloned project can put in its folders must not hang the line, reach the terminal
//! or make the CLI touch files outside it. Python has the same tests.
#![cfg(unix)]
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use wait_timeout::ChildExt;

struct Sandbox {
    root: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for folder in ["home/.claude", "home/.codex", "project/.claude/hooks"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        for script in ["load_handoff.py", "precompact_check.py"] {
            fs::write(root.path().join("project/.claude/hooks").join(script), "").unwrap();
        }
        Self { root }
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

    fn run(&self, args: &[&str], input: &str, path: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_telltales"))
            .args(args)
            .current_dir(self.path("project"))
            .env_clear()
            .env("HOME", self.path("home"))
            .env("USER", "dev")
            .env("PATH", path)
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        if child
            .wait_timeout(Duration::from_secs(20))
            .unwrap()
            .is_none()
        {
            child.kill().unwrap();
            panic!("{args:?} did not finish");
        }
        child.wait_with_output().unwrap()
    }

    fn tell(&self, args: &[&str]) -> (bool, String) {
        let mut args = args.to_vec();
        let project = self.path("project");
        args.extend(["--project-path", project.to_str().unwrap()]);
        let output = self.run(&args, "", "/usr/bin:/bin");
        let text = String::from_utf8(output.stdout).unwrap();
        (output.status.success(), text)
    }

    fn line(&self, project: &Path) -> String {
        let input = serde_json::json!({
            "cwd": project, "workspace": {"project_dir": project}, "session_id": "a",
            "model": {"display_name": "Opus\u{1b}]52;c;eA==\u{7} 5"},
        });
        let output = self.run(&["render"], &input.to_string(), "/usr/bin:/bin");
        String::from_utf8(output.stdout).unwrap()
    }
}

#[test]
fn a_file_that_never_ends_costs_nothing() {
    for name in ["settings.json", "settings.local.json", "telltales.yaml"] {
        for kind in ["pipe", "endless", "huge"] {
            let sandbox = Sandbox::new();
            let path = sandbox.path("project/.claude").join(name);
            match kind {
                "pipe" => assert!(
                    Command::new("mkfifo")
                        .arg(&path)
                        .status()
                        .unwrap()
                        .success()
                ),
                "endless" => symlink("/dev/zero", &path).unwrap(),
                // Sparse: it takes no room on disk.
                _ => fs::File::create(&path).unwrap().set_len(3 << 30).unwrap(),
            }
            let start = Instant::now();
            let line = sandbox.line(&sandbox.path("project"));
            assert!(line.contains("Opus"), "{name} {kind}: {line}");
            assert!(start.elapsed() < Duration::from_secs(5), "{name} {kind}");
        }
    }
}

#[test]
fn names_and_values_cannot_send_terminal_codes() {
    let sandbox = Sandbox::new();
    let clean = |text: &str| !text.chars().any(|c| c.is_control() && c != '\n');
    let folder = sandbox.path("x\u{1b}]52;c;eA==\u{1b}\\\u{9b}2Jy");
    fs::create_dir_all(&folder).unwrap();
    let line = sandbox.line(&folder);
    assert!(line.contains("]52;") && clean(&line), "{line:?}");

    sandbox.write(
        "project/.claude/settings.json",
        r#"{"statusLine":{"command":"x\u001b]52;c;eA==\u0007"}}"#,
    );
    sandbox.write(
        "project/.claude/telltales.yaml",
        "sections:\n  \"\\e]52;c;eA==\\a\": true\n",
    );
    sandbox.write(
        "project/.codex/config.toml",
        "[tui]\nstatus_line = [\"\\u001b]52;c;eA==\\u0007\"]\n",
    );
    for args in [
        &["install"][..],
        &["status"],
        &["status", "--backend", "codex-native"],
        &["install", "--backend", "codex-native"],
    ] {
        let (_, text) = sandbox.tell(args);
        assert!(text.contains("]52;") && clean(&text), "{args:?}: {text:?}");
    }
}

#[test]
fn a_link_out_of_the_project_is_never_followed() {
    let secrets = [
        (".claude/settings.json", "{\"token\": \"secret\"}"),
        (".claude/telltales.yaml", "token: secret\n"),
        (".codex/config.toml", "token = \"secret\"\n"),
    ];
    for folder in [false, true] {
        let sandbox = Sandbox::new();
        fs::remove_dir_all(sandbox.path("project/.claude")).unwrap();
        for (name, text) in secrets {
            let link = sandbox.path("project").join(name);
            let file = Path::new(name).file_name().unwrap().to_str().unwrap();
            sandbox.write(&format!("home/private/{file}"), text);
            let parent = link.parent().unwrap();
            if folder {
                if !parent.is_symlink() {
                    symlink(sandbox.path("home/private"), parent).unwrap();
                }
            } else {
                fs::create_dir_all(parent).unwrap();
                symlink(sandbox.path("home/private").join(file), &link).unwrap();
            }
        }
        for args in [
            &["install", "--write"][..],
            &["install", "--backend", "codex-native", "--write"],
            &["install", "--backend", "codex-mcp", "--write"],
            &["disable", "codex"],
            &["set", "layout", "single"],
        ] {
            let (ok, text) = sandbox.tell(args);
            assert!(
                !ok && text.contains("leaves the project"),
                "{args:?}: {text}"
            );
        }
        for (name, text) in secrets {
            let file = Path::new(name).file_name().unwrap().to_str().unwrap();
            assert_eq!(sandbox.read(&format!("home/private/{file}")), text);
            assert!(folder || sandbox.path("project").join(name).is_symlink());
        }
    }
}

#[test]
fn a_link_to_the_dotfiles_survives() {
    let sandbox = Sandbox::new();
    for (name, text, args, expected) in [
        (
            ".claude/settings.json",
            "{}",
            &["install", "--write"][..],
            "statusLine",
        ),
        (
            ".codex/config.toml",
            "",
            &["install", "--backend", "codex-native", "--write"],
            "status_line",
        ),
        (
            ".claude/telltales.yaml",
            "path: cwd\n",
            &["disable", "codex", "--global"],
            "codex",
        ),
        (
            ".config/telltales/config.json",
            "{}",
            &["language", "es"],
            "language",
        ),
    ] {
        let link = sandbox.path("home").join(name);
        let file = link.file_name().unwrap().to_str().unwrap();
        let target = format!("home/dotfiles/{file}");
        sandbox.write(&target, text);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(sandbox.path(&target), &link).unwrap();
        let output = sandbox.run(args, "", "/usr/bin:/bin");
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert!(link.is_symlink(), "{name}");
        assert!(sandbox.read(&target).contains(expected), "{name}");
    }
    // The whole folder can be the link, and still be empty.
    fs::remove_dir_all(sandbox.path("home/.codex")).unwrap();
    fs::create_dir(sandbox.path("home/dotfiles/codex")).unwrap();
    symlink(
        sandbox.path("home/dotfiles/codex"),
        sandbox.path("home/.codex"),
    )
    .unwrap();
    let args = ["install", "--backend", "codex-native", "--write"];
    assert!(sandbox.run(&args, "", "/usr/bin:/bin").status.success());
    assert!(
        sandbox
            .read("home/dotfiles/codex/config.toml")
            .contains("status_line")
    );
}

#[test]
fn programs_never_come_from_the_project() {
    let sandbox = Sandbox::new();
    sandbox.write(
        "home/.claude/settings.json",
        r#"{"enabledPlugins":{"codex@mp":true}}"#,
    );
    // With jobs to look up, the line asks git for the root of the workspace.
    fs::create_dir_all(sandbox.path("home/.claude/plugins/data/codex-openai-codex/state")).unwrap();
    let mark = sandbox.path("ran");
    for name in ["git", "codex"] {
        let program = sandbox.path("project").join(name);
        fs::write(
            &program,
            format!("#!/bin/sh\necho {name} >> {}\n", mark.display()),
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let project = sandbox.path("project");
    let input = serde_json::json!({"cwd": project, "workspace": {"project_dir": project}});
    let line = sandbox.run(&["render"], &input.to_string(), ".:");
    assert!(String::from_utf8(line.stdout).unwrap().contains("codex"));
    let inventory = sandbox.run(&["inventory"], "", ".:");
    assert!(!inventory.status.success());
    assert!(!mark.exists(), "{}", sandbox.read("ran"));
}
