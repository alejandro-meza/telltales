use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{Local, NaiveDateTime};
use regex::Regex;
use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};

/// Far above any real settings file.
pub const MAX_SETTINGS: u64 = 4 * 1024 * 1024;
/// The mark of a handoff is in its first lines.
const HANDOFF_HEAD: u64 = 64 * 1024;

/// Open a regular file. A project can hold a pipe or a device, or a link to one, and
/// opening or reading them must not hang the line.
fn open_regular(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let file = options.open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::new(
            ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

/// A regular file of at most `limit` bytes. The size in its metadata is not enough: it
/// is 0 for the endless files of /proc.
pub fn read_file(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    open_regular(path)?.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("larger than {limit} bytes"),
        ));
    }
    Ok(data)
}

pub fn printable(c: char) -> bool {
    use GeneralCategory::*;
    c == ' '
        || !matches!(
            get_general_category(c),
            Control
                | Format
                | Unassigned
                | PrivateUse
                | Surrogate
                | SpaceSeparator
                | LineSeparator
                | ParagraphSeparator
        )
}

/// Names come from the project: no terminal codes, line breaks or invisible marks.
pub fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if printable(c) { c } else { ' ' })
        .collect()
}

/// `name` in an absolute PATH entry, so that a project cannot provide it.
pub fn find_program(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
        .find(|program| executable(program))
}

pub fn executable(program: &Path) -> bool {
    program.metadata().is_ok_and(|meta| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 == 0 {
                return false;
            }
        }
        meta.is_file()
    })
}

pub fn glyphs(pct: f64, width: usize) -> (String, String) {
    // Python's min(100.0, nan) retains its first argument.
    let pct = if pct.is_nan() {
        100.0
    } else {
        pct.clamp(0.0, 100.0)
    };
    let filled = (pct * width as f64 / 100.0).round_ties_even() as usize;
    ("━".repeat(filled), "╌".repeat(width.saturating_sub(filled)))
}

pub fn level(pct: f64) -> &'static str {
    crate::port::color(pct)
}

pub fn tokens(n: i64) -> String {
    // The formatting functions return Result for the Python bridge.
    crate::port::fmt_tokens(n).unwrap_or_else(|_| n.to_string())
}

pub fn duration(seconds: i64) -> String {
    crate::port::fmt_duration(seconds).unwrap_or_else(|_| format!("{seconds}s"))
}

pub fn abbreviate(path: &str) -> String {
    env::home_dir().map_or_else(|| path.to_owned(), |home| abbreviate_from(path, &home))
}

fn abbreviate_from(path: &str, home: &Path) -> String {
    // pathlib preserves a double leading slash on POSIX.
    #[cfg(unix)]
    if double_root(path) != home.to_str().is_some_and(double_root) {
        return path.to_owned();
    }

    let Ok(relative) = Path::new(path).strip_prefix(home) else {
        return path.to_owned();
    };
    if relative.as_os_str().is_empty() {
        return "~".to_owned();
    }
    format!(
        "~/{}",
        relative
            .components()
            .collect::<std::path::PathBuf>()
            .display()
    )
}

#[cfg(unix)]
fn double_root(path: &str) -> bool {
    path.starts_with("//") && !path.starts_with("///")
}

pub fn identity_parts() -> (String, String) {
    let user = ["USER", "LOGNAME", "LNAME", "USERNAME"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_else(local_username);
    let host = hostname::get().unwrap_or_default();
    let host = host.to_string_lossy();
    let short_host = host.split('.').next().unwrap_or_default();
    (user, short_host.to_owned())
}

#[cfg(unix)]
fn local_username() -> String {
    find_program("id")
        .and_then(|id| std::process::Command::new(id).arg("-run").output().ok())
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim_end_matches('\n')
                .to_owned()
        })
        .unwrap_or_default()
}

#[cfg(not(unix))]
fn local_username() -> String {
    String::new()
}

