//! Codex inventory refresh and cache-backed footer sections.
mod auto;
mod delegations;
mod mcp;
mod state;
mod transport;

use crate::common::one_line;
use crate::{config, provider};
#[cfg(target_os = "linux")]
pub(crate) use auto::workers_running;
pub(crate) use auto::{WORKER_ARG, run as run_auto_worker};
use chrono::Utc;
use clap::{Parser, error::ErrorKind};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use transport::Client;

const CACHE: &str = ".codex/telltales-inventory.json";
const FRESH_SECS: i64 = 300;
const CACHE_LIMIT: u64 = 1024 * 1024;
const SECTIONS: [&str; 3] = ["skills", "mcp", "delegations"];
const SKILL_SCOPES: [(&str, &str); 5] = [
    ("user", "G"),
    ("repo", "L"),
    ("plugin", "+"),
    ("system", "S"),
    ("admin", "A"),
];

#[derive(Parser)]
#[command(
    bin_name = "tell inventory",
    about = "Inspect Codex resources and optionally refresh the footer cache"
)]
struct Args {
    #[arg(
        long,
        requires = "activation",
        conflicts_with_all = ["project_path", "thread_id", "json", "write", "inherit"],
        help = "Change the automatic refresh default for the current Codex profile"
    )]
    global: bool,
    #[arg(long, value_name = "DIR")]
    project_path: Option<PathBuf>,
    #[arg(long, value_name = "ID")]
    thread_id: Option<String>,
    #[arg(long)]
    json: bool,
    #[arg(long, help = "Write the project inventory cache for the Codex footer")]
    write: bool,
    #[arg(
        long,
        group = "activation",
        help = "Write the cache and enable refresh for this project, or enable it globally"
    )]
    auto: bool,
    #[arg(
        long,
        group = "activation",
        help = "Disable background refresh for this project or globally"
    )]
    no_auto: bool,
    #[arg(
        long,
        group = "activation",
        help = "Clear the project override and follow the global default"
    )]
    inherit: bool,
}

fn project(path: Option<PathBuf>) -> Result<PathBuf, String> {
    let directory = match path {
        Some(path) => path,
        None => {
            let cwd = std::env::current_dir().map_err(|err| err.to_string())?;
            cwd.to_str().and_then(provider::project).unwrap_or(cwd)
        }
    };
    fs::canonicalize(&directory)
        .ok()
        .filter(|path| path.is_dir() && path.to_str().is_some())
        .ok_or_else(|| {
            format!(
                "{} is not an accessible UTF-8 project directory",
                directory.display()
            )
        })
}

pub fn run(args: &[OsString]) -> u8 {
    let args = match Args::try_parse_from(
        std::iter::once(OsString::from("inventory")).chain(args.iter().cloned()),
    ) {
        Ok(args) => args,
        Err(error) => {
            let status = if error.kind() == ErrorKind::DisplayHelp {
                0
            } else {
                2
            };
            let _ = error.print();
            return status;
        }
    };
    match execute(args) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("tell inventory: {}", one_line(&error));
            1
        }
    }
}

/// Automatic refresh settings: the project's own (`None` follows the global one), and the
/// global default.
pub fn preferences(project: &Path) -> (Option<bool>, bool) {
    state::preferences(&root(project))
}

pub fn set_global(enabled: bool) -> Result<(), String> {
    state::set_global(enabled)
}

/// Turning it on asks Codex for a first sample, which can take a few seconds.
pub fn set_project(project_dir: &Path, enabled: Option<bool>) -> Result<(), String> {
    let project = project(Some(root(project_dir)))?;
    match enabled {
        None => state::set_project(&project, None),
        Some(false) => state::set_project(&project, Some(state::Override::Disabled)),
        Some(true) => {
            check_cache_path(&project)?;
            let (data, _) = collect(&project, None)?;
            auto::write_manual(&project, &snapshot(data))?;
            state::set_project(&project, Some(state::Override::Local))
        }
    }
}

fn root(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(provider::project)
        .unwrap_or_else(|| path.to_owned())
}

