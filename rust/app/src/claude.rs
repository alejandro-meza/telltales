use crate::common::{abbreviate, duration, glyphs, handoff, identity, level, one_line, tokens};
use crate::config::{self, Config};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::Value;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

mod rig;

const BAR_WIDTH: usize = 12;
const MIN_BAR_WIDTH: usize = 4;
const SEPARATOR: &str = " | ";

pub type Style = &'static str;

#[derive(Default)]
struct Line(Vec<(String, Style)>);

impl Line {
    fn push(&mut self, text: impl Into<String>, style: Style) {
        let mut text = text.into();
        text.retain(|c| !matches!(c, '\x07' | '\x08' | '\x0b' | '\x0c' | '\r'));
        if !text.is_empty() {
            self.0.push((text, style));
        }
    }

    fn label(text: &str, style: Style) -> Self {
        let mut line = Self::default();
        line.push(text, style);
        line
    }

    fn plain(&self) -> String {
        self.0.iter().map(|(text, _)| text.as_str()).collect()
    }

    fn width(&self) -> usize {
        cell_width(&self.plain())
    }

    fn join(&mut self, mut next: Self) {
        if !self.0.is_empty() {
            self.push(SEPARATOR, "dim");
        }
        self.0.append(&mut next.0);
    }
}

fn cell_width(text: &str) -> usize {
    let mut chars = text.chars();
    let mut previous = None;
    let mut width = 0;
    while let Some(c) = chars.next() {
        match c {
            '\u{200d}' => {
                chars.next();
            }
            '\u{fe0f}' => {
                if let Some(base) = previous.take() {
                    let mut variation = String::from(base);
                    variation.push(c);
                    width += variation
                        .width()
                        .saturating_sub(UnicodeWidthChar::width(base).unwrap_or(0));
                }
            }
            _ => {
                if let Some(cells @ 1..) = UnicodeWidthChar::width(c) {
                    width += cells;
                    previous = Some(c);
                }
            }
        }
    }
    width
}

pub fn sgr(style: Style) -> &'static str {
    match style {
        "dim" => "\x1b[2m",
        "bold green" => "\x1b[1;32m",
        "bold blue" => "\x1b[1;34m",
        "bold cyan" => "\x1b[1;36m",
        "bold yellow" => "\x1b[1;33m",
        "bold red" => "\x1b[1;31m",
        "bold magenta" => "\x1b[1;35m",
        "green" => "\x1b[32m",
        "yellow" => "\x1b[33m",
        "red" => "\x1b[31m",
        "cyan" => "\x1b[36m",
        "magenta" => "\x1b[35m",
        "white" => "\x1b[37m",
        "bright_black" => "\x1b[90m",
        _ => "",
    }
}

fn expand_tabs_and_newlines(row: Line) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line = Line::default();
    let mut column = 0;
    for (text, style) in row.0 {
        for chunk in text.split_inclusive(['\n', '\t']) {
            let newline = chunk.ends_with('\n');
            let tab = chunk.ends_with('\t');
            let mut text = chunk.trim_end_matches(['\n', '\t']).to_owned();
            column += cell_width(&text);
            if tab {
                let spaces = 8 - column % 8;
                text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            line.push(text, style);
            if newline {
                lines.push(std::mem::take(&mut line));
                column = 0;
            }
        }
    }
    lines.push(line);
    lines
}

fn fold_offsets(text: &str, width: usize) -> Vec<usize> {
    static WORD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[\s\x1c-\x1f]*[^\s\x1c-\x1f]+[\s\x1c-\x1f]*").unwrap()
    });

    let mut offsets = Vec::new();
    let mut start = 0;
    let mut column = 0;
    for word in WORD.find_iter(text) {
        let length = cell_width(word.as_str().trim_end_matches(py_whitespace));
        let full_length = cell_width(word.as_str());
        if column + length <= width {
            column += full_length;
        } else if length > width {
            if word.start() > start {
                offsets.push(word.start());
                start = word.start();
            }
            column = 0;
            for (offset, c) in word.as_str().char_indices() {
                let cells = UnicodeWidthChar::width(c).unwrap_or(0);
                if column + cells > width {
                    offsets.push(word.start() + offset);
                    start = word.start() + offset;
                    column = 0;
                }
                column += cells;
            }
        } else if word.start() > start {
            offsets.push(word.start());
            start = word.start();
            column = full_length;
        }
    }
    offsets
}

