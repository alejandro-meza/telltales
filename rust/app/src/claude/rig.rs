use super::{Line, Style, first_truthy, mapping, truthy};
use crate::common::{MAX_SETTINGS, find_program, handoff_installed, read_file};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

pub(super) const DELEGATION_PLUGINS: &[(&str, &str)] = &[
    ("codex", "codex-openai-codex"),
    ("kimi", "kimi-kimi-plugin-cc"),
    ("kilo", "kilo-kilo-plugin-cc"),
    ("api", "api-api-plugin-cc"),
    ("cline", "cline-cline-plugin-cc"),
    ("lumo", "lumo-lumo-plugin-cc"),
    ("pi", "pi-pi-plugin-cc"),
    ("agy", "agy-antigravity-agy"),
];

pub(super) struct Rig<'a> {
    pub cwd: Option<&'a str>,
    pub project: &'a str,
    home: PathBuf,
    plugins: OnceCell<Map<String, Value>>,
    installed: OnceCell<Vec<String>>,
    state_dir: OnceCell<String>,
}

impl<'a> Rig<'a> {
    pub fn new(cwd: Option<&'a str>, project: &'a str, home: PathBuf) -> Self {
        Self {
            cwd,
            project,
            home,
            plugins: OnceCell::new(),
            installed: OnceCell::new(),
            state_dir: OnceCell::new(),
        }
    }

    fn plugins(&self) -> &Map<String, Value> {
        self.plugins.get_or_init(|| {
            let project = Path::new(self.project).join(".claude");
            let mut plugins = Map::new();
            for path in [
                self.home.join(".claude/settings.json"),
                project.join("settings.json"),
                project.join("settings.local.json"),
                PathBuf::from("/etc/claude-code/managed-settings.json"),
            ] {
                if let Some(Value::Object(layer)) = read_json(&path)
                    .and_then(|mut settings| settings.as_object_mut()?.remove("enabledPlugins"))
                {
                    plugins.extend(layer);
                }
            }
            plugins
        })
    }

    /// Claude Code's record of installed plugins, if it can be read.
    fn registry(&self) -> Option<Map<String, Value>> {
        let path = self.home.join(".claude/plugins/installed_plugins.json");
        match read_json(&path)?.get_mut("plugins")?.take() {
            Value::Object(plugins) => Some(plugins),
            _ => None,
        }
    }

    /// Without a readable registry, a plugin named in the settings counts.
    fn plugin_installed(&self, label: &str) -> bool {
        self.installed
            .get_or_init(|| {
                let keys: Vec<String> = match self.registry() {
                    Some(plugins) => plugins
                        .into_iter()
                        .filter(|(_, entries)| truthy(entries))
                        .map(|(key, _)| key)
                        .collect(),
                    None => self.plugins().keys().cloned().collect(),
                };
                keys.iter()
                    .filter_map(|key| key.split('@').next().map(str::to_owned))
                    .collect()
            })
            .iter()
            .any(|name| name == label)
    }

    /// Whether the tool a section reports on is there. The rest always are.
    pub fn section_installed(&self, name: &str) -> bool {
        if name == "handoff" {
            handoff_installed(Path::new(self.project), false)
        } else if name == "jev" || DELEGATION_PLUGINS.iter().any(|(label, _)| *label == name) {
            self.plugin_installed(name)
        } else {
            true
        }
    }

    fn plugin_enabled(&self, label: &str) -> bool {
        self.plugins()
            .iter()
            .any(|(key, value)| key.split('@').next() == Some(label) && truthy(value))
    }

    fn state_dir(&self) -> &str {
        self.state_dir.get_or_init(|| {
            let root = self
                .cwd
                .and_then(git_root)
                .unwrap_or_else(|| self.project.to_owned());
            state_dir_name(&root)
        })
    }

    pub fn delegation(&self, label: &str, data_dir: &str, disabled: &str) -> Option<Line> {
        if !self.plugin_installed(label) {
            return None;
        }
        if !self.plugin_enabled(label) {
            return disabled_label(label, disabled);
        }
        let state = self
            .home
            .join(".claude/plugins/data")
            .join(data_dir)
            .join("state");
        let style = if state.is_dir() {
            let path = state.join(self.state_dir()).join("state.json");
            match read_json(&path) {
                Some(value) => job_style(&value["jobs"])?,
                None => "white",
            }
        } else {
            "white"
        };
        Some(Line::label(label, style))
    }

