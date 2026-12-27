//! Registration owns one Claude command, one native preset or one MCP server.
use crate::common::{MAX_SETTINGS, read_file};
use regex::Regex;
use rusqlite::{Connection, OpenFlags, config::DbConfig};
use serde_json::{Value, json};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;
use tempfile::NamedTempFile;
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, value};

const NATIVE: [&str; 6] = [
    "hostname",
    "current-dir",
    "model-with-reasoning",
    "context-used",
    "five-hour-limit",
    "weekly-limit",
];
const SERVER: &str = "telltales-statusline";

/// Read from Codex's SQLite state without creating a database or WAL sidecars.
pub(crate) fn read_codex_db<T>(
    path: &Path,
    query: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    let path = std::path::absolute(path).ok()?;
    // SQLite's Unix NOFOLLOW flag rejects links in every path component.
    // Resolve directory aliases while leaving the final filename unresolved.
    #[cfg(unix)]
    let path = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
    let path = path.as_path();

    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != rustix::process::geteuid().as_raw() {
            return None;
        }
    }

    let mut header = [0; 20];
    fs::File::open(path).ok()?.read_exact(&mut header).ok()?;
    if &header[..16] != b"SQLite format 3\0" {
        return None;
    }
    // A cleanly closed WAL database retains its WAL header. SQLite's
    // ordinary reader can create a WAL file before discovering that its
    // shared-memory sidecar is missing. Open the checkpointed snapshot only
    // when all journals are absent and reject it if a writer starts.
    let immutable = header[18] == 2 && has_no_journal_files(path);
    if header[18] == 2
        && !immutable
        && !["-wal", "-shm"].into_iter().all(|suffix| {
            fs::symlink_metadata(journal_path(path, suffix)).is_ok_and(|meta| meta.is_file())
        })
    {
        return None;
    }
    let conn = open_store(path, immutable)?;
    let result = query(&conn).ok()?;
    (!immutable || has_no_journal_files(path)).then_some(result)
}

fn open_store(path: &Path, immutable: bool) -> Option<Connection> {
    let mut uri = String::from("file:");
    #[cfg(windows)]
    uri.push('/');
    for byte in path.as_os_str().as_encoded_bytes().iter().copied() {
        match byte {
            b'/' | b':' | b'.' | b'-' | b'_' | b'~' => uri.push(char::from(byte)),
            b'\\' if cfg!(windows) => uri.push('/'),
            byte if byte.is_ascii_alphanumeric() => uri.push(char::from(byte)),
            byte => write!(uri, "%{byte:02X}").ok()?,
        }
    }
    // SQLite can otherwise create or initialize the WAL shared-memory sidecar
    // even when the main database was opened read-only.
    uri.push_str("?mode=ro&readonly_shm=1");
    if immutable {
        uri.push_str("&immutable=1");
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let connection = Connection::open_with_flags(uri, flags).ok()?;
    connection.busy_timeout(Duration::from_millis(25)).ok()?;
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .ok()?;
    Some(connection)
}

fn has_no_journal_files(path: &Path) -> bool {
    ["-wal", "-shm", "-journal"].into_iter().all(|suffix| {
        fs::symlink_metadata(journal_path(path, suffix))
            .is_err_and(|err| err.kind() == ErrorKind::NotFound)
    })
}

fn journal_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = match fs::metadata(path) {
            Ok(meta) => meta.permissions().mode() & 0o777,
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0o600,
            Err(e) => return Err(e),
        };
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}