fn emit(rows: Vec<Line>, color: bool, console_width: usize) -> String {
    let mut output = String::new();
    for (index, row) in rows
        .into_iter()
        .flat_map(expand_tabs_and_newlines)
        .enumerate()
    {
        if index > 0 {
            output.push('\n');
        }

        let plain = row.plain();
        let boundaries = if cell_width(&plain) > console_width {
            fold_offsets(&plain, console_width)
        } else {
            Vec::new()
        };
        let mut start = 0;
        for (index, limit) in boundaries.into_iter().chain([plain.len()]).enumerate() {
            if index > 0 {
                output.push('\n');
            }
            let mut end = limit;
            // Rich keeps trailing space on wrapped lines when there is room.
            while cell_width(&plain[start..end]) > console_width {
                end -= plain[start..end].chars().next_back().unwrap().len_utf8();
            }
            let mut offset = 0;
            for (text, style) in &row.0 {
                let span_start = offset;
                offset += text.len();
                let start = start.max(span_start);
                let end = end.min(offset);
                if end > start {
                    let code = if color { sgr(style) } else { "" };
                    output.push_str(code);
                    output.push_str(&plain[start..end]);
                    if !code.is_empty() {
                        output.push_str("\x1b[0m");
                    }
                }
            }
            start = limit;
        }
    }
    output
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64() != Some(0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

fn first_truthy<'a>(values: &[&'a Value]) -> Option<&'a Value> {
    values.iter().copied().find(|value| truthy(value))
}

fn mapping(value: &Value) -> Option<Option<&serde_json::Map<String, Value>>> {
    if truthy(value) {
        value.as_object().map(Some)
    } else {
        Some(None)
    }
}

fn py_whitespace(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

fn decimal_text(text: &str) -> String {
    // Python accepts Unicode decimal digits in both numeric settings and JSON strings.
    use unicode_general_category::{GeneralCategory, get_general_category};

    let mut digits = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() || get_general_category(c) != GeneralCategory::DecimalNumber {
            digits.push(c);
        } else {
            let mut zero = c as u32;
            while char::from_u32(zero - 1)
                .is_some_and(|prior| get_general_category(prior) == GeneralCategory::DecimalNumber)
            {
                zero -= 1;
            }
            digits.push(char::from(b'0' + ((c as u32 - zero) % 10) as u8));
        }
    }
    digits
}

fn number_text(value: &str) -> Option<String> {
    let text = decimal_text(value.trim_matches(py_whitespace));
    let bytes = text.as_bytes();
    if bytes.iter().enumerate().any(|(i, &b)| {
        b == b'_'
            && (i == 0
                || !bytes[i - 1].is_ascii_digit()
                || !bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
    }) {
        return None;
    }
    Some(text.replace('_', ""))
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Bool(value) => Some(u8::from(*value) as f64),
        Value::String(value) => number_text(value)?.parse().ok(),
        _ => None,
    }
}

fn integer_or_zero(value: &Value) -> Option<i64> {
    if !truthy(value) {
        return Some(0);
    }
    match value {
        Value::Number(number) => number.as_i64().or_else(|| {
            let truncated = number.as_f64()?.trunc();
            (truncated >= i64::MIN as f64 && truncated < -(i64::MIN as f64))
                .then_some(truncated as i64)
        }),
        Value::Bool(value) => Some(i64::from(*value)),
        Value::String(value) => number_text(value)?.parse().ok(),
        _ => None,
    }
}

fn render_model(data: &Value) -> Option<Line> {
    let display =
        first_truthy(&[&data["model"]["display_name"], &data["model"]["id"]])?.as_str()?;
    let short = display
        .strip_prefix("Claude")
        .filter(|rest| rest.starts_with(py_whitespace))
        .unwrap_or(display)
        .trim_matches(py_whitespace);
    Some(Line::label(
        &one_line(if short.is_empty() { display } else { short }),
        "bold cyan",
    ))
}

fn draw_bar(line: &mut Line, label: &str, pct: f64, width: usize, cap: bool) -> Style {
    let style = level(pct);
    let (filled, empty) = glyphs(pct, width);
    line.push(label, "dim");
    line.push(filled, style);
    line.push(empty, "dim");
    let shown = if cap { pct.min(999.0) } else { pct };
    line.push(
        format!(" {:.0}%", if shown == 0.0 { 0.0 } else { shown }),
        style,
    );
    style
}

