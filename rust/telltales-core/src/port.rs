//! Shared value and formatting helpers ported from `telltales.py`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

fn marker(value: &Value) -> Option<(&str, &Value)> {
    let object = value.as_object()?;
    let (key, inner) = object.iter().next()?;
    let recognized = matches!(
        key.as_str(),
        "$bytes"
            | "$codepoints"
            | "$complex"
            | "$cycle"
            | "$date"
            | "$datetime"
            | "$decimal"
            | "$dict"
            | "$float"
            | "$fraction"
            | "$int"
            | "$num"
            | "$numpy"
            | "$object"
            | "$path"
            | "$range"
            | "$repr"
            | "$set"
            | "$time"
            | "$timedelta"
            | "$tuple"
            | "$undefined"
            | "$utf16"
            | "$uuid"
    );
    (object.len() == 1 && recognized).then_some((key.as_str(), inner))
}

fn mapping(value: &Value) -> bool {
    match marker(value) {
        Some(("$dict", _)) => true,
        Some(("$object", inner)) => inner.is_object(),
        Some(_) => false,
        None => value.is_object(),
    }
}

fn lookup<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match marker(value) {
        Some(("$object", inner)) => inner.get(key),
        Some(("$dict", inner)) => inner.as_array()?.iter().find_map(|pair| {
            (pair.get(0)?.as_str()? == key)
                .then(|| pair.get(1))
                .flatten()
        }),
        Some(_) => None,
        None => value.get(key),
    }
}

fn require_mapping(value: &Value) -> Result<(), String> {
    if mapping(value) {
        return Ok(());
    }
    let kind = match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => match marker(value) {
            Some(("$int", _)) => "int",
            Some(("$float", _)) => "float",
            Some(("$codepoints" | "$utf16", _)) => "str",
            Some((tag, _)) => tag.trim_start_matches('$'),
            None => "object",
        },
    };
    Err(format!(
        "AttributeError: '{kind}' object has no attribute 'get'"
    ))
}

pub fn option(cfg: Value, key: String) -> Result<String, String> {
    let (default, alternative) = match key.as_str() {
        "layout" => ("auto", "single"),
        "path" => ("project", "cwd"),
        "disabled" => ("hide", "grey"),
        _ => return Err(format!("KeyError: {key:?}")),
    };
    require_mapping(&cfg)?;
    let value = lookup(&cfg, &key).and_then(Value::as_str);
    Ok(if value == Some(alternative) {
        alternative
    } else {
        default
    }
    .to_owned())
}

pub fn enabled_sections(cfg: Value) -> Result<Value, String> {
    require_mapping(&cfg)?;
    Ok(lookup(&cfg, "sections")
        .filter(|sections| mapping(sections))
        .cloned()
        .unwrap_or_else(|| json!({})))
}

pub fn bar_width(cfg: Value) -> Result<i64, String> {
    require_mapping(&cfg)?;
    let width = lookup(&cfg, "_bar_width").unwrap_or(&Value::Null);
    if let Some(("$int", digits)) = marker(width)
        && let Some(digits) = digits.as_str()
    {
        return Ok(digits
            .parse::<i64>()
            .unwrap_or_else(|_| {
                if digits.starts_with('-') {
                    i64::MIN
                } else {
                    i64::MAX
                }
            })
            .clamp(4, 12));
    }
    Ok(width.as_i64().unwrap_or(12).clamp(4, 12))
}

pub fn color(pct: f64) -> &'static str {
    if pct < 40.0 {
        "green"
    } else if pct < 60.0 {
        "yellow"
    } else {
        "red"
    }
}

pub fn level_color(pct: f64) -> Result<String, String> {
    Ok(color(pct).to_owned())
}

// Python divides the two integers before rounding to a float. Use a 53-bit
// significand so casting a large token count cannot round it a second time.
fn token_ratio(n: i64, divisor: u128) -> f64 {
    let n = n as u128;
    let exponent = (n / divisor).ilog2();
    let shift = 52 - exponent;
    let scaled = n << shift;
    let quotient = scaled / divisor;
    let twice_remainder = (scaled % divisor) * 2;
    let round_up = twice_remainder > divisor || (twice_remainder == divisor && quotient % 2 == 1);
    (quotient + u128::from(round_up)) as f64 / ((1u64 << shift) as f64)
}

pub fn fmt_tokens(n: i64) -> Result<String, String> {
    Ok(if n >= 1_000_000 {
        format!("{:.1}M", token_ratio(n, 1_000_000))
    } else if n >= 10_000 {
        format!("{:.0}k", token_ratio(n, 1_000))
    } else if n >= 1_000 {
        format!("{:.1}k", token_ratio(n, 1_000))
    } else {
        n.to_string()
    })
}

pub fn fmt_duration(seconds: i64) -> Result<String, String> {
    let minutes = seconds / 60;
    Ok(if seconds < 60 {
        format!("{seconds}s")
    } else if minutes < 60 {
        format!("{minutes}m")
    } else {
        format!("{}h{:02}m", minutes / 60, minutes % 60)
    })
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64() != Some(0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        object_value @ Value::Object(value) => match marker(object_value) {
            Some(("$int", inner)) => inner.as_str() != Some("0"),
            Some(("$dict" | "$tuple" | "$set" | "$bytes", inner)) => {
                inner.as_array().is_some_and(|items| !items.is_empty())
            }
            _ => !value.is_empty(),
        },
    }
}

pub fn session_paths(data: Value) -> Result<Value, String> {
    require_mapping(&data)?;
    let workspace = lookup(&data, "workspace").filter(|value| mapping(value));
    let default = json!(".");
    let cwd = lookup(&data, "cwd")
        .filter(|value| truthy(value))
        .or_else(|| {
            workspace
                .and_then(|value| lookup(value, "current_dir"))
                .filter(|value| truthy(value))
        })
        .unwrap_or(&default);
    let project = workspace
        .and_then(|value| lookup(value, "project_dir"))
        .filter(|value| truthy(value))
        .unwrap_or(cwd);
    Ok(json!({"$tuple": [cwd, project]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_keeps_python_boundaries() {
        assert_eq!(fmt_tokens(10_500).as_deref(), Ok("10k"));
        assert_eq!(fmt_tokens(11_500).as_deref(), Ok("12k"));
        assert_eq!(fmt_tokens(999_999).as_deref(), Ok("1000k"));
        assert_eq!(fmt_duration(3_660).as_deref(), Ok("1h01m"));
        assert_eq!(color(f64::NAN), "red");
    }

    #[test]
    fn malformed_configuration_falls_back() {
        assert_eq!(bar_width(json!({"_bar_width": true})), Ok(12));
        assert_eq!(
            bar_width(json!({"_bar_width": {"$int": "-9223372036854775809"}})),
            Ok(4)
        );
        assert_eq!(
            option(json!({"layout": []}), "layout".into()).as_deref(),
            Ok("auto")
        );
        assert_eq!(enabled_sections(json!({"sections": []})), Ok(json!({})));
    }

    #[test]
    fn session_root_falls_back_to_the_effective_cwd() {
        assert_eq!(
            session_paths(
                json!({"cwd": "", "workspace": {"current_dir": "/tmp/work", "project_dir": false}})
            ),
            Ok(json!({"$tuple": ["/tmp/work", "/tmp/work"]}))
        );
    }
}
