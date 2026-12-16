//! Opt-in refresh for the long-lived Codex footer provider.
use super::state::{Mode, ProjectState};
use super::transport::{CHILD_ENV, Client};
use super::{
    CACHE, FRESH_SECS, cache_document, cache_path, refresh_selected, valid_thread, write_cache,
    write_snapshot,
};
use crate::config::Config;
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const REFRESH_SECS: i64 = 180;
const RETRY_SECS: i64 = 30;
const DELEGATION_REFRESH_SECS: i64 = 30;
const ACTIVE_DELEGATION_REFRESH_SECS: i64 = 5;
const MAX_THREADS: usize = 16;
const MAX_WORKERS: usize = 4;
pub(crate) const WORKER_ARG: &str = "--telltales-inventory-worker";

static WORKERS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

#[cfg(target_os = "linux")]
pub(crate) fn workers_running() -> bool {
    let Ok(mut workers) = WORKERS.lock() else {
        return true;
    };
    workers.retain(|job| !job.is_finished());
    !workers.is_empty()
}

pub(super) fn write_manual(project: &Path, cache: &Value) -> Result<(), String> {
    if let Some(state) = ProjectState::open(project).filter(ProjectState::explicit_local) {
        let lock = state.lock_file().map_err(|err| err.to_string())?;
        lock.lock().map_err(|err| err.to_string())?;
        let config = Config {
            values: Value::Null,
            layers: Vec::new(),
        };
        let existing = cache_document(project, &config).unwrap_or_default();
        let now = Utc::now().timestamp();
        let when = cache["refreshedAt"].as_i64().unwrap_or(now);
        return write_cache(
            project,
            &merge(&existing, cache["sections"].clone(), when, now),
        );
    }
    write_cache(project, cache)
}

struct Demand<'a> {
    skills: bool,
    mcp: bool,
    thread: Option<&'a str>,
}

impl Demand<'_> {
    fn from_config<'a>(cfg: &Config, thread: Option<&'a str>) -> Demand<'a> {
        Demand {
            skills: cfg.enabled("skills"),
            mcp: cfg.enabled("mcp"),
            thread: thread.filter(|id| cfg.enabled("delegations") && valid_thread(id)),
        }
    }

    fn pending(&self, cache: &Value, now: i64) -> Self {
        Self {
            skills: self.skills && entry(cache, "skills", None, now, REFRESH_SECS).is_none(),
            mcp: self.mcp && entry(cache, "mcp", None, now, REFRESH_SECS).is_none(),
            thread: self.thread.filter(|id| {
                entry(cache, "delegations", Some(id), now, DELEGATION_REFRESH_SECS).is_none_or(
                    |(when, entry)| {
                        let activity = entry.get("activity").unwrap_or(entry);
                        activity["active"].as_u64().unwrap_or(0) > 0
                            && !recent(when, now, ACTIVE_DELEGATION_REFRESH_SECS)
                    },
                )
            }),
        }
    }

    fn empty(&self) -> bool {
        !self.skills && !self.mcp && self.thread.is_none()
    }
}

pub(super) fn snapshot(project: &Path, thread: Option<&str>, cfg: &Config) -> Option<Value> {
    let now = Utc::now().timestamp();
    let local = cache_document(project, cfg).unwrap_or_default();
    let mut global = Value::Null;
    if cache_path(cfg) == CACHE
        && std::env::var_os(CHILD_ENV).is_none()
        && let Ok(project) = project.canonicalize()
        && project.to_str().is_some()
        && let Some(state) = ProjectState::open(&project)
        && let Some(mode) = state.mode(&project)
    {
        if mode == Mode::Global {
            global = state.read_cache().unwrap_or_default();
        }
        let source = if mode == Mode::Global {
            &global
        } else {
            &local
        };
        let demand = Demand::from_config(cfg, thread).pending(source, now);
        if !demand.empty() {
            schedule(&project, &state, demand.thread);
        }
    }
    cached_sections(&local, &global, now, thread)
}