pub fn identity() -> String {
    let (user, host) = identity_parts();
    format!("{user}@{host}")
}

const EVENTS: [(&str, &str); 2] = [
    ("SessionStart", "load_handoff.py"),
    ("PreCompact", "precompact_check.py"),
];

static TIMESTAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        // Match the two-digit alternatives accepted by Python's strptime.
        r"\A_Última actualización[\s\x1c-\x1f]*:[\s\x1c-\x1f]*(\d{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01]) (?:[01]\d|2[0-3]):[0-5]\d)_?\z",
    )
    .expect("valid handoff timestamp regex")
});

fn handoff_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&read_file(path, MAX_SETTINGS).ok()?).ok()
}

fn hook_registered(document: &Value, event: &str, script: &str) -> bool {
    document
        .get("hooks")
        .and_then(|hooks| hooks.get(event))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("hooks").and_then(Value::as_array))
        .flatten()
        .filter_map(|hook| hook.get("command").and_then(Value::as_str))
        .any(|command| command.contains(script))
}

pub fn handoff(root: &Path, id: Option<&str>, codex: bool) -> Option<&'static str> {
    handoff_at(root, id, codex, Local::now().naive_local())
}

pub fn handoff_installed(root: &Path, codex: bool) -> bool {
    let hooks = root.join(if codex {
        ".codex/hooks"
    } else {
        ".claude/hooks"
    });
    EVENTS
        .iter()
        .all(|(_, script)| hooks.join(script).is_file())
}

fn handoff_at(
    root: &Path,
    id: Option<&str>,
    codex: bool,
    now: NaiveDateTime,
) -> Option<&'static str> {
    let name = if codex { "codex" } else { "claude" };
    let directory = root.join(format!(".{name}"));
    if !handoff_installed(root, codex) {
        return None;
    }

    let hook_files: &[&str] = if codex {
        &["hooks.json"]
    } else {
        &["settings.local.json", "settings.json"]
    };
    let documents: Vec<Value> = hook_files
        .iter()
        .filter_map(|file| handoff_json(&directory.join(file)))
        .collect();
    if !EVENTS.iter().all(|(event, script)| {
        documents
            .iter()
            .any(|doc| hook_registered(doc, event, script))
    }) {
        return Some("white");
    }

    let Some(id) = id.filter(|id| {
        !id.is_empty()
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    }) else {
        return Some("bold red");
    };
    let state = root.join(".handoff").join(format!("{name}-{id}.md"));
    if !state.is_file() {
        return Some("bold red");
    }
    let Some(stamp) = handoff_stamp(&state) else {
        return Some("bold red");
    };
    let age = now - stamp;
    if age < chrono::TimeDelta::zero() {
        return Some("bold red");
    }
    let minutes = handoff_json(&directory.join("handoff.json"))
        .and_then(|doc| doc.get("antiguedad").and_then(Value::as_u64))
        .filter(|minutes| *minutes > 0)
        .unwrap_or(45);
    let threshold = u128::from(minutes) * 60_000_000;
    let style = if age
        .num_microseconds()
        .is_some_and(|age| age as u128 > threshold)
    {
        "bold yellow"
    } else {
        "cyan"
    };
    Some(style)
}

fn handoff_stamp(path: &Path) -> Option<NaiveDateTime> {
    let mut file = BufReader::new(open_regular(path).ok()?.take(HANDOFF_HEAD));
    let mut line = Vec::new();
    for _ in 0..10 {
        line.clear();
        if !read_text_line(&mut file, &mut line).ok()? {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        let text =
            text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'));
        if let Some(found) = TIMESTAMP.captures(text)
            && let Some(stamp) = parse_stamp(&found[1])
        {
            return Some(stamp);
        }
    }
    None
}

fn read_text_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> std::io::Result<bool> {
    // Python's text streams count CR, LF, and CRLF as line endings.
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(!line.is_empty());
        }
        if let Some(end) = chunk.iter().position(|byte| matches!(byte, b'\r' | b'\n')) {
            let cr = chunk[end] == b'\r';
            line.extend_from_slice(&chunk[..end]);
            reader.consume(end + 1);
            if cr && reader.fill_buf()?.first() == Some(&b'\n') {
                reader.consume(1);
            }
            return Ok(true);
        }
        line.extend_from_slice(chunk);
        let consumed = chunk.len();
        reader.consume(consumed);
    }
}