fn render_context(data: &Value, width: usize) -> Option<Line> {
    let ctx = &data["context_window"];
    let usage = &ctx["current_usage"];
    mapping(usage)?;
    let used = [
        "input_tokens",
        "output_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .try_fold(0i64, |total, field| {
        total.checked_add(integer_or_zero(&usage[*field])?)
    })?;
    let window = integer_or_zero(&ctx["context_window_size"])?;
    let pct = if !ctx["used_percentage"].is_null() {
        number(&ctx["used_percentage"])?
    } else if window > 0 && used > 0 {
        used as f64 * 100.0 / window as f64
    } else {
        return None;
    };
    if !pct.is_finite() {
        return None;
    }
    let mut line = Line::default();
    let style = draw_bar(&mut line, "ctx:", pct.round_ties_even(), width, true);
    if used != 0 {
        line.push(" · ", "dim");
        line.push(tokens(used), style);
    }
    Some(line)
}

fn render_rate_limits(data: &Value, width: usize) -> Option<Line> {
    let mut line = Line::default();
    for (key, label) in [("five_hour", "5h:"), ("seven_day", "7d:")] {
        let window = &data["rate_limits"][key];
        mapping(window)?;
        let value = &window["used_percentage"];
        if value.is_null() {
            continue;
        }
        let pct = number(value)?;
        if !pct.is_finite() {
            return None;
        }
        if !line.0.is_empty() {
            line.push(" ", "");
        }
        draw_bar(&mut line, label, pct.round_ties_even(), width, false);
    }
    (!line.0.is_empty()).then_some(line)
}

fn session_start(path: &Path) -> Option<DateTime<FixedOffset>> {
    for line in BufReader::new(File::open(path).ok()?).lines() {
        let Ok(entry) = serde_json::from_str::<Value>(&line.ok()?) else {
            continue;
        };
        mapping(&entry)?;
        let stamp = &entry["timestamp"];
        if truthy(stamp) {
            let stamp = stamp.as_str()?.replace('Z', "+00:00");
            // Python accepts space and 'T' separators, and offsets with or without a colon.
            return DateTime::parse_from_rfc3339(&stamp).ok().or_else(|| {
                [
                    "%Y-%m-%d %H:%M:%S%.f%#z",
                    "%Y-%m-%dT%H:%M:%S%.f%#z",
                    "%Y-%m-%d %H:%M%#z",
                    "%Y-%m-%dT%H:%M%#z",
                    "%Y%m%dT%H%M%S%.f%#z",
                ]
                .iter()
                .find_map(|format| DateTime::parse_from_str(&stamp, format).ok())
            });
        }
    }
    None
}

fn render_duration(data: &Value) -> Option<Line> {
    let path = Path::new(data["transcript_path"].as_str()?);
    let started = session_start(path)?;
    let elapsed = Utc::now().signed_duration_since(started).num_seconds();
    if elapsed < 0 {
        return None;
    }
    let mut line = Line::label("⏱ ", "dim");
    line.push(duration(elapsed), "magenta");
    Some(line)
}

fn block(parts: impl IntoIterator<Item = Option<Line>>) -> Line {
    let mut line = Line::default();
    for part in parts.into_iter().flatten() {
        line.join(part);
    }
    line
}

/// Blocks of the line, in order. A row never splits one.
const BLOCKS: &[&[&str]] = &[
    &["prompt", "model"],
    &["context", "rate_limits"],
    &[
        "codex", "kimi", "kilo", "api", "cline", "lumo", "pi", "agy", "jev", "handoff", "skills",
    ],
    &["duration"],
];

/// Draws one section, given the width of its bars.
type Source<'a> = &'a dyn Fn(&str, usize) -> Option<Line>;

fn section(data: &Value, cfg: &Config, rig: &rig::Rig<'_>, key: &str, bar: usize) -> Option<Line> {
    match key {
        "prompt" => {
            let shown = if cfg.option("path") == "cwd" {
                rig.cwd?
            } else {
                rig.project
            };
            let mut line = Line::label(&one_line(&identity()), "bold green");
            line.push(":", "");
            line.push(one_line(&abbreviate(shown)), "bold blue");
            Some(line)
        }
        "model" => render_model(data),
        "context" => render_context(data, bar),
        "rate_limits" => render_rate_limits(data, bar),
        "jev" => rig.jev(cfg.option("disabled")),
        "handoff" => handoff(Path::new(rig.project), data["session_id"].as_str(), false)
            .map(|style| Line::label("handoff", style)),
        "skills" => rig.skills(),
        "duration" => render_duration(data),
        _ => {
            let &(label, dir) = rig::DELEGATION_PLUGINS.iter().find(|(l, _)| *l == key)?;
            rig.delegation(label, dir, cfg.option("disabled"))
        }
    }
}