fn schedule(project: &Path, state: &ProjectState, thread: Option<&str>) {
    let Ok(mut workers) = WORKERS.try_lock() else {
        return;
    };
    workers.retain(|job| !job.is_finished());
    if workers.len() >= MAX_WORKERS {
        return;
    }
    if let Some(child) = start_worker(project, state, thread) {
        // Codex may close stdio immediately after reading one footer. The
        // one-shot worker can finish independently of that provider's lifetime.
        if let Ok(job) = thread::Builder::new()
            .name("inventory-reap".into())
            .spawn(move || {
                let mut child = child;
                let _ = child.wait();
            })
        {
            workers.push(job);
        }
    }
}

fn start_worker(
    project: &Path,
    state: &ProjectState,
    thread: Option<&str>,
) -> Option<std::process::Child> {
    #[cfg(target_os = "linux")]
    let exe = Path::new("/proc/self/exe")
        .is_file()
        .then(|| "/proc/self/exe".into())
        .or_else(|| std::env::current_exe().ok())?;
    #[cfg(not(target_os = "linux"))]
    let exe = std::env::current_exe().ok()?;
    let mut lock = state.lock_file().ok()?;
    lock.try_lock().ok()?;
    let token = reserve(&mut lock, Utc::now().timestamp_millis())?;
    drop(lock);
    let mut command = Command::new(exe);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .arg(WORKER_ARG)
        .arg(project)
        .arg(token)
        .args(thread)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

pub(crate) fn run(args: &[OsString]) {
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let [project, token, trailing @ ..] = args else {
        return;
    };
    let Some(project) = Path::new(project)
        .canonicalize()
        .ok()
        .filter(|path| path.as_os_str() == project && path.is_dir() && path.to_str().is_some())
    else {
        return;
    };
    let Some(token) = token.to_str() else { return };
    let thread = match trailing {
        [] => None,
        [id] => {
            let Some(id) = id.to_str().filter(|id| valid_thread(id)) else {
                return;
            };
            Some(id)
        }
        _ => return,
    };
    let Some(state) = ProjectState::open(&project) else {
        return;
    };
    refresh_project(&project, &state, thread, token);
}

fn refresh_project(project: &Path, state: &ProjectState, thread: Option<&str>, token: &str) {
    let Some(mode) = state.mode(project) else {
        return;
    };
    let Ok(mut lock) = state.lock_file() else {
        return;
    };
    if !claim(&mut lock, token) {
        return;
    }
    let config = crate::config::load(Some(project), true);
    if cache_path(&config) != CACHE {
        return;
    }
    let read = || {
        match mode {
            Mode::Local => cache_document(project, &config),
            Mode::Global => state.read_cache(),
        }
        .unwrap_or_default()
    };
    let cache = read();
    let now = Utc::now().timestamp();
    let demand = Demand::from_config(&config, thread);
    let pending = demand.pending(&cache, now);
    if pending.empty() {
        let _ = lock.set_len(0);
        return;
    }
    if state.mode(project) != Some(mode) {
        let _ = lock.set_len(0);
        return;
    }
    let local_delegations = pending
        .thread
        .and_then(|id| super::delegations::local_summary(project, id));
    let fallback_thread = pending.thread.filter(|_| local_delegations.is_none());
    let (mut updated, failures) = if pending.skills || pending.mcp || fallback_thread.is_some() {
        match Client::connect_auto(project) {
            Ok(mut client) => refresh_selected(
                &mut client,
                project,
                fallback_thread,
                pending.skills,
                pending.mcp,
            ),
            Err(error) => (Value::Object(Map::new()), vec![error]),
        }
    } else {
        (Value::Object(Map::new()), Vec::new())
    };
    if let Some(delegations) = local_delegations {
        updated["delegations"] = delegations;
    }
    if state.mode(project) != Some(mode) {
        let _ = lock.set_len(0);
        return;
    }
    if updated.as_object().is_none_or(Map::is_empty) {
        return;
    }
    let existing = read();
    let now = Utc::now().timestamp();
    let cache = merge(&existing, updated, now, now);
    let written = match mode {
        Mode::Local => write_cache(project, &cache),
        Mode::Global => write_snapshot(&state.cache(), &cache),
    };
    if written.is_ok() && failures.is_empty() {
        let _ = lock.set_len(0);
    }
}

fn lock_token(lock: &mut File) -> io::Result<String> {
    let mut previous = String::new();
    lock.rewind()?;
    lock.take(64).read_to_string(&mut previous)?;
    Ok(previous)
}

fn fresh_token(token: &str, now: i64) -> bool {
    token
        .split_once(':')
        .and_then(|(time, _)| time.parse::<i64>().ok())
        .is_some_and(|time| recent(time, now, RETRY_SECS * 1000))
}

fn reserve(lock: &mut File, now: i64) -> Option<String> {
    if lock_token(lock).is_ok_and(|token| fresh_token(&token, now)) {
        return None;
    }
    let token = format!("{now}:{}", std::process::id());
    lock.rewind()
        .and_then(|()| lock.set_len(0))
        .and_then(|()| lock.write_all(token.as_bytes()))
        .ok()?;
    Some(token)
}

fn claim(lock: &mut File, token: &str) -> bool {
    if !fresh_token(token, Utc::now().timestamp_millis()) {
        return false;
    }
    // Another provider can briefly take the lock to inspect this reservation
    // between the spawning provider recording it and the worker starting.
    for _ in 0..10 {
        match lock.try_lock() {
            Ok(()) => return lock_token(lock).is_ok_and(|current| current == token),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(25)),
            Err(TryLockError::Error(_)) => return false,
        }
    }
    false
}