pub fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The file to edit when `path`, or its folder, is a link.
///
/// Replacing the link would cut a user's settings from their dotfiles. In a project, a
/// link that leaves it could bring a private file into the repository or change one
/// outside, so it is refused.
pub fn follow(path: &Path, project: Option<&Path>) -> Result<PathBuf, String> {
    let linked = [Some(path), path.parent()]
        .into_iter()
        .flatten()
        .any(Path::is_symlink);
    if !linked {
        return Ok(path.to_owned());
    }
    let shown = path.display();
    let target = if path.is_symlink() {
        path.canonicalize()
    } else {
        // Only the folder is a link. The file may not exist yet.
        let folder = path.parent().unwrap_or(path).canonicalize();
        folder.map(|folder| folder.join(path.file_name().unwrap_or_default()))
    }
    .map_err(|_| format!("{shown} is a link to a file that does not exist"))?;
    if let Some(project) = project
        && !project
            .canonicalize()
            .is_ok_and(|project| target.starts_with(project))
    {
        return Err(format!(
            "{shown} is a link that leaves the project. Nothing was read or changed."
        ));
    }
    Ok(target)
}

fn location(backend: &str, project: Option<&Path>) -> Result<PathBuf, String> {
    follow(&registration_file(backend, project)?, project)
}

fn registration_file(backend: &str, project: Option<&Path>) -> Result<PathBuf, String> {
    let suffix = match backend {
        "claude" => ".claude/settings.json",
        "codex-mcp" | "codex-native" => ".codex/config.toml",
        _ => return Err(format!("unknown backend: {backend}")),
    };
    if let Some(root) = project {
        return Ok(root.join(suffix));
    }
    if backend == "codex-mcp"
        && let Some(root) = env::var_os("CODEX_HOME").filter(|s| !s.is_empty())
    {
        return Ok(PathBuf::from(root).join("config.toml"));
    }
    env::home_dir()
        .map(|root| root.join(suffix))
        .ok_or_else(|| "home directory unavailable".into())
}

fn executable() -> Result<String, String> {
    env::current_exe()
        .map_err(|e| e.to_string())?
        .into_os_string()
        .into_string()
        .map_err(|_| "executable path is not UTF-8".into())
}

fn render_command(exe: &str) -> String {
    #[cfg(windows)]
    let quoted = format!(r#""{}""#, exe.replace('\\', "/"));
    #[cfg(not(windows))]
    let quoted = shell_words::quote(exe);
    format!("{quoted} render")
}

fn read(path: &Path) -> Result<String, String> {
    let error = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    match read_file(path, 4 * MAX_SETTINGS) {
        Ok(data) => String::from_utf8(data).map_err(|e| error(&e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(error(&e)),
    }
}

fn settings(path: &Path) -> Result<Value, String> {
    let text = read(path)?;
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.is_object() {
        Ok(doc)
    } else {
        Err(format!("{} is not a JSON object", path.display()))
    }
}

fn config(path: &Path) -> Result<DocumentMut, String> {
    read(path)?
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(PartialEq, Eq)]
enum Entry {
    Absent,
    Current,
    Legacy,
    Foreign(String),
}

impl Entry {
    fn ours(&self) -> bool {
        matches!(self, Self::Current | Self::Legacy)
    }
}

fn telltales_exe(command: &str) -> bool {
    matches!(
        command.rsplit(['/', '\\']).next(),
        Some("tell" | "tell.exe" | "telltales" | "telltales.exe")
    )
}

/// The Python script has to be what runs, directly or through Python. Another tool that
/// merely takes `telltales.py` as an argument is someone else's.
fn runs_python_script(command: &str) -> bool {
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"]*"|'[^']*'|\S+"#).expect("valid pattern"));
    static PYTHON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^((python|pypy)[\d.]*w?(\.exe)?|py(\.exe)?)$").expect("valid pattern")
    });
    let mut names = WORD
        .find_iter(command)
        .map(|word| word.as_str().trim_matches(['"', '\'']))
        .filter(|word| !word.starts_with('-'))
        .map(|word| word.rsplit(['/', '\\']).next().unwrap_or_default());
    let first = names.next();
    let script = if first.is_some_and(|name| PYTHON.is_match(name)) {
        names.next()
    } else {
        first
    };
    script == Some("telltales.py")
}