fn check_cache_path(project: &Path) -> Result<(), String> {
    if cache_path(&config::load(Some(project), true)) == CACHE {
        return Ok(());
    }
    Err(format!(
        "--auto requires the default inventory_path ({CACHE})"
    ))
}

fn collect(project: &Path, thread: Option<&str>) -> Result<(Value, Vec<String>), String> {
    let mut client = Client::connect(project)?;
    let (data, failures) = refresh(&mut client, project, thread);
    drop(client);
    if data.as_object().is_none_or(Map::is_empty) {
        return Err(format!(
            "Codex inventory unavailable ({})",
            failures.join("; ")
        ));
    }
    Ok((data, failures))
}

fn snapshot(data: Value) -> Value {
    json!({"version": 1, "refreshedAt": Utc::now().timestamp(), "sections": data})
}

fn execute(args: Args) -> Result<(), String> {
    if args.global {
        return state::set_global(args.auto);
    }
    let project = project(args.project_path)?;
    if args.no_auto {
        return state::set_project(&project, Some(state::Override::Disabled));
    }
    if args.inherit {
        return state::set_project(&project, None);
    }
    if args.auto {
        check_cache_path(&project)?;
    }
    let thread = args
        .thread_id
        .or_else(|| std::env::var("CODEX_THREAD_ID").ok())
        .filter(|id| !id.is_empty());
    if thread.as_deref().is_some_and(|id| !valid_thread(id)) {
        return Err("invalid Codex parent thread ID".into());
    }
    let (data, failures) = collect(&project, thread.as_deref())?;
    for failure in failures {
        eprintln!("tell inventory: {}", one_line(&failure));
    }
    let cache = snapshot(data.clone());
    if args.write || args.auto {
        auto::write_manual(&project, &cache)?;
    }
    if args.auto {
        state::set_project(&project, Some(state::Override::Local))?;
    }
    if args.json {
        println!("{cache:#}");
    } else {
        print!("{}", plain_inventory(&data));
    }
    Ok(())
}

fn valid_thread(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn write_cache(project: &Path, cache: &Value) -> Result<(), String> {
    let directory = project.join(".codex");
    fs::create_dir_all(&directory).map_err(|err| format!("{}: {err}", directory.display()))?;
    if directory.canonicalize().ok().as_deref() != Some(directory.as_path()) {
        return Err("project .codex cache directory must be inside the project".into());
    }
    write_snapshot(&project.join(CACHE), cache)
}

fn write_snapshot(path: &Path, cache: &Value) -> Result<(), String> {
    let bytes = format!("{cache:#}\n");
    if bytes.len() as u64 > CACHE_LIMIT {
        return Err("inventory cache exceeds 1 MiB".into());
    }
    let directory = path.parent().expect("inventory cache path has a parent");
    let mut staged = tempfile::NamedTempFile::new_in(directory).map_err(|err| err.to_string())?;
    staged
        .write_all(bytes.as_bytes())
        .and_then(|()| staged.as_file().sync_all())
        .map_err(|err| err.to_string())?;
    staged.persist(path).map_err(|err| err.to_string())?;
    #[cfg(unix)]
    File::open(directory)
        .and_then(|dir| dir.sync_all())
        .map_err(|err| err.to_string())?;
    Ok(())
}

fn refresh(client: &mut Client, project: &Path, thread: Option<&str>) -> (Value, Vec<String>) {
    let local = thread.and_then(|id| delegations::local_summary(project, id));
    let (mut sections, failures) = refresh_selected(
        client,
        project,
        thread.filter(|_| local.is_none()),
        true,
        true,
    );
    if let Some(delegations) = local {
        sections["delegations"] = delegations;
    }
    (sections, failures)
}

fn refresh_selected(
    client: &mut Client,
    project: &Path,
    thread: Option<&str>,
    skills: bool,
    mcp: bool,
) -> (Value, Vec<String>) {
    let mut sections = Map::new();
    let mut failures = Vec::new();
    let workspace = project;
    let project = project.to_str().expect("validated UTF-8 project");
    let skills = skills.then(|| {
        client
            .call("skills/list", json!({"cwds":[project],"forceReload":true}))
            .and_then(|result| count_skills(&result, project))
    });
    let mcp = mcp.then(|| {
        paginated(
            client,
            "mcpServerStatus/list",
            json!({"detail":"toolsAndAuthOnly"}),
            mcp::entry,
        )
        .map(Value::Array)
    });
    let delegation = thread.map(|id| {
        paginated(
            client,
            "thread/list",
            json!({
                "parentThreadId": id, "sourceKinds": ["subAgentThreadSpawn"],
            }),
            |thread| delegations::entry(thread, id),
        )
        .map(|mut threads| {
            delegations::probe(&mut threads, client);
            delegations::record_usage(&mut threads, workspace, id);
            delegations::count(threads, id)
        })
    });
    for (name, result) in [
        ("skills", skills),
        ("mcp", mcp),
        ("delegations", delegation),
    ] {
        match result {
            Some(Ok(value)) => {
                sections.insert(name.into(), value);
            }
            Some(Err(error)) => failures.push(format!("{name}: {error}")),
            None => {}
        }
    }
    (Value::Object(sections), failures)
}

fn paginated<T>(
    client: &mut Client,
    method: &str,
    mut params: Value,
    mut project: impl FnMut(Value) -> Option<T>,
) -> Result<Vec<T>, &'static str> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    params["limit"] = json!(100);
    for _ in 0..32 {
        let mut result = client.call(method, params.clone())?;
        let Some(Value::Array(page)) = result.get_mut("data").map(Value::take) else {
            return Err("invalid app-server response");
        };
        items.extend(page.into_iter().filter_map(&mut project));
        match &result["nextCursor"] {
            Value::Null => return Ok(items),
            Value::String(cursor) if seen.insert(cursor.clone()) => {
                params["cursor"] = json!(cursor);
            }
            _ => return Err("invalid app-server pagination"),
        }
    }
    Err("app-server pagination limit exceeded")
}

