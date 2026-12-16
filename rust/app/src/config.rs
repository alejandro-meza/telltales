//! The renderers and the CLI consume the same ordered YAML layers. Reads use
//! scalar resolution, while edits retain the user's original syntax tree.
use crate::storage::atomic;
use serde_json::{Value, json};
use serde_saphyr::options::DuplicateKeyPolicy;
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use yaml_edit::{Document, Mapping, ScalarStyle, ScalarValue};

pub const SECTIONS: &[&str] = &[
    "prompt",
    "model",
    "context",
    "rate_limits",
    "codex",
    "kimi",
    "kilo",
    "api",
    "cline",
    "lumo",
    "pi",
    "agy",
    "jev",
    "handoff",
    "skills",
    "duration",
];
pub const MCP_SECTIONS: &[&str] = &[
    "prompt",
    "model",
    "context",
    "rate_limits",
    "handoff",
    "skills",
    "mcp",
    "delegations",
    "goal",
    "tokens",
    "duration",
];

pub const OPTIONS: &[(&str, &[&str])] = &[
    ("layout", &["auto", "single"]),
    ("path", &["project", "cwd"]),
    ("disabled", &["hide", "grey"]),
];
const FILENAME: &str = "telltales.yaml";
const MAX_BYTES: u64 = 64 * 1024;
const HEADER: &str = "# telltales — section configuration
#
# Layers, lowest priority first. Each layer overrides only the keys it
# declares, so a project that turns one section off keeps your global
# preferences for the other eight.
#   1. telltales.yaml next to the script
#   2. ~/.claude/telltales.yaml            (your global preferences)
#   3. <project>/.claude/telltales.yaml    (this project only)
#   4. $TELLTALES_CONFIG                   (explicit override)
#
# Only `sections:` and the options beside it are read; anything else is
# ignored.
";

pub struct Config {
    pub values: Value,
    pub layers: Vec<Value>,
}

fn allowed(name: &str) -> Option<&'static [&'static str]> {
    OPTIONS
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, values)| *values)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

impl Config {
    pub fn enabled(&self, name: &str) -> bool {
        self.values["sections"].get(name).is_none_or(truthy)
    }

    pub fn option(&self, name: &str) -> &str {
        let value = self.values[name].as_str().unwrap_or_default();
        match allowed(name) {
            Some(options) if !options.contains(&value) => options[0],
            _ => value,
        }
    }

    pub fn source(&self, name: &str) -> &str {
        // An invalid option resets to the default even if a lower layer was valid.
        if allowed(name).is_some() && self.values[name] != self.option(name) {
            return "default";
        }
        self.layers
            .iter()
            .rev()
            .find(|layer| {
                layer["declares"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|k| k == name))
            })
            .and_then(|layer| layer["scope"].as_str())
            .unwrap_or("default")
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn target(project: Option<&Path>, codex: bool) -> PathBuf {
    let dir = if codex { ".codex" } else { ".claude" };
    let base = match project {
        Some(root) => root.join(dir),
        None => {
            let home = || env::home_dir().unwrap_or_default().join(dir);
            if codex {
                env_path("CODEX_HOME").unwrap_or_else(home)
            } else {
                home()
            }
        }
    };
    base.join(FILENAME)
}

pub fn load(project: Option<&Path>, codex: bool) -> Config {
    let mut paths = Vec::with_capacity(4);
    if let Ok(exe) = env::current_exe() {
        paths.push(("sibling", exe.with_file_name(FILENAME)));
    }
    paths.push(("home", target(None, codex)));
    if project.is_some() {
        paths.push(("project", target(project, codex)));
    }
    if let Some(path) = env_path("TELLTALES_CONFIG") {
        paths.push(("env", path));
    }
    resolve(paths, codex)
}

fn merge(base: &mut Value, update: Value) {
    match (base, update) {
        (Value::Object(map), Value::Object(entries)) => {
            for (key, value) in entries {
                merge(map.entry(key).or_insert(Value::Null), value);
            }
        }
        (target, value) => *target = value,
    }
}

fn resolve(paths: Vec<(&str, PathBuf)>, codex: bool) -> Config {
    let mut values = json!({"sections": {}});
    for &section in if codex { MCP_SECTIONS } else { SECTIONS } {
        values["sections"][section] = Value::Bool(section != "tokens");
    }
    for &(name, choices) in OPTIONS {
        values[name] = json!(choices[0]);
    }

    let mut layers = Vec::with_capacity(paths.len());
    for (scope, path) in paths {
        let mut declares = Vec::new();
        let layer = read(&path)
            .and_then(|s| parse(&s, false).ok())
            .filter(Value::is_object);
        let readable = layer.is_some();
        if let Some(layer) = layer {
            if let Some(sections) = layer["sections"].as_object() {
                declares.extend(sections.keys().cloned());
            }
            for &(name, _) in OPTIONS {
                if layer.get(name).is_some() {
                    declares.push(name.to_owned());
                }
            }
            if codex && layer.get("inventory_path").is_some() {
                declares.push("inventory_path".to_owned());
            }
            declares.sort();
            merge(&mut values, layer);
        }
        layers.push(json!({
            "scope": scope, "path": path.to_string_lossy(),
            "exists": path.exists(), "readable": readable, "declares": declares,
        }));
    }
    Config { values, layers }
}

fn read(path: &Path) -> Option<String> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= MAX_BYTES as usize).then_some(text)
}

