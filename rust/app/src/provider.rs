//! The Codex status-line MCP resource and its newline-delimited stdio transport.
use crate::common::{self, printable};
use crate::{config, inventory};
use chrono::Utc;
use serde_json::{Value, json};
use std::env;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use uuid::{Uuid, Variant};

mod goal;
mod layout;
#[cfg(target_os = "linux")]
mod reload;
#[cfg(target_os = "linux")]
pub(crate) use reload::probe as reload_probe;

const RESOURCE_URI: &str = "ui://telltales/footer";
const STATE_KEY: &str = "com.openai/codex-statusline-state";
const MIME_TYPE: &str = "application/json";
const TOOL_NAME: &str = "statusline";
const METADATA: &str = "status-metadata";
const BAR_WIDTH: usize = 12;

fn label(value: &str, max_chars: usize) -> String {
    let bounded: String = value
        .chars()
        .take(max_chars)
        .map(|c| if printable(c) { c } else { ' ' })
        .collect();
    bounded.trim().to_owned()
}

pub(crate) fn project(cwd: &str) -> Option<PathBuf> {
    if !cwd.chars().all(printable) {
        return None;
    }
    let path = Path::new(cwd);
    if !path.is_absolute() || !path.is_dir() {
        return None;
    }
    let path: PathBuf = path.components().collect();
    #[cfg(unix)]
    let path = if cwd.starts_with("//") && !cwd.starts_with("///") {
        PathBuf::from(format!("/{}", path.display()))
    } else {
        path
    };
    let home = env::home_dir();
    let ours = |marker: PathBuf| ours(&marker, &path);
    let root = path
        .ancestors()
        .take_while(|root| home.as_deref() != Some(*root))
        .find(|root| {
            let codex = root.join(".codex");
            (ours(root.join(".git")) && root.join(".git").exists())
                || (ours(codex.clone())
                    && (codex.join("telltales.yaml").is_file()
                        || codex.join("telltales-inventory.json").is_file()
                        || codex.join("hooks/load_handoff.py").is_file()))
        })
        .unwrap_or(&path);
    Some(root.to_owned())
}

/// In a shared folder such as /tmp anyone can leave a marker for others.
#[cfg(unix)]
fn ours(marker: &Path, cwd: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let owner = |meta: std::io::Result<std::fs::Metadata>| meta.ok().map(|meta| meta.uid());
    let Some(marker) = owner(marker.symlink_metadata()) else {
        return false;
    };
    marker == 0
        || marker == rustix::process::geteuid().as_raw()
        || Some(marker) == owner(cwd.metadata())
}

#[cfg(not(unix))]
fn ours(_: &Path, _: &Path) -> bool {
    true
}

pub(crate) fn colored(text: impl Into<String>, color: &str, bold: bool) -> Value {
    let mut props = json!({"color": color});
    if bold {
        props["weight"] = json!("bold");
    }
    json!({"type": "text", "props": props, "children": [text.into()]})
}

fn row(children: Vec<Value>, gap: u8, wrap: &str, compact: bool) -> Value {
    let mut props = json!({"gap": gap, "wrap": wrap});
    if compact && wrap == "wrap" {
        props["rowGap"] = json!(0);
    }
    json!({"type": "row", "props": props, "children": children})
}

fn inline(children: Vec<Value>, gap: u8) -> Value {
    row(children, gap, "nowrap", false)
}

fn join_labels(first: String, second: String, separator: &str) -> String {
    [first, second]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(separator)
}

fn prompt(directory: &str) -> Option<Value> {
    let cwd = label(directory, 1024);
    if cwd.is_empty() {
        return None;
    }
    let path = colored(common::abbreviate(&cwd), "blue", true);
    let (user, host) = common::identity_parts();
    let identity = join_labels(label(&user, 128), label(&host, 128), "@");
    Some(if identity.is_empty() {
        path
    } else {
        inline(vec![colored(identity, "green", true), json!(":"), path], 0)
    })
}

fn model(model: &Value) -> Option<Value> {
    let display = join_labels(
        label(model["display_name"].as_str().unwrap_or_default(), 1024),
        label(model["reasoning_level"].as_str().unwrap_or_default(), 1024),
        " ",
    );
    (!display.is_empty()).then(|| colored(display, "cyan", true))
}

