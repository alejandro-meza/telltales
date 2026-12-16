use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use super::{group, transport::Client};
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
const MAX_TURN_PROBES: usize = 16;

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
    })
}

pub(super) fn probe(threads: &mut [Entry], client: &mut Client) {
    let mut seen = HashSet::new();
    for thread in threads
        .iter_mut()
        .filter(|thread| seen.insert(thread.id.clone()) && thread.status == State::NotLoaded)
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

fn latest_turn(page: &Value) -> Option<State> {
    let turn = page["data"].get(0)?;
    let status = turn["status"].as_str()?;
    if status == "inProgress" {
        return Some(State::Active);
    }
    // A separate app-server can reconstruct a running turn as interrupted.
    // Prefer a recorded terminal timestamp before displaying an outcome.
    if turn["completedAt"].as_i64().is_none() {
        return Some(State::Unknown);
    }
    Some(match status {
        "completed" => State::Completed,
        "failed" => State::Failed,
        "interrupted" => State::Interrupted,
        _ => State::Unknown,
    })
}

pub(super) fn count(threads: Vec<Entry>, parent: &str) -> Value {
    let mut seen = HashSet::new();
    let mut models = BTreeMap::new();
    let mut other_models = 0;
    let mut statuses = [0; State::Completed as usize];
    let mut activity = [0; STATES.len()];
    let mut has_latest_turn = false;
    for thread in threads {
        if !seen.insert(thread.id) {
            continue;
        }
        match thread.model {
            Some(model) => *models.entry(model).or_insert(0) += 1,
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
    let mut summary = json!({
        "threadId": parent,
        "models": models.into_iter().collect::<BTreeMap<_, _>>(),
        "otherModels": other_models,
    });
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
            if compact && label.len() > MAX_FOOTER_MODEL_LEN {
                format!("{}…×{count}", &label[..MAX_FOOTER_MODEL_LEN])
            } else {
                format!("{label}×{count}")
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