    pub fn jev(&self, disabled: &str) -> Option<Line> {
        if !self.plugin_installed("jev") {
            return None;
        }
        if !self.plugin_enabled("jev") {
            return disabled_label("jev", disabled);
        }
        let style = if jev_credential() {
            let data_dir = env::var_os("JEV_PLUGIN_DATA")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| self.home.join(".claude/plugins/data/jev-jev-plugin-cc"));
            let log = data_dir
                .join("state")
                .join(self.state_dir())
                .join("decisions.jsonl");
            jev_log_style(&log).ok()?
        } else {
            "bold red"
        };
        Some(Line::label("jev", style))
    }

    pub fn skills(&self) -> Option<Line> {
        let global = count_skills(&self.home.join(".claude/skills"));
        let local = count_skills(&Path::new(self.project).join(".claude/skills"));
        let installed = self.registry();
        let mut plugin_count = 0;
        for (key, enabled) in self.plugins() {
            if !truthy(enabled) {
                continue;
            }
            let Some(entries) = installed
                .as_ref()
                .and_then(|plugins| plugins.get(key))
                .filter(|value| truthy(value))
            else {
                continue;
            };
            for entry in entries.as_array()? {
                mapping(entry)?;
                let path = &entry["installPath"];
                if truthy(path) {
                    plugin_count += count_skills(&Path::new(path.as_str()?).join("skills"));
                }
            }
        }

        let mut line = Line::label("skills:", "dim");
        for (index, (prefix, count)) in [("G", global), ("L", local), ("+", plugin_count)]
            .into_iter()
            .enumerate()
        {
            if index > 0 {
                line.push(" ", "dim");
            }
            line.push(
                format!("{prefix}{count}"),
                if count > 0 { "cyan" } else { "dim" },
            );
        }
        Some(line)
    }
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&read_file(path, MAX_SETTINGS).ok()?).ok()
}

fn disabled_label(label: &str, disabled: &str) -> Option<Line> {
    (disabled == "grey").then(|| Line::label(label, "bright_black"))
}

fn count_skills(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("SKILL.md").symlink_metadata().is_ok())
        .count()
}

fn git_root(cwd: &str) -> Option<String> {
    // A file lets us enforce the timeout even when a child fills its output.
    let mut output = tempfile::tempfile().ok()?;
    let mut child = Command::new(find_program("git")?)
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .stdout(output.try_clone().ok()?)
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .ok()?;
    let status = match child.wait_timeout(Duration::from_secs(1)) {
        Ok(Some(status)) => status,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    if !status.success() {
        return None;
    }
    output.seek(SeekFrom::Start(0)).ok()?;
    let mut root = String::new();
    output.read_to_string(&mut root).ok()?;
    let root = root.trim_matches(super::py_whitespace);
    (!root.is_empty()).then(|| root.to_owned())
}

fn realpath(path: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    if let Ok(resolved) = fs::canonicalize(path) {
        let path = resolved.to_string_lossy();
        if let Some(path) = path.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{path}")));
        }
        if let Some(path) = path.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(path));
        }
        return Ok(resolved);
    }

    fn resolve(path: &Path, current: &mut PathBuf, links: &mut HashSet<PathBuf>) {
        for component in path.components() {
            match component {
                Component::Prefix(_) | Component::RootDir => current.push(component.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    current.pop();
                }
                Component::Normal(name) => {
                    let entry = current.join(name);
                    if let Ok(target) = entry.read_link() {
                        if links.insert(entry.clone()) {
                            resolve(&target, current, links);
                            links.remove(&entry);
                        } else {
                            current.push(name);
                        }
                    } else {
                        current.push(name);
                    }
                }
            }
        }
    }

    let mut current = PathBuf::new();
    resolve(
        &std::path::absolute(path)?,
        &mut current,
        &mut HashSet::new(),
    );
    Ok(current)
}

fn state_dir_name(root: &str) -> String {
    let canonical = realpath(Path::new(root)).unwrap_or_else(|_| PathBuf::from(root));
    let base = root
        .rsplit(std::path::is_separator)
        .next()
        .unwrap_or_default();
    let mut slug = String::new();
    let mut replacing = false;
    for c in base.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            slug.push(c);
            replacing = false;
        } else if !replacing {
            slug.push('-');
            replacing = true;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "workspace" } else { slug };
    let hash = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let hash = hash[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("{slug}-{hash}")
}

fn job_style(jobs: &Value) -> Option<Style> {
    if !truthy(jobs) {
        return Some("white");
    }
    let mut latest = None;
    for job in jobs.as_array()? {
        job.as_object()?;
        let key = first_truthy(&[
            &job["updatedAt"],
            &job["createdAt"],
            &job["startedAt"],
            &job["timestamp"],
        ])
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string())
        })
        .unwrap_or_default();
        if latest
            .as_ref()
            .is_none_or(|(latest_key, _)| key > *latest_key)
        {
            latest = Some((key, &job["status"]));
        }
    }
    let Some((_, status)) = latest.filter(|(_, status)| truthy(status)) else {
        return Some("white");
    };
    Some(match status {
        Value::Array(_) | Value::Object(_) => return None,
        _ => match status.as_str().unwrap_or_default() {
            "queued" | "running" | "cancelling" => "bold yellow",
            "completed" => "cyan",
            "failed" | "timeout" => "bold red",
            "cancelled" | "interrupted" | "abandoned" => "magenta",
            _ => "bold magenta",
        },
    })
}