fn is_float(number: &str) -> bool {
    number.contains(['.', 'e', 'E'])
}

struct Percent {
    value: f64,
    display: String,
}

impl Percent {
    fn parse(value: &Value) -> Option<Self> {
        let number = value.as_number()?.to_string();
        if is_float(&number) {
            let parsed: f64 = number.parse().ok()?;
            if parsed.is_finite() && parsed >= 0.0 {
                let value = parsed.round_ties_even().abs();
                return Some(Self {
                    value,
                    display: format!("{value:.0}"),
                });
            }
        } else if let Ok(value) = number.parse::<i64>()
            && value >= 0
        {
            return Some(Self {
                value: value as f64,
                display: value.to_string(),
            });
        }
        None
    }

    fn color(&self) -> &'static str {
        common::level(self.value)
    }

    fn gauge(&self, label: &str, adaptive: bool, compact: bool) -> Value {
        let (filled, empty) = common::glyphs(self.value, BAR_WIDTH);
        let segments = vec![
            colored(format!("{label}:"), METADATA, false),
            colored(filled, self.color(), false),
            colored(empty, METADATA, false),
        ];
        let percentage = colored(format!("{}%", self.display), self.color(), false);
        if adaptive {
            row(
                vec![layout::text(segments, compact), percentage],
                1,
                "wrap",
                compact,
            )
        } else {
            inline(vec![inline(segments, 0), percentage], 1)
        }
    }
}

fn context(context: &Value, adaptive: bool, compact: bool) -> Option<Value> {
    let percent = Percent::parse(&context["used_percentage"])?;
    let gauge = percent.gauge("ctx", adaptive, compact);
    Some(match context["used_tokens"].as_i64().filter(|n| *n >= 0) {
        Some(tokens) => {
            let dot = colored("·", METADATA, false);
            let usage = colored(common::tokens(tokens), percent.color(), false);
            if adaptive {
                row(vec![gauge, inline(vec![dot, usage], 1)], 1, "wrap", compact)
            } else {
                inline(vec![gauge, dot, usage], 1)
            }
        }
        None => gauge,
    })
}

fn total_tokens(total: &Value) -> Option<Value> {
    // The cache counts are already included in total_input_tokens.
    let input = total["total_input_tokens"].as_i64().filter(|n| *n >= 0)?;
    let output = total["output_tokens"].as_i64().filter(|n| *n >= 0)?;
    let tokens = common::tokens(input.checked_add(output)?);
    Some(colored(format!("tokens:{tokens}"), "cyan", false))
}

fn rate_limits(account: &Value, wrap: &str, adaptive: bool, compact: bool) -> Option<Value> {
    let mut five_hours = None;
    let mut seven_days = None;
    for snapshot in account["rate_limits"].as_array()? {
        if snapshot["limit_id"] != "codex" {
            continue;
        }
        for key in ["primary_limit", "secondary_limit"] {
            let window = &snapshot[key];
            let minutes = window["window_minutes"].as_f64();
            let slot = match minutes {
                Some(300.0) => &mut five_hours,
                Some(10080.0) => &mut seven_days,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Percent::parse(&window["used_percent"]);
            }
        }
    }
    let gauges: Vec<_> = [(five_hours, "5h"), (seven_days, "7d")]
        .into_iter()
        .filter_map(|(percent, label)| Some(percent?.gauge(label, adaptive, compact)))
        .collect();
    (!gauges.is_empty()).then(|| row(gauges, 1, wrap, compact))
}

fn handoff(project: &Path, thread_id: Option<&str>) -> Option<Value> {
    let style = common::handoff(project, thread_id, true)?;
    Some(match style.strip_prefix("bold ") {
        Some(color) => colored("handoff", color, true),
        None => colored("handoff", style, false),
    })
}

fn duration(thread_id: &str, now_ms: i64) -> Option<Value> {
    if thread_id.len() != 36 {
        return None;
    }
    let uid = Uuid::parse_str(thread_id).ok()?;
    if uid.get_version_num() != 7
        || uid.get_variant() != Variant::RFC4122
        || !uid.to_string().eq_ignore_ascii_case(thread_id)
    {
        return None;
    }
    let elapsed_ms = now_ms.checked_sub((uid.as_u128() >> 80) as i64)?;
    (elapsed_ms >= 0).then(|| {
        inline(
            vec![
                colored("⏱", METADATA, false),
                colored(common::duration(elapsed_ms / 1000), "magenta", false),
            ],
            1,
        )
    })
}