fn claude_entry(doc: &Value, command: &str) -> Entry {
    let entry = &doc["statusLine"];
    if entry.is_null() {
        return Entry::Absent;
    }
    if entry == &json!({"type":"command", "command":command}) {
        return Entry::Current;
    }
    let Some(previous) = entry["command"].as_str() else {
        return Entry::Foreign(entry.to_string());
    };
    if previous == command
        || runs_python_script(previous)
        || shell_words::split(previous).is_ok_and(
            |args| matches!(args.as_slice(), [exe, mode] if telltales_exe(exe) && mode == "render"),
        )
    {
        Entry::Legacy
    } else {
        Entry::Foreign(previous.to_owned())
    }
}

fn strings(item: &Item) -> Option<Vec<&str>> {
    item.as_array()?
        .iter()
        .map(toml_edit::Value::as_str)
        .collect()
}

fn native_items(doc: &DocumentMut) -> Result<Option<Vec<&str>>, String> {
    doc.get("tui")
        .and_then(Item::as_table_like)
        .and_then(|t| t.get("status_line"))
        .map(|item| {
            strings(item).ok_or_else(|| "tui.status_line is not an array of strings".into())
        })
        .transpose()
}

fn mcp_server(doc: &DocumentMut) -> Option<&Item> {
    doc.get("mcp_servers")?.as_table_like()?.get(SERVER)
}

fn needs_codex_home(server: &Item) -> bool {
    server
        .get("env")
        .and_then(|env| env.get("CODEX_HOME"))
        .is_none()
        && !server
            .get("env_vars")
            .and_then(Item::as_array)
            .is_some_and(|names| names.iter().any(|name| name.as_str() == Some("CODEX_HOME")))
}

fn forward_codex_home(server: &mut dyn TableLike) -> Result<(), String> {
    if let Some(names) = server.get_mut("env_vars") {
        names
            .as_array_mut()
            .ok_or_else(|| format!("mcp_servers.{SERVER}.env_vars is not a TOML array"))?
            .push("CODEX_HOME");
    } else {
        server.insert("env_vars", value(Array::from_iter(["CODEX_HOME"])));
    }
    Ok(())
}

fn mcp_entry(doc: &DocumentMut, exe: &str) -> Entry {
    let Some(server) = mcp_server(doc) else {
        return Entry::Absent;
    };
    let command = server
        .get("command")
        .and_then(Item::as_str)
        .unwrap_or_default();
    let args = server.get("args").and_then(strings);
    if !command.is_empty() && server.get("url").is_none() {
        if args.as_deref() == Some(&["codex-mcp"]) {
            if command == exe {
                return Entry::Current;
            }
            if telltales_exe(command) {
                return Entry::Legacy;
            }
        }
        // Python provider as registered by the original Codex setup guide.
        if let Some([flags @ .., "-m", "telltales_cli.codex_statusline"]) = args.as_deref()
            && flags.iter().all(|f| matches!(*f, "-I" | "-u"))
        {
            return Entry::Legacy;
        }
    }
    // Avoid including arbitrary server settings or credentials in diagnostics.
    Entry::Foreign(SERVER.to_owned())
}

pub fn status(backend: &str, project: Option<&Path>) -> Result<Value, String> {
    // Claude status has always inspected the global registration, even when
    // the caller requests a project's section settings.
    if backend == "claude" {
        let exe = executable()?;
        let registered = settings(&location(backend, None)?)
            .is_ok_and(|doc| claude_entry(&doc, &render_command(&exe)).ours());
        return Ok(json!({"registered": registered, "script": exe}));
    }
    let path = location(backend, project)?;
    let doc = config(&path)?;
    let version = env!("CARGO_PKG_VERSION");
    if backend == "codex-native" {
        let items = native_items(&doc).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(json!({
            "version":version, "backend":backend, "path":path,
            "registered":items.as_deref() == Some(&NATIVE), "items":items,
        }));
    }
    let registered = mcp_entry(&doc, &executable()?).ours();
    let enabled = registered
        && mcp_server(&doc)
            .and_then(|s| s.get("enabled"))
            .and_then(Item::as_bool)
            .unwrap_or(true);
    Ok(json!({
        "version":version,"backend":backend,"path":path,"registered":registered,
        "server":SERVER,"enabled":enabled,
    }))
}