fn build_blocks(cfg: &Config, source: Source<'_>, bar_width: usize) -> Vec<Line> {
    BLOCKS
        .iter()
        .map(|keys| {
            block(
                keys.iter()
                    .map(|key| cfg.enabled(key).then(|| source(key, bar_width)).flatten()),
            )
        })
        .filter(|block| !block.0.is_empty())
        .collect()
}

fn pack(blocks: Vec<Line>, width: usize) -> Vec<Line> {
    let mut rows = Vec::new();
    let mut row = Line::default();
    for block in blocks {
        if !row.0.is_empty() && row.width() + SEPARATOR.len() + block.width() > width {
            rows.push(std::mem::take(&mut row));
        }
        row.join(block);
    }
    if !row.0.is_empty() {
        rows.push(row);
    }
    rows
}

fn terminal_width() -> Option<usize> {
    let columns = decimal_text(env::var("COLUMNS").ok()?.trim_matches(py_whitespace));
    if columns.is_empty() || !columns.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    columns
        .parse::<usize>()
        .unwrap_or(usize::MAX)
        .checked_sub(4)
        .filter(|width| *width > 0)
}

fn build_rows(cfg: &Config, source: Source<'_>, width: Option<usize>) -> Vec<Line> {
    let base_bar_width = cfg.values["_bar_width"]
        .as_i64()
        .map_or(BAR_WIDTH, |value| {
            value.clamp(MIN_BAR_WIDTH as i64, BAR_WIDTH as i64) as usize
        });
    let blocks = build_blocks(cfg, source, base_bar_width);
    let Some(width) = width.filter(|_| cfg.option("layout") != "single") else {
        return vec![block(blocks.into_iter().map(Some))];
    };
    let rows = pack(blocks, width);
    let reduction = rows
        .iter()
        .filter_map(|row| {
            let bars = row.plain().matches(['━', '╌']).count() / BAR_WIDTH;
            (bars > 0).then(|| row.width().saturating_sub(width).div_ceil(bars))
        })
        .max()
        .unwrap_or(0);
    if reduction == 0 {
        return rows;
    }
    let narrowed = BAR_WIDTH.saturating_sub(reduction).max(MIN_BAR_WIDTH);
    pack(build_blocks(cfg, source, narrowed), width)
}

/// The line with invented data, for the menu. The same code lays it out. `focus` names a
/// section that must be visible even if the invented project has nothing to say about it.
pub fn installed_sections(project: &Path) -> Vec<&'static str> {
    let project = project.to_string_lossy();
    let rig = rig::Rig::new(None, &project, env::home_dir().unwrap_or_default());
    let mut names = config::SECTIONS.to_vec();
    names.retain(|name| rig.section_installed(name));
    names
}

pub fn sample(
    cfg: &Config,
    shown: &[&str],
    width: usize,
    focus: &str,
) -> Vec<Vec<(String, Style)>> {
    let data = serde_json::json!({
        "model": {"display_name": "Opus 5"},
        "context_window": {"used_percentage": 17, "current_usage": {"input_tokens": 165_000}},
        "rate_limits": {
            "five_hour": {"used_percentage": 18}, "seven_day": {"used_percentage": 45},
        },
    });
    let source = |key: &str, bar: usize| {
        if !shown.contains(&key) {
            return None;
        }
        let mut line = Line::default();
        match key {
            "prompt" => {
                line.push("dev@laptop", "bold green");
                line.push(":", "");
                let cwd = cfg.option("path") == "cwd";
                line.push(
                    if cwd { "~/work/api/src" } else { "~/work/api" },
                    "bold blue",
                );
            }
            "model" => return render_model(&data),
            "context" => return render_context(&data, bar),
            "rate_limits" => return render_rate_limits(&data, bar),
            "codex" | "handoff" => line.push(key, "cyan"),
            "kimi" => line.push(key, "bold yellow"),
            "skills" => {
                line.push("skills:", "dim");
                line.push("G0", "dim");
                line.push(" ", "dim");
                line.push("L2", "cyan");
                line.push(" ", "dim");
                line.push("+6", "cyan");
            }
            "duration" => {
                line.push("⏱ ", "dim");
                line.push("8m", "magenta");
            }
            _ if key == focus => line.push(key, "white"),
            _ if cfg.option("disabled") == "grey" => line.push(key, "bright_black"),
            _ => return None,
        }
        Some(line)
    };
    build_rows(cfg, &source, Some(width))
        .into_iter()
        .map(|line| line.0)
        .collect()
}