fn render(state: &Value) -> Value {
    let cwd = state["thread"]["workspace"]["cwd"]
        .as_str()
        .unwrap_or_default();
    let project = project(cwd);
    let cfg = config::load(project.as_deref(), true);
    render_with_config(state, project, &cfg)
}

fn render_with_config(state: &Value, project: Option<PathBuf>, cfg: &config::Config) -> Value {
    let thread = &state["thread"];
    let thread_id = thread["id"].as_str();
    let cwd = thread["workspace"]["cwd"].as_str().unwrap_or_default();
    let directory = match &project {
        Some(root) if cfg.option("path") == "project" => root.to_string_lossy(),
        _ => cwd.into(),
    };
    let wrap = if cfg.option("layout") == "single" {
        "nowrap"
    } else {
        "wrap"
    };
    let compact = state["app"]["ui_extensions_version"]
        .as_number()
        .is_some_and(|version| {
            let version = version.to_string();
            !is_float(&version) && !version.starts_with('-') && version != "0"
        });

    let app = &state["app"];
    let live_snapshot = app["cli_version"].as_str().is_some_and(|v| !v.is_empty())
        && matches!(app["display_mode"].as_str(), Some("standard" | "raw"));
    let adaptive = wrap == "wrap" && (compact || live_snapshot);

    let mut blocks = Vec::new();
    let mut push = |kind, section| blocks.push((kind, section));

    if cfg.enabled("prompt")
        && let Some(section) = prompt(&directory)
    {
        push("prompt", section);
    }
    if cfg.enabled("model")
        && let Some(section) = model(&thread["model"])
    {
        push("model", section);
    }
    if cfg.enabled("context")
        && let Some(section) = context(&thread["usage"]["context"], adaptive, compact)
    {
        push("context", section);
    }
    if cfg.enabled("goal")
        && let Some(section) = goal::section(thread_id)
    {
        push("goal", section);
    }
    if cfg.enabled("tokens")
        && let Some(section) = total_tokens(&thread["usage"]["total"])
    {
        push("tokens", section);
    }
    if cfg.enabled("rate_limits")
        && let Some(section) = rate_limits(&state["account"], wrap, adaptive, compact)
    {
        push("rate_limits", section);
    }
    if let Some(project) = project.as_deref() {
        if cfg.enabled("handoff")
            && let Some(section) = handoff(project, thread_id)
        {
            push("handoff", section);
        }
        for (kind, section) in inventory::sections(project, thread_id, cfg) {
            push(kind, section);
        }
    }
    if cfg.enabled("duration")
        && let Some(section) = thread_id.and_then(|id| duration(id, Utc::now().timestamp_millis()))
    {
        push("duration", section);
    }
    layout::render(blocks, wrap, adaptive, compact)
}

fn respond(method: &str, params: &Value) -> Result<Value, (i32, &'static str)> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {}, "resources": {}},
            "serverInfo": {"name": "telltales-statusline", "version": env!("CARGO_PKG_VERSION")},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": [{
            "name": TOOL_NAME,
            "title": "Telltales",
            "description": "Render the current Codex chat status in the terminal footer.",
            "inputSchema": {"type": "object", "properties": {}},
            "_meta": {"openai/ui": {"entrypoints": [
                {"type": "statusline", "resourceUri": RESOURCE_URI}
            ]}},
        }]})),
        "tools/call" if params["name"] == TOOL_NAME => Ok(json!({
            "content": [
                {"type": "text", "text": format!("The status line resource is {RESOURCE_URI}.")}
            ],
        })),
        "tools/call" => Err((-32602, "Unknown tool")),
        "resources/list" => Ok(json!({
            "resources": [{"name": "footer", "uri": RESOURCE_URI, "mimeType": MIME_TYPE}],
        })),
        "resources/templates/list" => Ok(json!({"resourceTemplates": []})),
        "resources/read" if params["uri"] == RESOURCE_URI => {
            let tree = render(&params["_meta"][STATE_KEY]);
            Ok(json!({"contents": [
                {"uri": RESOURCE_URI, "mimeType": MIME_TYPE, "text": tree.to_string()}
            ]}))
        }
        "resources/read" => Err((-32602, "Unknown resource URI")),
        _ => Err((-32601, "Method not found")),
    }
}

fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn unicode_escape(bytes: &[u8]) -> Option<u16> {
    let digits = std::str::from_utf8(bytes.strip_prefix(b"\\u")?.get(..4)?).ok()?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

pub(crate) fn decode_request(line: &[u8]) -> serde_json::Result<Value> {
    let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    let error = match serde_json::from_slice(line) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    // Python accepts escaped lone surrogates. Use a nonprintable private-use
    // scalar so label truncation counts it and workspace lookup rejects it.
    // Its JSON decoder also accepts nonfinite constants, which are never
    // usable status fields or valid RPC IDs.
    let mut sanitized = Vec::with_capacity(line.len());
    let mut quoted = false;
    let mut remaining = line;
    while let Some(&byte) = remaining.first() {
        if byte == b'"' {
            quoted = !quoted;
        } else if quoted && byte == b'\\' {
            if let Some(unit @ 0xd800..=0xdfff) = unicode_escape(remaining) {
                if unit <= 0xdbff
                    && matches!(unicode_escape(&remaining[6..]), Some(0xdc00..=0xdfff))
                {
                    sanitized.extend_from_slice(&remaining[..12]);
                    remaining = &remaining[12..];
                } else {
                    sanitized.extend_from_slice(b"\\ue000");
                    remaining = &remaining[6..];
                }
                continue;
            }
            if remaining.len() >= 2 {
                sanitized.extend_from_slice(&remaining[..2]);
                remaining = &remaining[2..];
                continue;
            }
        } else if !quoted
            && let Some(token) = [b"NaN".as_slice(), b"Infinity", b"-Infinity"]
                .into_iter()
                .find(|token| remaining.starts_with(token))
        {
            sanitized.extend_from_slice(b"false");
            remaining = &remaining[token.len()..];
            continue;
        }
        sanitized.push(byte);
        remaining = &remaining[1..];
    }
    if sanitized == line {
        Err(error)
    } else {
        serde_json::from_slice(&sanitized)
    }
}

fn reply(line: &[u8]) -> Option<Value> {
    let Ok(request) = decode_request(line) else {
        return Some(rpc_error(&Value::Null, -32700, "Parse error"));
    };
    let id = &request["id"];
    let method = request["method"].as_str();
    let valid_id =
        id.is_string() || id.is_null() || id.as_number().is_some_and(|n| !is_float(&n.to_string()));
    let Some(method) = method.filter(|_| request["jsonrpc"] == "2.0" && valid_id) else {
        return Some(rpc_error(&Value::Null, -32600, "Invalid request"));
    };
    request.get("id")?;
    // Python renders the integer -0 canonically as 0.
    let zero = json!(0);
    let id = if id.as_i64() == Some(0) { &zero } else { id };

    let default = json!({});
    let params = request.get("params").unwrap_or(&default);
    if !params.is_object() {
        return Some(rpc_error(id, -32602, "Invalid parameters"));
    }
    Some(match respond(method, params) {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => rpc_error(id, code, message),
    })
}

fn ascii_string(output: &mut String, value: &str) {
    output.push('"');
    for c in value.chars() {
        match c {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\x08' => output.push_str("\\b"),
            '\x0c' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\x20'..='\x7e' => output.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(output, "\\u{unit:04x}");
                }
            }
        }
    }
    output.push('"');
}

fn ascii_json(output: &mut String, value: &Value) {
    match value {
        Value::String(value) => ascii_string(output, value),
        Value::Object(entries) => {
            output.push('{');
            for (index, (key, value)) in entries.iter().enumerate() {
                if index != 0 {
                    output.push_str(", ");
                }
                ascii_string(output, key);
                output.push_str(": ");
                ascii_json(output, value);
            }
            output.push('}');
        }
        Value::Array(entries) => {
            output.push('[');
            for (index, value) in entries.iter().enumerate() {
                if index != 0 {
                    output.push_str(", ");
                }
                ascii_json(output, value);
            }
            output.push(']');
        }
        _ => {
            let _ = write!(output, "{value}");
        }
    }
}