fn recent(when: i64, now: i64, lifetime: i64) -> bool {
    now.checked_sub(when)
        .is_some_and(|age| (0..lifetime).contains(&age))
}

fn entry<'a>(
    cache: &'a Value,
    name: &str,
    thread: Option<&str>,
    now: i64,
    lifetime: i64,
) -> Option<(i64, &'a Value)> {
    if name == "delegations" {
        let id = thread.filter(|id| valid_thread(id))?;
        let per_thread = &cache["threadDelegations"][id];
        if let Some(when) = per_thread["refreshedAt"].as_i64()
            && per_thread["value"]["threadId"].as_str() == Some(id)
            && recent(when, now, lifetime)
        {
            return Some((when, &per_thread["value"]));
        }
    }
    let value = cache["sections"].get(name)?;
    if (name == "mcp" && !value.is_array())
        || (name == "skills" && !value.is_object())
        || (name == "delegations" && value["threadId"].as_str() != thread)
    {
        return None;
    }
    let when = cache["sectionRefreshedAt"]
        .get(name)
        .unwrap_or(&cache["refreshedAt"])
        .as_i64()?;
    recent(when, now, lifetime).then_some((when, value))
}

pub(super) fn cached_sections(
    local: &Value,
    global: &Value,
    now: i64,
    thread: Option<&str>,
) -> Option<Value> {
    let values: Map<_, _> = super::SECTIONS
        .into_iter()
        .filter_map(|name| {
            let manual = entry(local, name, thread, now, FRESH_SECS + 1);
            entry(global, name, thread, now, FRESH_SECS + 1)
                .filter(|(when, _)| manual.is_none_or(|(local_when, _)| *when > local_when))
                .or(manual)
                .map(|(_, value)| (name.into(), value.clone()))
        })
        .collect();
    (!values.is_empty()).then_some(Value::Object(values))
}