fn count_skills(response: &Value, project: &str) -> Result<Value, &'static str> {
    let skills = response["data"]
        .as_array()
        .and_then(|cwd| {
            cwd.iter()
                .find(|entry| entry["cwd"].as_str() == Some(project))
        })
        .and_then(|entry| entry["skills"].as_array())
        .ok_or("invalid skill inventory for the requested project")?;
    let mut counts = [0; 5];
    for skill in skills
        .iter()
        .filter(|skill| skill["enabled"].as_bool() == Some(true))
    {
        let scope = if skill["pluginId"].as_str().is_some_and(|id| !id.is_empty()) {
            2
        } else {
            match skill["scope"].as_str() {
                Some("user") => 0,
                Some("repo") => 1,
                Some("system") => 3,
                Some("admin") => 4,
                _ => continue,
            }
        };
        counts[scope] += 1;
    }
    let [user, repo, plugin, system, admin] = counts;
    Ok(json!({"user":user,"repo":repo,"plugin":plugin,"system":system,"admin":admin}))
}

fn cache_path(config: &config::Config) -> &str {
    config.values["inventory_path"]
        .as_str()
        .filter(|name| !name.is_empty())
        .unwrap_or(CACHE)
}

fn cache_document(project: &Path, config: &config::Config) -> Option<Value> {
    let root = project.canonicalize().ok()?;
    let path = root.join(cache_path(config)).canonicalize().ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    read_snapshot(&path)
}

fn read_snapshot(path: &Path) -> Option<Value> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(CACHE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > CACHE_LIMIT {
        return None;
    }
    let cache: Value = serde_json::from_slice(&bytes).ok()?;
    (cache["version"].as_u64() == Some(1) && cache["sections"].is_object()).then_some(cache)
}

#[cfg(test)]
fn cached(project: &Path, config: &config::Config, now: i64) -> Option<Value> {
    auto::cached_sections(&cache_document(project, config)?, &Value::Null, now, None)
}

