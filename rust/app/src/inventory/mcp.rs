use super::group;
use crate::common::printable;
use crate::provider;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub(super) fn entry(server: Value) -> Option<Value> {
    let name = server["name"].as_str()?;
    if name.is_empty() || name == "telltales-statusline" {
        return None;
    }
    let status = server["runtimeStatus"]
        .as_str()
        .filter(|status| {
            matches!(
                *status,
                "notStarted"
                    | "starting"
                    | "connected"
                    | "authenticationRequired"
                    | "failed"
                    | "cancelled"
                    | "disabled"
            )
        })
        .unwrap_or("unknown");
    let tool_error = server["toolsError"].is_string();
    let tools = if tool_error {
        None
    } else {
        server["tools"].as_object().map(Map::len)
    };
    let name: String = name.chars().filter(|c| printable(*c)).take(128).collect();
    Some(json!({"name": name, "status":status, "tools":tools, "toolError":tool_error}))
}

const MAX_VISIBLE: usize = 6;
const MAX_LABEL_BYTES: usize = 6;

fn alias(name: &str) -> Option<&'static str> {
    match name {
        "blender" => Some("bl"),
        "codex_apps" | "codex-apps" => Some("apps"),
        "github" => Some("gh"),
        "obsidian-vault" | "obsidian_vault" => Some("obs"),
        "rust-anything" | "rust_anything" => Some("rust"),
        _ => None,
    }
}