fn parse_stamp(stamp: &str) -> Option<NaiveDateTime> {
    let normalized: String = stamp
        .chars()
        .map(|digit| {
            if digit.is_ascii() {
                return digit;
            }
            // Unicode decimal digits occur in consecutive sets of ten.
            let code = u32::from(digit);
            let start = (0..code)
                .rev()
                .find(|code| {
                    char::from_u32(*code).is_none_or(|point| {
                        get_general_category(point) != GeneralCategory::DecimalNumber
                    })
                })
                .map_or(code, |previous| previous + 1);
            char::from(b'0' + ((code - start) % 10) as u8)
        })
        .collect();
    if normalized.starts_with("0000") {
        return None;
    }
    NaiveDateTime::parse_from_str(&normalized, "%Y-%m-%d %H:%M").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn bar_uses_python_rounding_and_clamps_percent() {
        assert_eq!(glyphs(37.5, 12), ("━━━━".into(), "╌╌╌╌╌╌╌╌".into()));
        assert_eq!(glyphs(f64::NAN, 4), ("━━━━".into(), String::new()));
        assert_eq!(glyphs(-10.0, 4), (String::new(), "╌╌╌╌".into()));
    }

    #[test]
    fn abbreviates_by_component() {
        assert_eq!(abbreviate_from("/root/", Path::new("/root")), "~");
        assert_eq!(
            abbreviate_from("/root/./work", Path::new("/root")),
            "~/work"
        );
        assert_eq!(
            abbreviate_from("/rootkit/work", Path::new("/root")),
            "/rootkit/work"
        );
    }

    #[test]
    fn handoff_uses_registration_and_session_age() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let now =
            NaiveDateTime::parse_from_str("2026-08-12 12:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        assert_eq!(handoff_at(root, Some("one"), true, now), None);

        let config = root.join(".codex");
        fs::create_dir_all(config.join("hooks")).unwrap();
        for (_, script) in EVENTS {
            fs::write(config.join("hooks").join(script), "").unwrap();
        }
        fs::write(config.join("hooks.json"), "[]").unwrap();
        assert_eq!(handoff_at(root, Some("one"), true, now), Some("white"));

        fs::write(
            config.join("hooks.json"),
            r#"{"hooks":{"SessionStart":[{},{"hooks":[null,{"command":"python3 load_handoff.py"}]}],"PreCompact":[{"hooks":[{"command":"python3 precompact_check.py"}]}]}}"#,
        ).unwrap();
        assert_eq!(
            handoff_at(root, Some("../one"), true, now),
            Some("bold red")
        );
        fs::create_dir(root.join(".handoff")).unwrap();
        fs::write(
            root.join(".handoff/codex-one.md"),
            "_Última actualización: 2026-02-31 11:15_\r_Última actualización: ٢٠٢٦-08-1٢ 11:1٥_\r",
        )
        .unwrap();
        assert_eq!(handoff_at(root, Some("two"), true, now), Some("bold red"));
        assert_eq!(handoff_at(root, Some("one"), true, now), Some("cyan"));
        fs::write(config.join("handoff.json"), r#"{"antiguedad": true}"#).unwrap();
        assert_eq!(handoff_at(root, Some("one"), true, now), Some("cyan"));
        fs::write(config.join("handoff.json"), r#"{"antiguedad": 44}"#).unwrap();
        assert_eq!(
            handoff_at(root, Some("one"), true, now),
            Some("bold yellow")
        );
    }
}