fn set_value(table: &mut dyn TableLike, key: &str, mut new: Item) {
    if let Some(old) = table.get_mut(key) {
        if let (Some(a), Some(b)) = (old.as_value(), new.as_value_mut()) {
            *b.decor_mut() = a.decor().clone();
        }
        *old = new;
    } else {
        table.insert(key, new);
    }
}

fn edit_config(
    doc: &mut DocumentMut,
    mcp: bool,
    install: bool,
    foreign: bool,
    exe: &str,
    forward_home: bool,
) -> Result<(), String> {
    let (group, key) = if mcp {
        ("mcp_servers", SERVER)
    } else {
        ("tui", "status_line")
    };
    if !doc.contains_key(group) {
        let mut table = Table::new();
        table.set_implicit(mcp);
        doc.insert(group, Item::Table(table));
    }
    let remove_empty_group = !mcp || doc[group].as_table().is_some_and(Table::is_implicit);
    let section = doc[group]
        .as_table_like_mut()
        .ok_or_else(|| format!("{group} is not a TOML table"))?;
    if !install {
        section.remove(key);
        if section.is_empty() && remove_empty_group {
            doc.remove(group);
        }
    } else if mcp {
        if foreign || !section.contains_key(key) {
            section.insert(key, Item::Table(Table::new()));
        }
        let server = section.get_mut(key).expect("server entry created");
        let add_home = forward_home && needs_codex_home(server);
        let target = server
            .as_table_like_mut()
            .ok_or_else(|| format!("{group}.{key} is not a TOML table"))?;
        if target.get("command").and_then(Item::as_str) != Some(exe) {
            set_value(target, "command", value(exe));
        }
        if target.get("args").and_then(strings).as_deref() != Some(&["codex-mcp"]) {
            set_value(target, "args", value(Array::from_iter(["codex-mcp"])));
        }
        if add_home {
            forward_codex_home(target)?;
        }
    } else {
        set_value(section, key, value(Array::from_iter(NATIVE)));
    }
    Ok(())
}

/// What a tool's settings say about us, read once and shared by the plan and the write.
struct Inspection {
    path: PathBuf,
    json: Value,
    toml: DocumentMut,
    entry: Entry,
    label: &'static str,
    detail: String,
    exe: String,
    command: String,
}