pub fn run() -> u8 {
    #[cfg(target_os = "linux")]
    if let Some((mut reload, mut input)) = reload::Reload::start() {
        return serve(&mut input, |input| reload.before_request(input));
    }
    serve(&mut io::stdin().lock(), |_| {})
}

fn serve<R: BufRead>(input: &mut R, mut before_request: impl FnMut(&mut R)) -> u8 {
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    let mut message = String::new();
    loop {
        before_request(input);
        if !matches!(input.read_until(b'\n', &mut line), Ok(1..)) {
            break;
        }
        if let Some(response) = reply(&line) {
            message.clear();
            ascii_json(&mut message, &response);
            if writeln!(output, "{message}")
                .and_then(|()| output.flush())
                .is_err()
            {
                break;
            }
        }
        line.clear();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_cache_marks_project_root_even_without_git_or_config() {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir(workspace.path().join(".git")).unwrap();
        let root = workspace.path().join("project");
        let cwd = root.join("src").join("example");
        std::fs::create_dir_all(&cwd).unwrap();
        assert_eq!(
            project(cwd.to_str().unwrap()).as_deref(),
            Some(workspace.path())
        );
        std::fs::create_dir(root.join(".codex")).unwrap();
        std::fs::write(root.join(".codex/telltales-inventory.json"), "{}").unwrap();
        assert_eq!(project(cwd.to_str().unwrap()), Some(root));
    }

    #[test]
    fn discovery_and_errors_match_the_stdio_format() {
        for (input, expected) in [
            (
                br#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}"#.as_slice(),
                concat!(
                    r#"{"jsonrpc": "2.0", "id": 0, "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}, "resources": {}}, "serverInfo": {"name": "telltales-statusline", "version": ""#,
                    env!("CARGO_PKG_VERSION"),
                    r#""}}}"#
                ),
            ),
            (
                br#"{"jsonrpc": "2.0", "id": 2, "method": "resources/list", "params": {}}"#,
                r#"{"jsonrpc": "2.0", "id": 2, "result": {"resources": [{"name": "footer", "uri": "ui://telltales/footer", "mimeType": "application/json"}]}}"#,
            ),
            (
                b"{bad json}",
                r#"{"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}}"#,
            ),
            (
                br#"{"jsonrpc":"2.0","id":-0,"method":"ping"}"#,
                r#"{"jsonrpc": "2.0", "id": 0, "result": {}}"#,
            ),
            (
                br#"{"jsonrpc":"2.0","id":12345678901234567890123456,"method":"ping"}"#,
                r#"{"jsonrpc": "2.0", "id": 12345678901234567890123456, "result": {}}"#,
            ),
        ] {
            let mut wire = String::new();
            ascii_json(&mut wire, &reply(input).unwrap());
            assert_eq!(wire, expected);
        }
        let tools = reply(br#"{"jsonrpc":"2.0","id":"catalog","method":"tools/list"}"#).unwrap();
        let tool = &tools["result"]["tools"][0];
        assert_eq!(tool["name"], "statusline");
        assert_eq!(
            tool["_meta"]["openai/ui"]["entrypoints"],
            json!([{"type": "statusline", "resourceUri": RESOURCE_URI}])
        );
        assert!(reply(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        for (line, code) in [
            (r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#, -32600),
            (r#"{"jsonrpc":"2.0","id":1.0,"method":"ping"}"#, -32600),
            (r#"{"jsonrpc":"2.0","id":NaN,"method":"ping"}"#, -32600),
            (
                r#"{"jsonrpc":"2.0","id":null,"method":"ping","params":null}"#,
                -32602,
            ),
            (r#"{"jsonrpc":"2.0","id":0,"method":"unknown"}"#, -32601),
        ] {
            assert_eq!(reply(line.as_bytes()).unwrap()["error"]["code"], code);
        }
    }

    #[test]
    fn labels_count_characters_and_the_outer_wire_is_ascii() {
        let raw = br#"{"display_name":"\ud800Mod\u00e8le\u00a0\ud83d\ude42\nname","reasoning_level":"\\u007f","ignored":NaN}"#;
        let model = model(&decode_request(raw).unwrap()).unwrap();
        assert_eq!(model["children"][0], "Modèle 🙂 name \\u007f");
        assert_eq!(label("🙂\u{e000}curved", 3), "🙂 c");
        let mut wire = String::new();
        ascii_json(&mut wire, &model);
        assert!(wire.is_ascii());
        assert!(wire.contains(r#"Mod\u00e8le \ud83d\ude42 name \\u007f"#));
        assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), model);
    }

    #[test]
    fn gauges_round_and_keep_the_first_valid_window_per_duration() {
        let account = json!({"rate_limits": [
            {"limit_id":"other","primary_limit":{"window_minutes":300,"used_percent":99}},
            {"limit_id":"codex","primary_limit":{"window_minutes":10080,"used_percent":108.5}},
            {"limit_id":"codex","primary_limit":{"window_minutes":300.0,"used_percent":0}},
            {"limit_id":"codex","primary_limit":{"window_minutes":300,"used_percent":90}},
        ]});
        let quotas = rate_limits(&account, "wrap", true, true).unwrap();
        assert_eq!(quotas["props"]["rowGap"], 0);
        assert_eq!(quotas["children"][0]["children"][1]["children"][0], "0%");
        assert_eq!(quotas["children"][1]["children"][1]["children"][0], "108%");
        let invalid = decode_request(b"18446744073709551616").unwrap();
        assert!(Percent::parse(&invalid).is_none());
        assert!(Percent::parse(&json!(true)).is_none());
    }

    #[test]
    fn codex_snapshots_use_adaptive_layout_with_or_without_version() {
        let mut state = json!({
            "thread": {
                "model": {"display_name": "模型"},
                "usage": {"context": {"used_percentage": 42}}
            },
        });
        let mut cfg = config::Config {
            values: json!({"layout": "auto"}),
            layers: vec![],
        };
        let legacy = render_with_config(&state, None, &cfg);
        assert_eq!(legacy["children"][0]["children"][0], "模型");
        assert_eq!(legacy["props"]["gap"], 1);

        state["app"] = json!({"cli_version": "0.177.4", "display_mode": "standard"});
        let unversioned = render_with_config(&state, None, &cfg);
        assert_eq!(unversioned["props"], json!({"gap":2,"wrap":"wrap"}));
        assert_eq!(
            unversioned["children"][1]["children"][1]["children"][0],
            "42%"
        );
        assert_eq!(unversioned["children"][0]["children"][0], "模型");
        assert!(!unversioned.to_string().contains("rowGap"));
        assert!(!unversioned.to_string().contains("preserveWhitespace"));

        state["app"]["ui_extensions_version"] = json!(1);
        let versioned = render_with_config(&state, None, &cfg);
        assert_eq!(versioned["props"]["rowGap"], 0);
        assert!(versioned.to_string().contains("preserveWhitespace"));

        cfg.values["layout"] = json!("single");
        let single = render_with_config(&state, None, &cfg);
        assert_eq!(single["props"], json!({"gap":1,"wrap":"nowrap"}));
        assert_eq!(single["children"], legacy["children"]);
    }

    #[test]
    fn adaptive_prompt_uses_selected_path_and_model_effort() {
        let state = json!({
            "app": {"ui_extensions_version": 1},
            "thread": {
                "workspace": {"cwd": "/tmp/telltales-project/subdir"},
                "model": {"display_name": "Codex", "reasoning_level": "high"},
                "usage": {"context": {"used_percentage": 42}}
            }
        });
        for (mode, expected) in [
            ("cwd", "/tmp/telltales-project/subdir"),
            ("project", "/tmp/telltales-project"),
        ] {
            let cfg = config::Config {
                values: json!({"layout": "auto", "path": mode, "sections": {"handoff": false, "skills": false, "mcp": false, "delegations": false}}),
                layers: vec![],
            };
            let footer =
                render_with_config(&state, Some(PathBuf::from("/tmp/telltales-project")), &cfg);
            let prompt = &footer["children"][0];
            let children = prompt["children"].as_array().unwrap();
            let path = children.last().unwrap();
            if path.is_object() {
                assert_eq!(path["children"][0], expected);
                assert_eq!(path["props"]["color"], "blue");
                assert_eq!(children[1], ":");
                assert_eq!(children[0]["props"]["color"], "green");
            } else {
                assert_eq!(path, expected);
                assert_eq!(prompt["props"]["color"], "blue");
            }
            assert_eq!(footer["children"][0]["props"]["preserveWhitespace"], true);
            assert_eq!(footer["children"][1]["children"][0], "Codex high");
            assert_eq!(footer["children"][2]["children"][1]["children"][0], "42%");
        }
    }

    #[test]
    fn thread_total_uses_input_and_output_once_and_rejects_invalid_values() {
        let mut total = json!({
            "total_input_tokens": 1700,
            "cache_read_input_tokens": 1000,
            "cache_write_input_tokens": 500,
            "other_input_tokens": 200,
            "output_tokens": 300,
        });
        let value = total_tokens(&total).unwrap();
        assert_eq!(
            value["children"][0],
            format!("tokens:{}", common::tokens(2000))
        );
        for invalid in [json!(null), json!(-1), json!(i64::MAX), json!(5.5)] {
            total["output_tokens"] = invalid;
            assert!(total_tokens(&total).is_none());
        }
    }

    #[test]
    fn adaptive_context_keeps_usage_marker_with_its_token_count() {
        let value = json!({"used_percentage": 42, "used_tokens": 1200});
        let section = context(&value, true, true).unwrap();
        assert_eq!(
            section["props"],
            json!({"gap": 1, "wrap": "wrap", "rowGap": 0})
        );
        let gauge = &section["children"][0];
        assert_eq!(gauge["props"]["wrap"], "wrap");
        assert_eq!(gauge["children"][0]["props"]["preserveWhitespace"], true);
        assert_eq!(gauge["children"][1]["children"][0], "42%");
        assert_eq!(section["children"][1]["props"]["wrap"], "nowrap");
        assert_eq!(section["children"][1]["children"][0]["children"][0], "·");

        let legacy = context(&value, false, false).unwrap();
        assert_eq!(legacy["props"]["wrap"], "nowrap");
        assert_eq!(legacy["children"][1]["children"][0], "·");
    }

    #[test]
    fn quota_labels_follow_the_window_even_when_only_a_week_is_available() {
        let mut account = json!({"rate_limits": [{
            "limit_id":"codex",
            "primary_limit":{"window_minutes":10080,"used_percent":52}
        }]});
        let quotas = rate_limits(&account, "wrap", true, true).unwrap();
        assert_eq!(quotas["children"].as_array().unwrap().len(), 1);
        assert_eq!(
            quotas["children"][0]["children"][0]["children"][0]["children"][0],
            "7d:"
        );
        assert_eq!(quotas["children"][0]["children"][1]["children"][0], "52%");

        account["rate_limits"][0]["secondary_limit"] =
            json!({"window_minutes":300,"used_percent":12});
        let quotas = rate_limits(&account, "wrap", true, true).unwrap();
        assert_eq!(quotas["children"].as_array().unwrap().len(), 2);
        assert_eq!(
            quotas["children"][0]["children"][0]["children"][0]["children"][0],
            "5h:"
        );
        assert_eq!(quotas["children"][0]["children"][1]["children"][0], "12%");
        assert_eq!(
            quotas["children"][1]["children"][0]["children"][0]["children"][0],
            "7d:"
        );
        assert_eq!(quotas["children"][1]["children"][1]["children"][0], "52%");
    }

    #[test]
    fn duration_uses_only_valid_nonfuture_v7_thread_ids() {
        let id = "017f22e2-79b0-7cc3-98c4-dc0c0c07398f";
        let created = 1_645_557_742_000;
        assert_eq!(
            duration(id, created).unwrap()["children"][1]["children"][0],
            "0s"
        );
        assert_eq!(
            duration(&id.to_uppercase(), created + 3_720_000).unwrap()["children"][1]["children"]
                [0],
            "1h02m",
        );
        assert!(duration(id, created - 1).is_none());
        assert!(duration(&id.replace("7cc3", "4cc3"), created).is_none());
        assert!(duration(&id.replace("98c4", "c8c4"), created).is_none());
    }
}