pub fn sections(
    project: &Path,
    thread_id: Option<&str>,
    cfg: &config::Config,
) -> Vec<(&'static str, Value)> {
    if !SECTIONS.iter().any(|section| cfg.enabled(section)) {
        return Vec::new();
    }
    let Some(cache) = auto::snapshot(project, thread_id, cfg) else {
        return Vec::new();
    };
    SECTIONS
        .iter()
        .filter(|section| cfg.enabled(section))
        .filter_map(|&section| {
            let value = match section {
                "skills" => skill_section(cache.get(section)?),
                "mcp" => mcp::section(cache.get(section)?),
                "delegations" => delegations::section(cache.get(section)?, thread_id?),
                _ => None,
            }?;
            Some((section, value))
        })
        .collect()
}

fn group(children: Vec<Value>) -> Value {
    json!({"type":"row", "props":{"gap":1,"wrap":"nowrap"}, "children": children})
}

fn skill_section(value: &Value) -> Option<Value> {
    let mut children = vec!["skills:".into()];
    for (scope, marker) in SKILL_SCOPES {
        let n = value[scope].as_u64()?;
        if n > 0 {
            children.push(provider::colored(format!("{marker}{n}"), "cyan", false));
        }
    }
    if children.len() == 1 {
        children.push(provider::colored("0", "status-metadata", false));
    }
    Some(group(children))
}

