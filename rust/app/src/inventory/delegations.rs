use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use serde_json::{Value, json};

use super::{group, state, transport::Client};
use crate::provider;

const STATES: [(&str, &str, &str, &str); 8] = [
    ("active", "active", "●", "yellow"),
    ("error", "error", "!", "red"),
    ("idle", "idle", "○", "cyan"),
    ("notLoaded", "unloaded", "◌", "status-metadata"),
    ("unknown", "unknown", "?", "status-metadata"),
    ("completed", "completed", "✓", "green"),
    ("failed", "failed", "✗", "red"),
    ("interrupted", "interrupted", "⊘", "magenta"),
];
const MAX_MODELS: usize = 3;
const MAX_MODEL_LEN: usize = 48;
const MAX_FOOTER_MODEL_LEN: usize = 10;
const MAX_TURN_PROBES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Active,
    Error,
    Idle,
    NotLoaded,
    Unknown,
    Completed,
    Failed,
    Interrupted,
}

pub(super) struct Entry {
    id: String,
    model: Option<String>,
    status: State,
    latest_turn: Option<State>,
    recorded_tokens: Option<u64>,
    updated_at: i64,
}

pub(super) fn entry(thread: Value, parent: &str) -> Option<Entry> {
    let id = thread["id"].as_str()?;
    if thread["parentThreadId"].as_str() != Some(parent) || id == parent || id.is_empty() {
        return None;
    }
    let status = match thread["status"]["type"].as_str() {
        Some("active") => State::Active,
        Some("systemError") => State::Error,
        Some("idle") => State::Idle,
        Some("notLoaded") => State::NotLoaded,
        _ => State::Unknown,
    };
    Some(Entry {
        id: id.to_owned(),
        model: thread["model"]
            .as_str()
            .and_then(model_label)
            .map(str::to_owned),
        status,
        latest_turn: None,
        recorded_tokens: None,
        updated_at: thread["updatedAt"].as_i64().unwrap_or_default(),
    })
}

pub(super) fn probe(threads: &mut [Entry], client: &mut Client) {
    threads.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
    let mut seen = HashSet::new();
    for thread in threads
        .iter_mut()
        .filter(|thread| {
            seen.insert(thread.id.clone())
                && matches!(
                    thread.status,
                    State::NotLoaded | State::Idle | State::Unknown
                )
        })
        .take(MAX_TURN_PROBES)
    {
        if let Ok(page) = client.call(
            "thread/turns/list",
            json!({
                "threadId": thread.id,
                "limit": 1,
                "sortDirection": "desc",
                "itemsView": "notLoaded",
            }),
        ) {
            thread.latest_turn = latest_turn(&page);
        }
    }
}

fn profile(project: &Path) -> Option<PathBuf> {
    let home = state::codex_home().ok()?;
    if !home.is_absolute() {
        return None;
    }
    let resolved = home.canonicalize().ok()?;
    if resolved.starts_with(project) {
        return None;
    }
    // Windows canonicalization may add a verbatim prefix that SQLite's file URI rejects.
    #[cfg(windows)]
    let resolved = home;
    Some(resolved)
}