pub fn render(data: &Value) -> String {
    let cwd = first_truthy(&[&data["cwd"], &data["workspace"]["current_dir"]])
        .map_or(Some("."), Value::as_str);
    let project = first_truthy(&[&data["workspace"]["project_dir"]]).map_or(cwd, Value::as_str);
    let Some(project) = project else {
        return String::new();
    };
    let cfg = config::load(Some(Path::new(project)), false);
    let rig = rig::Rig::new(cwd, project, env::home_dir().unwrap_or_default());
    let terminal = env::var_os("NO_COLOR").is_none();
    let dumb = matches!(
        env::var("TERM")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "dumb" | "unknown"
    );
    let has_lines = env::var("LINES").is_ok_and(|value| {
        let value = decimal_text(&value);
        !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit())
    });
    // Rich's dumb terminal uses its 80-column fallback unless LINES supplies
    // the other half of the console dimensions.
    let console_width = if terminal && dumb && !has_lines {
        80
    } else {
        9999
    };
    emit(
        build_rows(
            &cfg,
            &|key, bar| section(data, &cfg, &rig, key, bar),
            terminal_width(),
        ),
        terminal && !dumb,
        console_width,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn context_reports_rounded_percentage_and_adjacent_styles() {
        let data = json!({"context_window": {
            "used_percentage": "39.5",
            "context_window_size": 100000,
            "current_usage": {"input_tokens": 100, "cache_read_input_tokens": "٩٠٠"}
        }});
        let line = render_context(&data, 4).unwrap();
        assert_eq!(line.plain(), "ctx:━━╌╌ 40% · 1.0k");
        assert_eq!(
            emit(vec![line], true, 9999),
            "\x1b[2mctx:\x1b[0m\x1b[33m━━\x1b[0m\x1b[2m╌╌\x1b[0m\x1b[33m 40%\x1b[0m\x1b[2m · \x1b[0m\x1b[33m1.0k\x1b[0m"
        );
    }

    #[test]
    fn width_matches_rich_for_text_and_emoji_sequences() {
        for (text, width) in [
            ("曲", 2),
            ("🙂", 2),
            ("e\u{0301}", 1),
            ("⏱", 1),
            ("⏱\u{fe0f}", 2),
            ("👩‍💻", 2),
            ("a‍b", 1),
            ("لا", 2),
        ] {
            assert_eq!(cell_width(text), width, "{text}");
        }
    }

    #[test]
    fn layout_reduces_bars_once_without_splitting_blocks() {
        let data = json!({
            "model": {"id": "Claude Orb"},
            "context_window": {"used_percentage": 75},
            "rate_limits": {"five_hour": {"used_percentage": 25}}
        });
        let cfg = Config {
            values: json!({"sections": {"prompt": false, "handoff": false, "skills": false}}),
            layers: vec![],
        };
        let rig = rig::Rig::new(
            Some("."),
            ".",
            tempfile::tempdir().unwrap().path().to_owned(),
        );
        let rows = build_rows(
            &cfg,
            &|key, bar| section(&data, &cfg, &rig, key, bar),
            Some(40),
        );
        assert_eq!(
            emit(rows, false, 9999),
            "Orb\nctx:━━━━━━━━╌╌╌ 75% | 5h:━━━╌╌╌╌╌╌╌╌ 25%"
        );
    }

    #[test]
    fn dumb_terminal_console_preserves_the_reference_word_wrap() {
        let line = Line::label(&format!("{} tail", "x".repeat(78)), "cyan");
        assert_eq!(
            emit(vec![line], false, 80),
            format!("{} \ntail", "x".repeat(78))
        );
    }

    #[test]
    fn duration_stops_at_the_first_timestamp() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "bad\n{}\n{\"timestamp\":\"2026-01-01T12:34:56Z\"}\n{\"timestamp\":\"2026-01-01T12:40:56Z\"}\n").unwrap();
        assert_eq!(
            session_start(file.path()).unwrap().to_rfc3339(),
            "2026-01-01T12:34:56+00:00"
        );
    }
}