fn merge(existing: &Value, mut updated: Value, observed_at: i64, now: i64) -> Value {
    let mut sections = Map::new();
    let mut timestamps = Map::new();
    for name in ["skills", "mcp"] {
        let old = entry(existing, name, None, now, FRESH_SECS + 1);
        let found = updated
            .as_object_mut()
            .and_then(|entries| entries.shift_remove(name))
            .filter(|_| old.is_none_or(|(when, _)| observed_at >= when))
            .map(|value| (observed_at, value))
            .or_else(|| old.map(|(time, value)| (time, value.clone())));
        if let Some((time, value)) = found {
            sections.insert(name.into(), value);
            timestamps.insert(name.into(), time.into());
        }
    }
    let mut threads: Vec<_> = existing["threadDelegations"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, _)| id.as_str())
        .chain(existing["sections"]["delegations"]["threadId"].as_str())
        .filter_map(|id| entry(existing, "delegations", Some(id), now, FRESH_SECS + 1))
        .collect();
    if updated["delegations"]["threadId"]
        .as_str()
        .is_some_and(valid_thread)
    {
        threads.insert(0, (observed_at, &updated["delegations"]));
    }
    threads.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    let mut per_thread = Map::new();
    for (when, value) in threads {
        let id = value["threadId"].as_str().unwrap();
        if per_thread.len() >= MAX_THREADS {
            break;
        }
        if !per_thread.contains_key(id) {
            if per_thread.is_empty() {
                sections.insert("delegations".into(), value.clone());
                timestamps.insert("delegations".into(), when.into());
            }
            per_thread.insert(id.into(), json!({"refreshedAt":when,"value":value}));
        }
    }
    json!({"version":1,"refreshedAt":now,"sections":sections,"sectionRefreshedAt":timestamps,"threadDelegations":per_thread})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permits_one_writer_and_backs_off_after_failure() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut attempt = file.reopen().unwrap();
        let mut worker = file.reopen().unwrap();
        attempt.try_lock().unwrap();
        assert!(worker.try_lock().is_err());
        let now = Utc::now().timestamp_millis();
        let token = reserve(&mut attempt, now).unwrap();
        drop(attempt);
        assert!(!claim(&mut worker, "forged"));
        assert!(claim(&mut worker, &token));
        assert!(reserve(&mut worker, now + 29_999).is_none());
        assert!(reserve(&mut worker, now + 30_000).is_some());
        worker.set_len(0).unwrap();
        assert!(reserve(&mut worker, now + 30_001).is_some());
    }

    #[test]
    fn successful_sections_keep_their_own_times_and_parent() {
        let first = json!({"version":1,"refreshedAt":800,"sections":{
            "skills":{"repo":1}, "mcp":[], "delegations":{"threadId":"first","active":1}
        }});
        let second = merge(
            &first,
            json!({"delegations":{"threadId":"second","active":2}}),
            1000,
            1000,
        );
        let demand = Demand {
            skills: true,
            mcp: true,
            thread: Some("second"),
        };
        let pending = demand.pending(&second, 1000 + ACTIVE_DELEGATION_REFRESH_SECS - 1);
        assert!(pending.skills && pending.mcp && pending.thread.is_none());
        assert_eq!(
            demand
                .pending(&second, 1000 + ACTIVE_DELEGATION_REFRESH_SECS)
                .thread,
            Some("second")
        );
        assert_eq!(
            cached_sections(&second, &Value::Null, 1000, Some("first")).unwrap()["delegations"]["active"],
            1
        );
        assert_eq!(
            cached_sections(&second, &Value::Null, 1000, Some("second")).unwrap()["delegations"]["active"],
            2
        );
        assert!(
            cached_sections(&second, &Value::Null, 1000, Some("wrong")).unwrap()["delegations"]
                .is_null()
        );
        let after_expiry = cached_sections(&second, &Value::Null, 1101, Some("second")).unwrap();
        assert!(after_expiry["mcp"].is_null());
        assert!(after_expiry["skills"].is_null());
        assert_eq!(after_expiry["delegations"]["active"], 2);
    }

    #[test]
    fn malformed_and_future_snapshots_are_due() {
        let demand = Demand {
            skills: true,
            mcp: true,
            thread: Some("parent"),
        };
        let corrupt = json!({"refreshedAt":1000,"sections":{
            "skills":false,"mcp":"broken","delegations":{"threadId":"other"}
        }});
        let pending = demand.pending(&corrupt, 1000);
        assert!(pending.skills && pending.mcp && pending.thread == Some("parent"));
        assert!(cached_sections(&corrupt, &Value::Null, 1000, Some("parent")).is_none());
        let future = json!({"refreshedAt":1001,"sections":{"mcp":[]}});
        assert!(cached_sections(&future, &Value::Null, 1000, None).is_none());
        assert!(demand.pending(&future, 1000).mcp);
    }
}