// PyYAML reads YAML 1.1 booleans and the last occurrence of each key.
// ruamel.yaml edits with YAML 1.2 semantics and rejects duplicate keys.
fn parse(text: &str, editing: bool) -> Result<Value, String> {
    let options = serde_saphyr::options! {
        duplicate_keys: if editing { DuplicateKeyPolicy::Error } else { DuplicateKeyPolicy::LastWins },
        strict_booleans: editing,
        legacy_octal_numbers: !editing,
        reject_unsupported_tags: true,
    };
    serde_saphyr::from_str_with_options(text, options).map_err(|err| err.to_string())
}

/// Change a section (boolean) or an option (string), preserving unrelated
/// settings and comments. Return false without rewriting an unchanged file.
pub fn set(path: &Path, key: &str, value: &Value, codex: bool) -> Result<bool, String> {
    match value {
        Value::Bool(_) if SECTIONS.contains(&key) || MCP_SECTIONS.contains(&key) => (),
        Value::Bool(_) => return Err(format!("unknown section: {key}")),
        Value::String(s) => {
            let choices = allowed(key).ok_or_else(|| format!("unknown option: {key}"))?;
            if !choices.contains(&s.as_str()) {
                return Err(format!("{key} takes {}, not '{s}'", choices.join(" or ")));
            }
        }
        _ => return Err(format!("invalid setting: {key}")),
    }
    let existing = path.try_exists().map_err(|e| e.to_string())?;
    let input = if existing {
        read(path)
            .ok_or_else(|| format!("cannot read {} as a configuration file", path.display()))?
    } else {
        let header = if codex {
            HEADER.replace(".claude", ".codex").replace(
                "~/.codex/telltales.yaml            (your global preferences)",
                "$CODEX_HOME/telltales.yaml        (defaults to ~/.codex/telltales.yaml)",
            )
        } else {
            HEADER.to_owned()
        };
        format!("{header}\nsections: {{}}\n")
    };

    let mut expected = parse(&input, true)?;
    if !expected.is_object() {
        return Err(format!("{} is not a mapping", path.display()));
    }
    let doc = Document::from_str(&input).map_err(|e| e.to_string())?;
    let root = doc
        .as_mapping()
        .ok_or_else(|| format!("{} is not a mapping", path.display()))?;
    if let Some(enabled) = value.as_bool() {
        let sections = &mut expected["sections"];
        if !sections.is_object() {
            *sections = json!({});
        }
        if !sections[key].is_null() && truthy(&sections[key]) == enabled {
            return Ok(false);
        }
        sections[key] = value.clone();
        if let Some(mapping) = root.get_mapping("sections").filter(|m| !m.is_empty()) {
            mapping.set(key, enabled);
        } else {
            let mapping = Mapping::new();
            mapping.set(key, enabled);
            root.set("sections", mapping);
        }
    } else if let Some(option) = value.as_str() {
        if expected[key] == option {
            return Ok(false);
        }
        expected[key] = value.clone();
        let style = root
            .get(key)
            .and_then(|node| {
                node.as_scalar()
                    .map(|s| ScalarValue::from_scalar(s).style())
            })
            .unwrap_or(ScalarStyle::Plain);
        root.set(key, ScalarValue::with_style(option, style));
    }
    let output = doc.to_string();
    // Reject edits that would lose unrelated values through aliases or merges.
    if output.len() > MAX_BYTES as usize || parse(&output, true)? != expected {
        return Err(format!("cannot preserve settings in {}", path.display()));
    }
    atomic(path, output.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn defaults_are_ordered_and_scoped() {
        let cfg = resolve(vec![], false);
        let sections = cfg.values["sections"].as_object().unwrap();
        assert!(
            sections
                .keys()
                .map(String::as_str)
                .eq(SECTIONS.iter().copied())
        );
        assert!(
            SECTIONS
                .iter()
                .all(|s| cfg.enabled(s) && cfg.source(s) == "default")
        );
        assert_eq!(cfg.values.as_object().unwrap().len(), 4);
        let codex = resolve(vec![], true);
        assert_eq!(codex.values["sections"]["mcp"], true);
        assert_eq!(codex.values["sections"]["delegations"], true);
    }

    #[test]
    fn layers_merge_by_key_and_report_the_winning_source() {
        let dir = tempdir().unwrap();
        let mut paths = Vec::new();
        for (scope, yaml) in [
            ("sibling", "layout: single\nother: {a: 1}"),
            ("home", "sections: {skills: false, model: true}\npath: cwd"),
            (
                "project",
                "sections: {model: false}\npath: wrong\nother: {b: 2}",
            ),
            ("env", "sections: {model: true}\n"),
        ] {
            let p = dir.path().join(scope);
            fs::write(&p, yaml).unwrap();
            paths.push((scope, p));
        }
        let cfg = resolve(paths, false);
        assert_eq!(cfg.option("layout"), "single");
        assert_eq!(cfg.source("layout"), "sibling");
        assert_eq!(cfg.option("path"), "project");
        assert_eq!(cfg.source("path"), "default");
        assert!(!cfg.enabled("skills"));
        assert_eq!(cfg.source("skills"), "home");
        assert!(cfg.enabled("model"));
        assert_eq!(cfg.source("model"), "env");
        assert_eq!(cfg.values["other"], json!({"a": 1, "b": 2}));
        assert_eq!(
            cfg.layers[1]["declares"],
            json!(["model", "path", "skills"])
        );
    }

    #[test]
    fn malformed_non_mapping_and_oversized_layers_are_ignored() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(FILENAME);
        for input in [
            "",
            "[]",
            "sections: [oops",
            "path: !unknown cwd",
            &"x".repeat(65537),
        ] {
            fs::write(&path, input).unwrap();
            let cfg = resolve(vec![("env", path.clone())], false);
            assert!(cfg.enabled("skills"));
            assert_eq!(cfg.layers[0]["exists"], true);
            assert_eq!(cfg.layers[0]["readable"], false);
            assert!(set(&path, "skills", &json!(false), false).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), input);
        }
        fs::write(&path, format!("path: cwd\n#{}", "a".repeat(65536 - 11))).unwrap();
        assert_eq!(resolve(vec![("home", path)], false).option("path"), "cwd");
    }

    #[test]
    fn reading_and_editing_use_the_original_yaml_schemas() {
        let input = "sections: {model: off, skills: 'false', handoff: null, context: 0}";
        let layer = parse(input, false).unwrap();
        assert_eq!(layer["sections"]["model"], false);
        assert!(truthy(&layer["sections"]["skills"]));
        assert!(!truthy(&layer["sections"]["handoff"]));
        assert!(!truthy(&layer["sections"]["context"]));
        assert_eq!(parse(input, true).unwrap()["sections"]["model"], "off");
        let repeated = "path: cwd\npath: project\n";
        assert_eq!(parse(repeated, false).unwrap()["path"], "project");
        assert!(parse(repeated, true).is_err());
    }

    #[test]
    fn documented_new_files_match_python() {
        let dir = tempdir().unwrap();
        let path = target(Some(dir.path()), false);
        assert!(set(&path, "duration", &json!(false), false).unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{HEADER}\nsections:\n  duration: false\n")
        );
        let option_path = dir.path().join("opts.yaml");
        assert!(set(&option_path, "path", &json!("cwd"), false).unwrap());
        assert_eq!(
            fs::read_to_string(&option_path).unwrap(),
            format!("{HEADER}\nsections: {{}}\npath: cwd\n")
        );
        let codex = target(Some(dir.path()), true);
        assert!(set(&codex, "mcp", &json!(false), true).unwrap());
        assert!(
            fs::read_to_string(&codex)
                .unwrap()
                .contains(".codex/telltales.yaml")
        );
        let custom_codex = dir.path().join("custom-codex-home").join(FILENAME);
        assert!(set(&custom_codex, "mcp", &json!(false), true).unwrap());
        let custom_header = fs::read_to_string(custom_codex).unwrap();
        assert!(custom_header.contains("$CODEX_HOME/telltales.yaml"));
        assert!(custom_header.contains("<project>/.codex/telltales.yaml"));
        assert!(!custom_header.contains(".claude"));
        assert!(set(&path, "unknown", &json!(true), false).is_err());
        assert!(set(&path, "path", &json!("wrong"), false).is_err());
    }

    #[test]
    fn edits_preserve_comments_quotes_and_unrelated_settings() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        let input = "# title\nsections:\n  codex: true # plugin\n  duration: true # timing\npath: 'project' # quoted\n";
        fs::write(&path, input).unwrap();
        assert!(set(&path, "duration", &json!(false), false).unwrap());
        assert!(!set(&path, "duration", &json!(false), false).unwrap());
        assert!(set(&path, "path", &json!("cwd"), false).unwrap());
        assert!(!set(&path, "path", &json!("cwd"), false).unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            input
                .replace("duration: true", "duration: false")
                .replace("'project'", "'cwd'")
        );
    }

    #[test]
    fn flow_edits_keep_inline_comments_and_merge_keys() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(FILENAME);
        let input = "a: &a {model: false}\nsections: {<<: *a, codex: true} # note\n";
        fs::write(&path, input).unwrap();
        assert!(set(&path, "duration", &json!(false), false).unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            input.replace("true}", "true, duration: false}")
        );
        assert!(!resolve(vec![("home", path)], false).enabled("model"));
    }
}