fn jev_credential() -> bool {
    let set = |key| env::var_os(key).is_some_and(|value| !value.is_empty());
    let backend = env::var("JEV_PLUGIN_BACKEND");
    match backend.as_deref() {
        Ok("openrouter") => set("OPENROUTER_API_KEY"),
        Ok("typesafe") => set("TYPESAFE_API_KEY"),
        Ok("") | Err(env::VarError::NotPresent) => {
            set("OPENROUTER_API_KEY") || set("TYPESAFE_API_KEY")
        }
        _ => false,
    }
}

fn scan_jev_log(log: &mut (impl Read + Seek)) -> io::Result<Style> {
    const BLOCK: u64 = 64 * 1024;
    let mut outcomes = HashMap::new();
    let mut state = |raw: &[u8]| -> io::Result<Option<Style>> {
        let Ok(row) = serde_json::from_slice::<Value>(raw) else {
            return Ok(None);
        };
        let id = &row["decision_id"];
        if !truthy(id) {
            return Ok(None);
        }
        if id.is_object() || id.is_array() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid decision ID",
            ));
        }
        let key = id.to_string();
        if row["type"] == "outcome" {
            outcomes
                .entry(key)
                .or_insert_with(|| truthy(&row["human_override"]));
            Ok(None)
        } else {
            Ok(Some(match outcomes.get(&key) {
                Some(true) => "magenta",
                Some(false) => "cyan",
                None => "bold yellow",
            }))
        }
    };

    let mut position = log.seek(SeekFrom::End(0))?;
    let mut tail = Vec::new();
    while position > 0 {
        let step = position.min(BLOCK);
        position -= step;
        log.seek(SeekFrom::Start(position))?;
        let mut chunk = vec![0; step as usize];
        log.read_exact(&mut chunk)?;
        chunk.append(&mut tail);
        let mut lines = chunk.split(|byte| *byte == b'\n');
        tail = lines.next().unwrap_or_default().to_vec();
        for line in lines.rev() {
            if let Some(style) = state(line)? {
                return Ok(style);
            }
        }
    }
    Ok(state(&tail)?.unwrap_or("white"))
}

fn jev_log_style(path: &Path) -> io::Result<Style> {
    match File::open(path).and_then(|mut file| scan_jev_log(&mut file)) {
        Err(error) if error.kind() != io::ErrorKind::InvalidData => Ok("white"),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ties_keep_the_first_job_and_each_job_uses_its_first_timestamp() {
        assert_eq!(
            job_style(&json!([
                {"updatedAt": "c", "status": "queued"},
                {"createdAt": "c", "status": "completed"},
                {"updatedAt": "b", "createdAt": "z", "status": "failed"}
            ])),
            Some("bold yellow")
        );
        assert_eq!(
            job_style(&json!([{"status": "abandoned"}, {"status": "failed"}])),
            Some("magenta")
        );
    }

    #[test]
    fn last_jev_outcome_wins_across_read_blocks() {
        let log = format!(
            "{{\"decision_id\":\"one\",\"detail\":\"{}\"}}\n{{\"decision_id\":\"one\",\"type\":\"outcome\"}}\n{{\"decision_id\":\"one\",\"type\":\"outcome\",\"human_override\":true}}\n{{",
            "x".repeat(70 * 1024)
        );
        assert_eq!(scan_jev_log(&mut io::Cursor::new(log)).unwrap(), "magenta");
    }

    #[cfg(unix)]
    #[test]
    fn workspaces_use_the_alias_for_the_slug_and_the_real_path_for_the_hash() {
        let temp = tempfile::tempdir().unwrap();
        let actual = temp.path().join("actual");
        fs::create_dir(&actual).unwrap();
        let alias = temp.path().join("alias !!");
        std::os::unix::fs::symlink(&actual, &alias).unwrap();
        let old = state_dir_name(actual.to_str().unwrap());
        let new = state_dir_name(alias.to_str().unwrap());
        assert_eq!(old.strip_prefix("actual-"), new.strip_prefix("alias-"));
        assert_eq!(
            realpath(&alias.join("missing/../tail")).unwrap(),
            actual.canonicalize().unwrap().join("tail")
        );
        assert!(state_dir_name(&format!("{}/", alias.display())).starts_with("workspace-"));
    }
}