fn short_name(name: &str) -> String {
    let short: String = name
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .take(4)
        .map(|c| char::from(c.to_ascii_lowercase()))
        .collect();
    if short.is_empty() {
        "srv".into()
    } else {
        short
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Error,
    Connected,
    Catalog,
    Inactive,
    Unknown,
}

impl Status {
    fn of(entry: &Value) -> Self {
        if entry["toolError"].as_bool() == Some(true) {
            return Self::Error;
        }
        match entry["status"].as_str() {
            Some("failed" | "authenticationRequired") => Self::Error,
            Some("connected") => Self::Connected,
            Some("notStarted" | "cancelled" | "disabled" | "starting") => Self::Inactive,
            _ if entry["tools"].as_u64().is_some() => Self::Catalog,
            _ => Self::Unknown,
        }
    }

    fn badge(&self, mut label: String) -> Value {
        let color = match self {
            Self::Error => {
                label.push('!');
                "red"
            }
            Self::Connected => "green",
            Self::Catalog => "cyan",
            Self::Inactive => "status-metadata",
            Self::Unknown => "yellow",
        };
        provider::colored(label, color, false)
    }
}

pub(super) fn section(value: &Value) -> Option<Value> {
    let mut entries = value
        .as_array()?
        .iter()
        .filter_map(|entry| {
            let name = entry["name"].as_str()?;
            Some((name, alias(name), Status::of(entry)))
        })
        .collect::<Vec<_>>();
    // Reserve the well-known abbreviations before assigning custom server names.
    entries.sort_unstable_by(|a, b| (a.1.is_none(), a.0, &a.2).cmp(&(b.1.is_none(), b.0, &b.2)));
    let mut used = HashSet::new();
    let mut next_suffix = HashMap::new();
    let mut labels = entries
        .into_iter()
        .map(|(name, alias, status)| {
            let short = alias.map_or_else(|| short_name(name), str::to_owned);
            let mut label = short.clone();
            if !used.insert(label.clone()) {
                let suffix = next_suffix.entry(short.clone()).or_insert(2);
                loop {
                    let number = suffix.to_string();
                    let stem = short
                        .len()
                        .min(MAX_LABEL_BYTES.saturating_sub(number.len()));
                    label = format!("{}{number}", &short[..stem]);
                    *suffix += 1;
                    if used.insert(label.clone()) {
                        break;
                    }
                }
            }
            (name, label, status)
        })
        .collect::<Vec<_>>();
    labels.sort_unstable_by(|a, b| {
        (a.2 != Status::Error, a.0, &a.1).cmp(&(b.2 != Status::Error, b.0, &b.1))
    });

    let mut children = vec!["mcp:".into()];
    let hidden = labels.len().saturating_sub(MAX_VISIBLE);
    children.extend(
        labels
            .into_iter()
            .take(MAX_VISIBLE)
            .map(|(_, label, status)| status.badge(label)),
    );
    if hidden > 0 {
        children.push(provider::colored(
            format!("+{hidden}"),
            "status-metadata",
            false,
        ));
    } else if children.len() == 1 {
        children.push(provider::colored("0", "status-metadata", false));
    }
    Some(group(children))
}

fn mcp_summary(entries: &[Value]) -> Vec<(String, &'static str)> {
    let mut counts = [0u64; 6];
    let mut tools = None::<u64>;
    for entry in entries {
        let catalog_error = entry["toolError"].as_bool() == Some(true);
        let catalog = entry["tools"].as_u64().filter(|_| !catalog_error);
        if let Some(n) = catalog {
            tools = Some(tools.unwrap_or_default().saturating_add(n));
        }
        counts[4] += u64::from(catalog_error);
        counts[match entry["status"].as_str() {
            Some("connected") => 0,
            Some("failed" | "authenticationRequired") => 1,
            Some("starting" | "notStarted" | "cancelled" | "disabled") => 2,
            _ if catalog.is_some() => 3,
            _ if catalog_error => continue,
            _ => 5,
        }] += 1;
    }
    let mut summary = Vec::new();
    for (n, label, color) in [
        (counts[0], "connected", "cyan"),
        (counts[1], "error", "red"),
        (counts[2], "inactive", "status-metadata"),
        (counts[3], "catalog", "cyan"),
        (counts[4], "catalog error", "red"),
        (counts[5], "unknown", "yellow"),
    ] {
        if n > 0 {
            let plural = if n > 1 && matches!(label, "catalog" | "catalog error") {
                "s"
            } else {
                ""
            };
            summary.push((format!("{n} {label}{plural}"), color));
        }
    }
    if let Some(n) = tools {
        summary.push((
            tool_count(n),
            if n == 0 { "status-metadata" } else { "cyan" },
        ));
    }
    if summary.is_empty() {
        summary.push(("0 servers".into(), "status-metadata"));
    }
    summary
}

fn tool_count(n: u64) -> String {
    let unit = if n == 1 { "tool" } else { "tools" };
    format!("{n} {unit}")
}

pub(super) fn plain(value: &Value) -> String {
    use std::fmt::Write as _;

    let mut output = String::new();
    if let Some(servers) = value.as_array() {
        let summary = mcp_summary(servers)
            .into_iter()
            .map(|(text, _)| text)
            .collect::<Vec<_>>()
            .join(" · ");
        let _ = writeln!(output, "MCP: {summary}");
        for server in servers {
            let name = server["name"].as_str().unwrap_or_default();
            let status = server["status"].as_str().unwrap_or("unknown");
            let catalog = if server["toolError"].as_bool() == Some(true) {
                "catalog error".to_owned()
            } else {
                server["tools"]
                    .as_u64()
                    .map_or_else(|| "catalog unavailable".into(), tool_count)
            };
            let _ = writeln!(output, "  {name}: {status}; {catalog}");
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn badges(entries: &Value) -> Vec<(String, String)> {
        section(entries).unwrap()["children"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|node| {
                (
                    node["children"][0].as_str().unwrap().to_owned(),
                    node["props"]["color"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn footer_colors_runtime_and_tool_catalog_states() {
        let entries = json!([
            {"name":"blender","status":"connected","tools":4},
            {"name":"codex_apps","status":"unknown","tools":0},
            {"name":"github","status":"failed"},
            {"name":"obsidian-vault","status":"unknown"},
            {"name":"rust-anything","status":"disabled","tools":2},
            {"name":"bad-tools","status":"connected","toolError":true},
        ]);
        let actual = badges(&entries);
        let expected = [
            ("badt!", "red"),
            ("gh!", "red"),
            ("bl", "green"),
            ("apps", "cyan"),
            ("obs", "yellow"),
            ("rust", "status-metadata"),
        ];
        assert_eq!(
            actual
                .iter()
                .map(|(name, color)| (name.as_str(), color.as_str()))
                .collect::<Vec<_>>(),
            expected
        );
    }

    #[test]
    fn footer_abbreviates_collisions_and_limits_visible_servers() {
        let mut entries = json!([
            {"name":"zebra","status":"authenticationRequired"},
            {"name":"alphabet"},
            {"name":"alphanumeric"},
            {"name":"apps-duplicate"},
            {"name":"codex_apps"},
            {"name":"delta"},
            {"name":"foxtrot"}
        ]);
        let actual = badges(&entries);
        let names = actual
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["zebr!", "alph", "alph2", "apps2", "apps", "delt", "+1"]
        );
        assert!(names.iter().all(|label| label.len() <= MAX_LABEL_BYTES + 1));
        entries.as_array_mut().unwrap().reverse();
        assert_eq!(badges(&entries), actual);
        assert_eq!(badges(&json!([]))[0].0, "0");
    }

    #[test]
    fn mcp_summary_distinguishes_empty_catalog_errors_and_unknown() {
        let entries = json!([
            {"status":"connected","tools":0},
            {"status":"unknown","tools":0},
            {"status":"unknown","tools":7,"toolError":true},
            {"status":"unknown","tools":null},
            {"status":"failed","toolError":true},
            {"status":"disabled"},
        ]);
        let summary = mcp_summary(entries.as_array().unwrap());
        assert_eq!(
            summary
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<Vec<_>>(),
            [
                "1 connected",
                "1 error",
                "1 inactive",
                "1 catalog",
                "2 catalog errors",
                "1 unknown",
                "0 tools"
            ]
        );
        assert_eq!(mcp_summary(&[])[0].0, "0 servers");
        let tampered = json!([{"tools": u64::MAX}, {"tools": 2}]);
        assert_eq!(
            mcp_summary(tampered.as_array().unwrap())[1].0,
            tool_count(u64::MAX)
        );
    }
}