fn plain_inventory(value: &Value) -> String {
    use std::fmt::Write as _;

    let mut output = String::new();
    if let Some(skills) = value["skills"].as_object() {
        let labels = SKILL_SCOPES
            .iter()
            .map(|(scope, marker)| format!("{marker}{}", skills[*scope]))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(output, "Skills: {labels}");
    }
    output.push_str(&mcp::plain(&value["mcp"]));
    output.push_str(&delegations::plain(&value["delegations"]));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_opt_in_and_opt_out_are_mutually_exclusive() {
        assert!(matches!(
            Args::try_parse_from(["inventory", "--auto", "--no-auto"]),
            Err(error) if error.kind() == ErrorKind::ArgumentConflict
        ));
    }

    #[test]
    fn plain_inventory_formats_skill_counts_catalogs_and_delegations() {
        let data = json!({
            "skills":{"user":1,"repo":2,"plugin":3,"system":4,"admin":0},
            "mcp":[{"name":"demo","status":"unknown","tools":1,"toolError":false}],
            "delegations":{"threadId":"parent","active":0,"error":0,"idle":0,"notLoaded":2,"unknown":0}
        });
        assert_eq!(
            plain_inventory(&data),
            "Skills: G1 L2 +3 S4 A0\nMCP: 1 catalog · 1 tool\n  demo: unknown; 1 tool\nDelegations: 2 unloaded\n"
        );
    }

    fn config(values: Value) -> config::Config {
        config::Config {
            values,
            layers: Vec::new(),
        }
    }

    #[test]
    fn cache_requires_freshness_and_the_exact_parent() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let now = Utc::now().timestamp();
        let cfg = config(json!({"sections":{"mcp":false}}));
        let cache = json!({
            "version":1,"refreshedAt":now,
            "sections":{
                "skills":{"user":1,"repo":2,"plugin":0,"system":0,"admin":0},
                "mcp":[{"name":"app","status":"connected"}],
                "delegations":{"threadId":"parent","active":0,"error":0,"idle":0,"notLoaded":2,"unknown":0}
            }
        });
        write_cache(&root, &cache).unwrap();
        assert!(cached(&root, &cfg, now - 1).is_none());
        assert!(cached(&root, &cfg, now + FRESH_SECS + 1).is_none());
        assert_eq!(sections(&root, Some("different"), &cfg).len(), 1);
        let rendered = sections(&root, Some("parent"), &cfg);
        assert_eq!(rendered.len(), 2);
        assert_eq!(rendered[1].1["children"][1]["children"][0], "◌2");
    }

    #[cfg(unix)]
    #[test]
    fn cache_write_is_private_and_configured_reads_stay_in_project() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        fs::create_dir(root.join(".codex")).unwrap();
        let path = root.join(CACHE);
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let value = json!({"version":1,"refreshedAt":42,"sections":{"mcp":[]}});
        fs::write(outside.path(), value.to_string()).unwrap();
        symlink(outside.path(), root.join("outside.json")).unwrap();
        write_cache(&root, &value).unwrap();
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(cached(&root, &config(json!({"inventory_path":"outside.json"})), 42).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn fake_server_checks_handshake_paging_and_metadata_projection() {
        use std::process::Command;
        use std::time::Duration;

        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let script = r#"
            while IFS= read -r request; do
                printf '%s\n' "$request" >> requests.jsonl
                case "$request" in
                    *'"method":"initialize"'*) echo '{"id":1,"result":{}}' ;;
                    *'"method":"initialized"'*) echo '{"method":"ignored"}' ;;
                    *'"method":"skills/list"'*) printf '{"id":2,"result":{"data":[{"cwd":"%s","skills":[{"scope":"repo","enabled":true},{"scope":"repo","enabled":true,"pluginId":"test"},{"scope":"user","enabled":false}]}]}}\n' "$PWD" ;;
                    *'"cursor":"next"'*) echo '{"id":4,"result":{"data":[{"name":"telltales-statusline","runtimeStatus":"connected"},{"name":"broken","runtimeStatus":"failed","toolsError":"private message"}]}}' ;;
                    *'"method":"mcpServerStatus/list"'*) echo '{"id":3,"result":{"nextCursor":"next","data":[{"name":"demo","httpUrl":"https://secret.invalid","tools":{"example":{"description":"private"}}}]}}' ;;
                    *'"method":"thread/list"'*) echo '{"id":5,"result":{"data":[{"id":"child","parentThreadId":"parent","model":"gpt-6.2-sol","status":{"type":"notLoaded"},"preview":"private thread content"},{"id":"other","parentThreadId":"other-parent","status":{"type":"active"}}]}}' ;;
                    *'"method":"thread/turns/list"'*) echo '{"id":6,"result":{"data":[{"id":"turn","status":"completed","completedAt":123,"items":[]}]}}' ;;
                    *) exit 1 ;;
                esac
            done
        "#;
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        let mut client = Client::start(&mut command, &root, Duration::from_secs(3)).unwrap();
        let (result, failures) = refresh(&mut client, &root, Some("parent"));
        drop(client);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(result["skills"]["repo"], 1);
        assert_eq!(result["skills"]["plugin"], 1);
        assert_eq!(
            result["mcp"][0],
            json!({"name":"demo","status":"unknown","tools":1,"toolError":false})
        );
        assert_eq!(result["mcp"][1]["status"], "failed");
        assert_eq!(result["mcp"].as_array().unwrap().len(), 2);
        assert_eq!(result["delegations"]["activity"]["completed"], 1);
        assert_eq!(result["delegations"]["models"]["Sol"], 1);
        assert_eq!(result["delegations"]["active"], 0);
        assert!(!result.to_string().contains("private"));
        assert!(!result.to_string().contains("secret"));
        let requests: Vec<Value> = fs::read_to_string(root.join("requests.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            requests[0]["params"]["capabilities"]["experimentalApi"],
            true
        );
        assert_eq!(requests[1]["method"], "initialized");
        assert_eq!(requests[3]["params"]["detail"], "toolsAndAuthOnly");
        assert_eq!(requests[4]["params"]["cursor"], "next");
        assert_eq!(requests[5]["params"]["parentThreadId"], "parent");
        assert_eq!(requests[6]["params"]["threadId"], "child");
        assert_eq!(requests[6]["params"]["itemsView"], "notLoaded");
        assert_eq!(
            requests[5]["params"]["sourceKinds"],
            json!(["subAgentThreadSpawn"])
        );
    }

    #[cfg(unix)]
    #[test]
    fn unresponsive_server_has_a_deadline() {
        use std::process::Command;
        use std::time::{Duration, Instant};

        let root = tempfile::tempdir().unwrap();
        let mut command = Command::new("sh");
        command.args(["-c", "while :; do :; done"]);
        let start = Instant::now();
        assert!(Client::start(&mut command, root.path(), Duration::from_millis(40)).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