fn inspect(backend: &str, project: Option<&Path>, install: bool) -> Result<Inspection, String> {
    let path = location(backend, project)?;
    let mcp = backend == "codex-mcp";
    let exe = if backend == "codex-native" {
        String::new()
    } else {
        executable()?
    };
    let command = render_command(&exe);
    let mut json = Value::Null;
    let mut toml = DocumentMut::new();
    let (entry, label, detail) = if backend == "claude" {
        json = settings(&path)?;
        (
            claude_entry(&json, &command),
            "statusLine",
            format!("command: {command}"),
        )
    } else {
        toml = config(&path)?;
        if mcp {
            let mut entry = mcp_entry(&toml, &exe);
            if entry == Entry::Current && install && mcp_server(&toml).is_some_and(needs_codex_home)
            {
                entry = Entry::Legacy;
            }
            (entry, "MCP server", format!("command: {exe} codex-mcp"))
        } else {
            let items = native_items(&toml).map_err(|e| format!("{}: {e}", path.display()))?;
            let state = match items {
                None => Entry::Absent,
                Some(v) if v == NATIVE => Entry::Current,
                Some(v) => Entry::Foreign(format!(
                    "[{}]",
                    v.iter()
                        .map(|s| format!("'{s}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            };
            (
                state,
                "native status line",
                format!("items: {}", NATIVE.join(", ")),
            )
        }
    };
    Ok(Inspection {
        path,
        json,
        toml,
        entry,
        label,
        detail,
        exe,
        command,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Registered {
    No,
    Yes,
    /// Ours, but an earlier version or another path wrote it.
    Outdated,
    /// It belongs to another tool. Holds what is there now.
    Foreign(String),
}

/// What the menu shows before it changes anything.
#[derive(Clone, Debug)]
pub struct Plan {
    pub path: PathBuf,
    pub state: Registered,
    /// What installing adds.
    pub adds: String,
}

pub fn plan(backend: &str, project: Option<&Path>) -> Result<Plan, String> {
    let found = inspect(backend, project, true)?;
    Ok(Plan {
        path: found.path,
        state: match found.entry {
            Entry::Absent => Registered::No,
            Entry::Current => Registered::Yes,
            Entry::Legacy => Registered::Outdated,
            Entry::Foreign(current) => Registered::Foreign(current),
        },
        adds: match backend {
            "claude" => found.command,
            "codex-mcp" => format!("{} codex-mcp", found.exe),
            _ => NATIVE.join(", "),
        },
    })
}

pub fn registration(
    backend: &str,
    project: Option<&Path>,
    install: bool,
    force: bool,
    write: bool,
) -> Result<Vec<String>, String> {
    let Inspection {
        path,
        json: mut json_doc,
        toml: mut toml_doc,
        entry,
        label,
        detail,
        exe,
        command,
    } = inspect(backend, project, install)?;
    let location = path.display();
    let mcp = backend == "codex-mcp";
    let forward_home = mcp && install;
    let foreign = matches!(entry, Entry::Foreign(_));
    let mut lines = if install {
        let verb = match entry {
            Entry::Current => return Ok(vec![format!("✓ already registered in {location}")]),
            Entry::Absent => "register",
            Entry::Legacy => "update",
            Entry::Foreign(current) if !force => {
                let conflict = if backend == "codex-native" {
                    "Codex status line"
                } else {
                    label
                };
                return Err(format!(
                    "! {location} already has a {conflict} that is not telltales:\n    {current}\nRe-run with --force to replace it."
                ));
            }
            Entry::Foreign(_) => "replace",
        };
        vec![
            format!("{verb} {label} in {location}"),
            format!("    {detail}"),
        ]
    } else {
        if entry == Entry::Absent {
            return Ok(vec![format!("no {label} in {location}")]);
        }
        if foreign {
            return Ok(vec![format!(
                "! the {label} in {location} is not telltales — leaving it alone"
            )]);
        }
        vec![format!("remove {label} from {location}")]
    };
    if backend != "claude" {
        edit_config(&mut toml_doc, mcp, install, foreign, &exe, forward_home)
            .map_err(|e| format!("{location}: {e}"))?;
    }
    if !write {
        lines.push("! dry run — nothing written. Re-run with --write.".into());
        return Ok(lines);
    }
    let bytes = if let Some(obj) = json_doc.as_object_mut() {
        if install {
            obj.insert(
                "statusLine".into(),
                json!({"type":"command","command":command}),
            );
        } else {
            obj.shift_remove("statusLine");
        }
        format!("{json_doc:#}\n")
    } else {
        toml_doc.to_string()
    };
    atomic(&path, bytes.as_bytes())?;
    lines.push(
        if install {
            "✓ written"
        } else {
            "✓ removed"
        }
        .into(),
    );
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn registrations_are_recognized_under_both_command_names() {
        for exe in ["tell", "telltales"] {
            let command = format!("/opt/bin/{exe} render");
            let doc = json!({"statusLine": {"type": "command", "command": command}});
            assert!(claude_entry(&doc, "/new/telltales render").ours());
        }
        for (command, ours) in [
            ("/opt/bin/teller render", false),
            ("python3 /opt/other-telltales.py", false),
            ("python3 '/opt/my tools/telltales.py'", true),
            ("python3 -I telltales.py", true),
            ("/opt/telltales.py", true),
            (
                r#""C:/Program Files/Python313/python.exe" "C:/me/telltales.py""#,
                true,
            ),
            ("other --wrap /opt/telltales.py", false),
            ("python3 other.py telltales.py", false),
        ] {
            let doc = json!({"statusLine": {"type": "command", "command": command}});
            assert_eq!(claude_entry(&doc, "/new/telltales render").ours(), ours);
        }
    }

    #[test]
    fn dry_runs_and_missing_uninstalls_create_no_files() {
        let tmp = tempdir().unwrap();
        for backend in ["claude", "codex-native", "codex-mcp"] {
            let root = tmp.path().join(backend);
            let plan = registration(backend, Some(&root), true, false, false).unwrap();
            assert!(plan[0].starts_with("register "));
            assert_eq!(plan[2], "! dry run — nothing written. Re-run with --write.");
            assert!(
                registration(backend, Some(&root), false, false, true).unwrap()[0]
                    .starts_with("no ")
            );
            assert!(!root.exists());
        }
    }

    #[test]
    fn malformed_documents_survive_force() {
        let tmp = tempdir().unwrap();
        for (backend, bad) in [
            ("claude", "{"),
            ("claude", "[]"),
            ("codex-native", "[tui"),
            ("codex-native", "tui = true"),
            ("codex-native", "tui.status_line = [1]"),
            ("codex-mcp", "mcp_servers = 1"),
        ] {
            let root = Some(tmp.path());
            let path = location(backend, root).unwrap();
            atomic(&path, bad.as_bytes()).unwrap();
            assert!(registration(backend, root, true, true, true).is_err());
            assert_eq!(fs::read_to_string(path).unwrap(), bad);
        }
    }

    #[test]
    fn claude_recognizes_legacy_commands_and_keeps_sibling_order() {
        let tmp = tempdir().unwrap();
        let root = Some(tmp.path());
        let path = location("claude", root).unwrap();
        atomic(
            &path,
            br#"{"z":true,"statusLine":{"command":"python3 telltales.py"},"q":[],"a":1844674407370955161600}"#,
        )
        .unwrap();
        let result = registration("claude", root, true, false, true).unwrap();
        assert!(result[0].starts_with("update statusLine"));
        let doc = settings(&path).unwrap();
        assert_eq!(
            doc["statusLine"]["command"],
            render_command(&executable().unwrap())
        );
        registration("claude", root, false, false, true).unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "{\n  \"z\": true,\n  \"q\": [],\n  \"a\": 1844674407370955161600\n}\n"
        );
    }

    #[test]
    fn native_install_keeps_comments_and_other_settings() {
        let tmp = tempdir().unwrap();
        let root = Some(tmp.path());
        let path = location("codex-native", root).unwrap();
        let original = "# top\n[tui]\ntheme = 'dark' # keep\nstatus_line = ['model'] # preset\n";
        atomic(&path, original.as_bytes()).unwrap();
        registration("codex-native", root, true, true, true).unwrap();
        let body = fs::read_to_string(&path).unwrap();
        assert_eq!(body, original.replace("['model']", &format!("{NATIVE:?}")));
        let state = status("codex-native", root).unwrap();
        assert_eq!(state["registered"], true);
        assert_eq!(state["items"], json!(NATIVE));
        registration("codex-native", root, false, false, true).unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "# top\n[tui]\ntheme = 'dark' # keep\n"
        );
    }

    #[test]
    fn foreign_entries_require_force_and_survive_uninstall() {
        let tmp = tempdir().unwrap();
        for (backend, foreign) in [
            ("claude", r#"{"statusLine":{"command":"other"}}"#),
            (
                "codex-native",
                "tui.status_line = ['current-dir', 'hostname', 'model-with-reasoning', 'context-used', 'five-hour-limit', 'weekly-limit']",
            ),
            (
                "codex-mcp",
                "[mcp_servers.telltales-statusline]\ncommand = 'foreign'\nargs = ['codex-mcp']",
            ),
        ] {
            let root = Some(tmp.path());
            let path = location(backend, root).unwrap();
            atomic(&path, foreign.as_bytes()).unwrap();
            let rejection = registration(backend, root, true, false, true).unwrap_err();
            assert!(rejection.starts_with("! "));
            assert!(rejection.contains("--force"));
            assert!(
                registration(backend, root, false, true, true).unwrap()[0]
                    .contains("leaving it alone")
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), foreign);
            assert!(
                registration(backend, root, true, true, true).unwrap()[0].starts_with("replace ")
            );
        }
    }

    #[test]
    fn mcp_updates_only_its_command_and_preserves_explicit_disable() {
        let tmp = tempdir().unwrap();
        let root = Some(tmp.path());
        let path = location("codex-mcp", root).unwrap();
        let others = "[features]\ntui_extensions_statusline = false\n[tui]\nstatus_line = ['model']\n[mcp_servers.other]\ncommand = 'other' # keep\n";
        let ours = "[mcp_servers.telltales-statusline]\ncommand = 'python3'\nargs = ['-I','-u','-m','telltales_cli.codex_statusline']\nenabled = false\n";
        atomic(&path, format!("{others}{ours}").as_bytes()).unwrap();
        let result = registration("codex-mcp", root, true, false, true).unwrap();
        assert!(result[0].starts_with("update "));
        let state = status("codex-mcp", root).unwrap();
        assert_eq!(state["registered"], true);
        assert_eq!(state["enabled"], false);
        let doc = config(&path).unwrap();
        let server = mcp_server(&doc).unwrap();
        assert_eq!(
            server["command"].as_str(),
            Some(executable().unwrap().as_str())
        );
        assert_eq!(strings(&server["args"]).unwrap(), ["codex-mcp"]);
        registration("codex-mcp", root, false, false, true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), others);
    }

    #[test]
    fn mcp_accepts_empty_inline_tables_and_keeps_neighboring_settings() {
        let tmp = tempdir().unwrap();
        let root = Some(tmp.path());
        let path = location("codex-mcp", root).unwrap();
        for original in [
            "model = 'other' # keep\nmcp_servers = {} # server map\n",
            "model = 'other' # keep\nmcp_servers = { other = { command = 'example' } } # server map\n",
            "model = 'other' # keep\n[mcp_servers] # server map\n",
        ] {
            atomic(&path, original.as_bytes()).unwrap();
            registration("codex-mcp", root, true, false, true).unwrap();
            assert_eq!(status("codex-mcp", root).unwrap()["registered"], true);
            let output = fs::read_to_string(&path).unwrap();
            assert!(output.contains("model = 'other' # keep"));
            assert!(output.contains("# server map"));
            registration("codex-mcp", root, false, false, true).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }

    #[test]
    fn native_updates_inline_settings_without_reformatting_other_entries() {
        let tmp = tempdir().unwrap();
        let root = Some(tmp.path());
        let path = location("codex-native", root).unwrap();
        let original = "model = 'other' # keep\ntui = { theme = 'dark' } # options\n";
        atomic(&path, original.as_bytes()).unwrap();
        registration("codex-native", root, true, false, true).unwrap();
        assert_eq!(
            status("codex-native", root).unwrap()["items"],
            json!(NATIVE)
        );
        registration("codex-native", root, false, false, true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn all_registrations_are_idempotent_and_reversible() {
        let tmp = tempdir().unwrap();
        for backend in ["claude", "codex-native", "codex-mcp"] {
            let root = Some(tmp.path());
            let path = location(backend, root).unwrap();
            registration(backend, root, true, false, true).unwrap();
            let body = fs::read_to_string(&path).unwrap();
            assert!(
                registration(backend, root, true, false, true).unwrap()[0]
                    .starts_with("✓ already registered")
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), body);
            registration(backend, root, false, false, true).unwrap();
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                if backend == "claude" { "{}\n" } else { "" }
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn replacement_preserves_existing_modes() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        atomic(&path, b"{}").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        atomic(&path, b"{ }").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
}