fn read_direct_children(connection: &Connection, parent: &str) -> rusqlite::Result<Vec<Entry>> {
    let mut query = connection.prepare(
        "SELECT child.id, child.model, child.tokens_used, child.history_mode
         FROM thread_spawn_edges AS edge
         JOIN threads AS child ON child.id = edge.child_thread_id
         WHERE edge.parent_thread_id = ?1 AND child.archived = 0
         LIMIT ?2",
    )?;
    const MAX_CHILDREN: usize = 3200;
    let children = query
        .query_map((parent, MAX_CHILDREN as i64 + 1), |row| {
            let id: String = row.get(0)?;
            let model: Option<String> = row.get(1)?;
            let tokens: i64 = row.get(2)?;
            let history_mode: String = row.get(3)?;
            let model = model.as_deref().and_then(model_label).map(str::to_owned);
            Ok((
                history_mode,
                Entry {
                    id,
                    recorded_tokens: (tokens > 0 && model.is_some()).then_some(tokens as u64),
                    model,
                    status: State::Unknown,
                    latest_turn: None,
                    updated_at: 0,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if children.len() > MAX_CHILDREN
        || children.iter().any(|(mode, child)| {
            mode != "paginated" || child.id == parent || !super::valid_thread(&child.id)
        })
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if children.is_empty() {
        connection.query_row(
            "SELECT 1 FROM threads WHERE id = ?1 AND history_mode = 'paginated'",
            [parent],
            |_| Ok(()),
        )?;
    }
    Ok(children.into_iter().map(|(_, child)| child).collect())
}

#[cfg(unix)]
fn writer_active(home: &Path, id: &str) -> bool {
    use std::fs::{File, TryLockError};
    let path = home.join("thread-writer-locks").join(format!("{id}.lock"));
    let Ok(metadata) = path.symlink_metadata() else {
        return false;
    };
    if !metadata.is_file() || !state::owned_file(&metadata) {
        return false;
    }
    File::open(path)
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

#[cfg(not(unix))]
fn writer_active(_: &Path, _: &str) -> bool {
    false
}

fn recorded_activity(
    connection: &Connection,
    home: &Path,
    threads: &[Entry],
) -> rusqlite::Result<Vec<Option<State>>> {
    use rusqlite::OptionalExtension;
    let mut statement = connection.prepare(
        "SELECT status, completed_at
         FROM thread_turns
         WHERE thread_id = ?1
         ORDER BY rollout_ordinal DESC
         LIMIT 1",
    )?;
    threads
        .iter()
        .map(|thread| {
            let row = statement
                .query_row([&thread.id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
                })
                .optional()?;
            Ok(row.map(|(status, completed_at)| match status.as_str() {
                "inProgress" if writer_active(home, &thread.id) => State::Active,
                "inProgress" => State::Unknown,
                status => turn_state(status, completed_at.is_some()),
            }))
        })
        .collect()
}

pub(super) fn local_summary(project: &Path, parent: &str) -> Option<Value> {
    // Older or alternate profiles can still use the app-server projection.
    if !cfg!(unix) {
        return None;
    }
    let home = profile(project)?;
    let mut threads = crate::storage::read_codex_db(&home.join("state_5.sqlite"), |connection| {
        read_direct_children(connection, parent)
    })?;
    if threads.is_empty() {
        return Some(count(threads, parent));
    }
    let activities =
        crate::storage::read_codex_db(&home.join("thread_history_1.sqlite"), |connection| {
            recorded_activity(connection, &home, &threads)
        })?;
    for (thread, activity) in threads.iter_mut().zip(activities) {
        thread.latest_turn = activity;
    }
    Some(count(threads, parent))
}

pub(super) fn record_usage(threads: &mut [Entry], project: &Path, parent: &str) {
    let Some(home) = profile(project).filter(|_| !threads.is_empty()) else {
        return;
    };
    if let Some(usage) = crate::storage::read_codex_db(&home.join("state_5.sqlite"), |connection| {
        recorded_usage(threads, connection, parent)
    }) {
        for (thread, entry) in threads.iter_mut().zip(usage) {
            if let Some((model, tokens)) = entry {
                thread.model = Some(model);
                thread.recorded_tokens = Some(tokens);
            }
        }
    }
}

fn recorded_usage(
    threads: &[Entry],
    connection: &Connection,
    parent: &str,
) -> rusqlite::Result<Vec<Option<(String, u64)>>> {
    use rusqlite::OptionalExtension;
    let mut query = connection.prepare(
        "SELECT child.model, child.tokens_used
         FROM thread_spawn_edges AS edge
         JOIN threads AS child ON child.id = edge.child_thread_id
         WHERE edge.child_thread_id = ?1 AND edge.parent_thread_id = ?2",
    )?;
    threads
        .iter()
        .map(|thread| {
            let row = query
                .query_row((&thread.id, parent), |row| {
                    Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?))
                })
                .optional()?;
            Ok(row.and_then(|(model, tokens)| {
                let model = model.as_deref().and_then(model_label)?;
                (tokens > 0 && thread.model.as_deref().is_none_or(|known| known == model))
                    .then(|| (model.to_owned(), tokens as u64))
            }))
        })
        .collect()
}

fn latest_turn(page: &Value) -> Option<State> {
    let turn = page["data"].get(0)?;
    let status = turn["status"].as_str()?;
    if status == "inProgress" {
        return Some(State::Active);
    }
    Some(turn_state(status, turn["completedAt"].as_i64().is_some()))
}

fn turn_state(status: &str, completed: bool) -> State {
    // A separate app-server can reconstruct a running turn as interrupted.
    // Prefer a recorded terminal timestamp before displaying an outcome.
    if !completed {
        return State::Unknown;
    }
    match status {
        "completed" => State::Completed,
        "failed" => State::Failed,
        "interrupted" => State::Interrupted,
        _ => State::Unknown,
    }
}

pub(super) fn count(threads: Vec<Entry>, parent: &str) -> Value {
    let mut seen = HashSet::new();
    let mut models = BTreeMap::new();
    let mut other_models = 0;
    let mut usage = HashMap::<String, (u64, u64)>::new();
    let mut statuses = [0; State::Completed as usize];
    let mut activity = [0; STATES.len()];
    let mut has_latest_turn = false;
    for thread in threads {
        if !seen.insert(thread.id) {
            continue;
        }
        match thread.model {
            Some(model) => {
                if let Some(tokens) = thread.recorded_tokens {
                    let (total, measured) = usage.entry(model.clone()).or_default();
                    *total = total.saturating_add(tokens);
                    *measured += 1;
                }
                *models.entry(model).or_insert(0) += 1;
            }
            None => other_models += 1,
        }
        statuses[thread.status as usize] += 1;
        activity[thread.latest_turn.unwrap_or(thread.status) as usize] += 1;
        has_latest_turn |= thread.latest_turn.is_some();
    }
    let mut models: Vec<_> = models.into_iter().collect();
    models.sort_by(|(a_label, a_count), (b_label, b_count)| {
        b_count.cmp(a_count).then_with(|| a_label.cmp(b_label))
    });
    other_models += models
        .iter()
        .skip(MAX_MODELS)
        .map(|(_, count)| count)
        .sum::<u64>();
    models.truncate(MAX_MODELS);
    let usage: BTreeMap<_, _> = models
        .iter()
        .filter_map(|(label, count)| {
            let (tokens, measured) = usage.get(label)?;
            (measured == count).then(|| (label.clone(), *tokens))
        })
        .collect();
    let mut summary = json!({
        "threadId": parent,
        "models": models.into_iter().collect::<BTreeMap<_, _>>(),
        "otherModels": other_models,
    });
    if !usage.is_empty() {
        summary["recordedTokens"] = json!(usage);
    }
    for ((key, ..), count) in STATES.into_iter().zip(statuses) {
        summary[key] = json!(count);
    }
    if has_latest_turn {
        let mut summary_activity = json!({});
        for ((key, ..), count) in STATES.into_iter().zip(activity) {
            summary_activity[key] = json!(count);
        }
        summary["activity"] = summary_activity;
    }
    summary
}

fn model_label(slug: &str) -> Option<&str> {
    if slug.is_empty()
        || slug.len() > MAX_MODEL_LEN
        || !slug.as_bytes()[0].is_ascii_alphanumeric()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    {
        return None;
    }
    Some(match slug {
        "gpt-6.2-sol" => "Sol",
        "gpt-6-luna" => "Luna",
        "gpt-6.3-astra" => "Astra",
        _ => slug,
    })
}

fn status_parts(value: &Value, compact: bool) -> Option<Vec<(String, &'static str)>> {
    let mut parts = Vec::new();
    let activity = value.get("activity").unwrap_or(value);
    for (index, (key, label, marker, color)) in STATES.into_iter().enumerate() {
        let count = if index < State::Completed as usize {
            activity[key].as_u64()?
        } else {
            activity[key].as_u64().unwrap_or_default()
        };
        if count > 0 {
            let text = if compact {
                format!("{marker}{count}")
            } else {
                format!("{count} {label}")
            };
            parts.push((text, color));
        }
    }
    Some(parts)
}

fn model_parts(value: &Value, compact: bool) -> Vec<String> {
    let mut models: Vec<_> = value["models"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(slug, count)| {
            Some((
                model_label(slug)?,
                count.as_u64().filter(|count| *count > 0)?,
            ))
        })
        .collect();
    models.sort_by(|(a_label, a_count), (b_label, b_count)| {
        b_count.cmp(a_count).then_with(|| a_label.cmp(b_label))
    });
    let mut labels: Vec<_> = models
        .into_iter()
        .take(MAX_MODELS)
        .map(|(label, count)| {
            let display = if compact && label.len() > MAX_FOOTER_MODEL_LEN {
                format!("{}…×{count}", &label[..MAX_FOOTER_MODEL_LEN])
            } else {
                format!("{label}×{count}")
            };
            match value["recordedTokens"][label]
                .as_i64()
                .filter(|tokens| *tokens > 0)
            {
                Some(tokens) => format!("{display}/{}", crate::common::tokens(tokens)),
                None => display,
            }
        })
        .collect();
    if let Some(count) = value["otherModels"].as_u64().filter(|count| *count > 0) {
        labels.push(format!("other×{count}"));
    }
    labels
}

pub(super) fn section(value: &Value, thread: &str) -> Option<Value> {
    if value["threadId"].as_str() != Some(thread) {
        return None;
    }
    let models = model_parts(value, true);
    let statuses = status_parts(value, true)?;
    let mut children = vec![Value::from("agents:")];
    children.extend(
        models
            .iter()
            .map(|model| provider::colored(model.clone(), "cyan", false)),
    );
    if !models.is_empty() && !statuses.is_empty() {
        children.push(Value::from("·"));
    }
    children.extend(
        statuses
            .into_iter()
            .map(|(label, color)| provider::colored(label, color, false)),
    );
    if children.len() == 1 {
        children.push(provider::colored("0", "status-metadata", false));
    }
    Some(group(children))
}

pub(super) fn plain(value: &Value) -> String {
    if value["threadId"].as_str().is_none() {
        return String::new();
    }
    let Some(statuses) = status_parts(value, false) else {
        return String::new();
    };
    let models = model_parts(value, false).join(" ");
    let statuses = statuses
        .into_iter()
        .map(|(label, _)| label)
        .collect::<Vec<_>>()
        .join(", ");
    let summary = match (models.is_empty(), statuses.is_empty()) {
        (false, false) => format!("{models} · {statuses}"),
        (false, true) => models,
        (true, false) => statuses,
        (true, true) => "0".into(),
    };
    format!(
        "Delegations: {summary}
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child(id: &str, status: &str, model: &str) -> Entry {
        entry(
            json!({
                "id": id,
                "parentThreadId": "parent",
                "status": {"type": status},
                "model": model,
                "agentNickname": "private nickname",
                "preview": "private prompt",
            }),
            "parent",
        )
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn local_metadata_counts_direct_agents_and_requires_a_live_writer() {
        let database = Connection::open_in_memory().unwrap();
        database
            .execute_batch(
                "CREATE TABLE threads(id TEXT PRIMARY KEY, model TEXT, tokens_used INTEGER,
                                  history_mode TEXT, archived INTEGER, preview TEXT);
             CREATE TABLE thread_spawn_edges(parent_thread_id TEXT, child_thread_id TEXT);
             CREATE TABLE thread_turns(thread_id TEXT, rollout_ordinal INTEGER, status TEXT,
                                       completed_at INTEGER, private_payload TEXT);
             INSERT INTO threads VALUES
               ('empty',NULL,0,'paginated',0,''),
               ('legacy',NULL,0,'legacy',0,''),
               ('working','gpt-6.2-sol',1200000,'paginated',0,'private preview'),
               ('stale',NULL,4300000,'paginated',0,''),
               ('done','gpt-6.2-sol',300000,'paginated',0,''),
               ('archived','gpt-6-luna',4000000,'paginated',1,''),
               ('nested','gpt-6-luna',8000000,'paginated',0,'');
             INSERT INTO thread_spawn_edges VALUES
               ('parent','working'),('parent','stale'),('parent','done'),
               ('parent','archived'),('working','nested');
             INSERT INTO thread_turns VALUES
               ('working',1,'completed',10,'private payload'),
               ('working',2,'inProgress',NULL,'private payload'),
               ('stale',1,'inProgress',NULL,''),
               ('done',1,'completed',20,'');",
            )
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let lock_dir = home.path().join("thread-writer-locks");
        std::fs::create_dir(&lock_dir).unwrap();
        let writer = std::fs::File::create(lock_dir.join("working.lock")).unwrap();
        writer.try_lock().unwrap();
        assert!(read_direct_children(&database, "empty").unwrap().is_empty());
        assert!(read_direct_children(&database, "legacy").is_err());
        assert!(read_direct_children(&database, "missing").is_err());
        let mut threads = read_direct_children(&database, "parent").unwrap();
        let activities = recorded_activity(&database, home.path(), &threads).unwrap();
        for (thread, activity) in threads.iter_mut().zip(activities) {
            thread.latest_turn = activity;
        }
        let summary = count(threads, "parent");
        assert_eq!(summary["models"], json!({"Sol": 2}));
        assert_eq!(summary["recordedTokens"], json!({"Sol": 1500000}));
        assert_eq!(summary["notLoaded"], 0);
        assert_eq!(summary["unknown"], 3);
        assert_eq!(summary["activity"]["active"], 1);
        assert_eq!(summary["activity"]["completed"], 1);
        assert_eq!(summary["activity"]["unknown"], 1);
        assert!(plain(&summary).contains("Sol×2/1.5M"));
        for private in ["private", "working", "archived", "nested", "stale"] {
            assert!(!summary.to_string().contains(private));
        }
    }

    #[test]
    fn model_usage_requires_a_recorded_total_for_every_child() {
        let mut known = child("one", "idle", "gpt-6.2-sol");
        known.recorded_tokens = Some(5000);
        let unknown = child("two", "idle", "gpt-6.2-sol");
        let summary = count(vec![known, unknown], "parent");
        assert_eq!(summary["models"], json!({"Sol": 2}));
        assert!(summary.get("recordedTokens").is_none());
    }

    #[test]
    fn aggregates_models_and_verified_latest_turn_statuses() {
        let mut completed = child("one", "notLoaded", "gpt-6.2-sol");
        completed.latest_turn =
            latest_turn(&json!({"data": [{"status": "completed", "completedAt": 100}]}));
        let mut failed = child("two", "notLoaded", "gpt-6-luna");
        failed.latest_turn = latest_turn(&json!({
            "data": [{"status": "failed", "completedAt": 100, "error": {"message": "private"}}]
        }));
        let mut interrupted = child("three", "notLoaded", "gpt-6.3-astra");
        interrupted.latest_turn =
            latest_turn(&json!({"data": [{"status": "interrupted", "completedAt": 100}]}));
        let mut pending = child("four", "notLoaded", "gpt-6.2-sol");
        pending.latest_turn =
            latest_turn(&json!({"data": [{"status": "interrupted", "completedAt": null}]}));
        let out = count(
            vec![
                completed,
                failed,
                interrupted,
                pending,
                child("five", "active", "gpt-6.2-sol"),
                child("six", "idle", "gpt-6-luna"),
                child("seven", "systemError", "gpt-5.4"),
                child("eight", "notLoaded", ""),
                child("one", "notLoaded", "gpt-6.2-sol"),
            ],
            "parent",
        );
        assert_eq!(out["models"], json!({"Astra": 1, "Luna": 2, "Sol": 3}));
        assert_eq!(out["otherModels"], 2);
        assert_eq!(out["notLoaded"], 5);
        assert_eq!(
            out["activity"],
            json!({
                "active": 1, "error": 1, "idle": 1, "notLoaded": 1, "unknown": 1,
                "completed": 1, "failed": 1, "interrupted": 1,
            })
        );
        let rendered = section(&out, "parent").unwrap();
        let text = rendered.to_string();
        for label in [
            "agents:", "Sol×3", "Luna×2", "Astra×1", "✓1", "✗1", "⊘1", "?1",
        ] {
            assert!(text.contains(label), "{text}");
        }
        assert!(!out.to_string().contains("private"));
        assert!(!out.to_string().contains("\"one\""));
        assert_eq!(
            plain(&out),
            "Delegations: Sol×3 Luna×2 Astra×1 other×2 · 1 active, 1 error, 1 idle, 1 unloaded, 1 unknown, 1 completed, 1 failed, 1 interrupted\n",
        );
    }

    #[test]
    fn reads_old_counts_and_rejects_mismatched_threads() {
        let old = json!({
            "threadId": "parent",
            "active": 0,
            "error": 0,
            "idle": 0,
            "notLoaded": 2,
            "unknown": 0,
        });
        assert_eq!(plain(&old), "Delegations: 2 unloaded\n");
        assert_eq!(plain(&Value::Null), "");
        assert!(section(&old, "parent").unwrap().to_string().contains("◌2"));
        assert!(section(&old, "other").is_none());
        assert!(entry(json!({"id": "child", "parentThreadId": "other"}), "parent").is_none());
        assert!(
            entry(
                json!({"id": "parent", "parentThreadId": "parent"}),
                "parent"
            )
            .is_none()
        );
    }

    #[test]
    fn bounds_and_checks_model_labels_again_when_rendering_cache() {
        let mut cache = count(
            vec![
                child("one", "active", "model\x1b[31m"),
                child("two", "active", "gpt-6.2-sol"),
            ],
            "parent",
        );
        assert_eq!(cache["otherModels"], 1);
        assert_eq!(cache["models"], json!({"Sol": 1}));
        cache["models"]["script\nprivate"] = json!(100);
        cache["models"]["bad/path"] = json!(100);
        cache["models"]["a".repeat(MAX_MODEL_LEN + 1)] = json!(100);
        assert_eq!(plain(&cache), "Delegations: Sol×1 other×1 · 2 active\n");
        cache["models"]["gpt-5.3-codex-spark"] = json!(2);
        assert!(plain(&cache).contains("gpt-5.3-codex-spark×2"));
        assert!(
            section(&cache, "parent")
                .unwrap()
                .to_string()
                .contains("gpt-5.3-co…×2")
        );
    }
}
