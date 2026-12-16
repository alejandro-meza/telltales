//! Read per-thread goal metadata from the local Codex goal store.
use std::env;
use std::path::{Path, PathBuf};

use serde_json::Value;
use uuid::Uuid;

use super::{METADATA, colored, inline};
use crate::common;

const DATABASE_NAME: &str = "goals_1.sqlite";

pub(super) fn section(thread_id: Option<&str>) -> Option<Value> {
    let thread_id = canonical_id(thread_id?)?;
    let root = env::var_os("CODEX_HOME")
        .filter(|root| !root.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".codex")))?;
    read_section(&root.join(DATABASE_NAME), &thread_id)
}

fn canonical_id(raw: &str) -> Option<String> {
    let canonical = Uuid::parse_str(raw).ok()?.to_string();
    canonical.eq_ignore_ascii_case(raw).then_some(canonical)
}

fn read_section(path: &Path, thread_id: &str) -> Option<Value> {
    let (status, used, budget) = crate::storage::read_codex_db(path, |conn| {
        conn.query_row(
            "SELECT status, tokens_used, token_budget FROM thread_goals WHERE thread_id = ?1",
            [thread_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                ))
            },
        )
    })?;
    if used < 0 || budget.is_some_and(|budget| budget < 0) {
        return None;
    }
    let (status, color) = match status.as_str() {
        "active" => ("active", "cyan"),
        "paused" => ("paused", "yellow"),
        "blocked" => ("blocked", "red"),
        "usage_limited" => ("usage limited", "yellow"),
        "budget_limited" => ("budget limited", "yellow"),
        "complete" => ("complete", "green"),
        _ => return None,
    };
    let usage = match budget {
        Some(budget) => {
            let rounding_step = match used.max(budget) {
                1_000_000.. => 100_000,
                10_000.. => 1_000,
                1_000.. => 100,
                _ => 1,
            };
            if used.abs_diff(budget) < rounding_step {
                format!("{used}/{budget} tokens")
            } else {
                format!("{}/{} tokens", common::tokens(used), common::tokens(budget))
            }
        }
        None => format!("{} tokens", common::tokens(used)),
    };
    Some(inline(
        vec![
            colored("🎯", METADATA, false),
            colored(status, color, false),
            colored(usage, METADATA, false),
        ],
        1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    const THREAD: &str = "019bfe34-56cd-7f12-a09c-1234567890ab";
    const OTHER: &str = "019bfe34-56cd-7f12-a09c-1234567890ac";

    fn create_store(path: &Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE thread_goals (
                thread_id TEXT PRIMARY KEY NOT NULL,
                objective TEXT NOT NULL,
                status TEXT NOT NULL,
                tokens_used INTEGER NOT NULL,
                token_budget INTEGER
            );",
        )
        .unwrap();
        conn
    }

    fn text(section: &Value, index: usize) -> &str {
        section["children"][index]["children"][0].as_str().unwrap()
    }

    #[test]
    fn canonical_thread_id_accepts_hyphenated_uuid_only() {
        assert_eq!(
            canonical_id(&THREAD.to_ascii_uppercase()).as_deref(),
            Some(THREAD)
        );
        assert!(canonical_id(&THREAD.replace('-', "")).is_none());
        assert!(canonical_id(&format!("{{{THREAD}}}")).is_none());
        assert!(canonical_id("not-a-thread").is_none());
    }

    #[test]
    fn reads_only_the_requested_thread_and_excludes_objectives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("goals #1%.sqlite");
        let conn = create_store(&path);
        conn.execute(
            "INSERT INTO thread_goals VALUES (?1, 'private objective', 'active', 1025, NULL)",
            [THREAD],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO thread_goals VALUES (?1, 'other objective', 'budget_limited', 1337, 1200)",
            [OTHER],
        )
        .unwrap();

        let section = read_section(&path, THREAD).unwrap();
        assert_eq!(text(&section, 1), "active");
        assert_eq!(text(&section, 2), "1.0k tokens");
        assert!(!section.to_string().contains("objective"));

        let section = read_section(&path, OTHER).unwrap();
        assert_eq!(text(&section, 1), "budget limited");
        assert_eq!(text(&section, 2), "1.3k/1.2k tokens");
        conn.execute(
            "UPDATE thread_goals SET tokens_used = 1199 WHERE thread_id = ?1",
            [OTHER],
        )
        .unwrap();
        assert_eq!(
            text(&read_section(&path, OTHER).unwrap(), 2),
            "1199/1200 tokens"
        );
    }

    #[test]
    fn reads_live_wal_and_observes_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_NAME);
        let conn = create_store(&path);
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute(
            "INSERT INTO thread_goals VALUES (?1, 'private', 'paused', 0, 0)",
            [THREAD],
        )
        .unwrap();
        let section = read_section(&path, THREAD).unwrap();
        assert_eq!(text(&section, 1), "paused");
        assert_eq!(text(&section, 2), "0/0 tokens");
        conn.execute("UPDATE thread_goals SET status = 'complete'", [])
            .unwrap();
        assert_eq!(text(&read_section(&path, THREAD).unwrap(), 1), "complete");

        drop(conn);
        assert_eq!(text(&read_section(&path, THREAD).unwrap(), 1), "complete");
        assert!(!dir.path().join("goals_1.sqlite-wal").exists());
        assert!(!dir.path().join("goals_1.sqlite-shm").exists());
        std::fs::write(dir.path().join("goals_1.sqlite-shm"), []).unwrap();
        assert!(read_section(&path, THREAD).is_none());
        assert!(!dir.path().join("goals_1.sqlite-wal").exists());
    }

    #[cfg(unix)]
    #[test]
    fn reads_through_a_symlinked_directory_but_rejects_a_symlinked_database() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("actual");
        std::fs::create_dir(&real).unwrap();
        let path = real.join(DATABASE_NAME);
        let conn = create_store(&path);
        conn.execute(
            "INSERT INTO thread_goals VALUES (?1, 'private', 'active', 101, NULL)",
            [THREAD],
        )
        .unwrap();

        let alias = dir.path().join("profile");
        symlink(&real, &alias).unwrap();
        let section = read_section(&alias.join(DATABASE_NAME), THREAD).unwrap();
        assert_eq!(text(&section, 2), "101 tokens");

        symlink(&path, real.join("linked.sqlite")).unwrap();
        assert!(read_section(&alias.join("linked.sqlite"), THREAD).is_none());
    }

    #[test]
    fn hides_missing_corrupt_and_malformed_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_NAME);
        assert!(read_section(&path, THREAD).is_none());
        assert!(!path.exists());
        std::fs::write(&path, "invalid database").unwrap();
        assert!(read_section(&path, THREAD).is_none());

        let conn = create_store(&dir.path().join("valid.sqlite"));
        let path = dir.path().join("valid.sqlite");
        assert!(read_section(&path, THREAD).is_none());
        for (status, used) in [("unknown", 0), ("active", -1)] {
            conn.execute(
                "INSERT OR REPLACE INTO thread_goals VALUES (?1, 'private', ?2, ?3, NULL)",
                rusqlite::params![THREAD, status, used],
            )
            .unwrap();
            assert!(read_section(&path, THREAD).is_none());
        }
    }
}
