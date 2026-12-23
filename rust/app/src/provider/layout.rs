//! Codex's root row receives the rendered footer width, which is absent from the
//! resource request. Keep sections independently wrappable in a stable order.
use super::{METADATA, colored, inline, row};
use serde_json::{Value, json};

pub(super) fn text(children: Vec<Value>, compact: bool) -> Value {
    let mut block = json!({"type": "text", "children": children});
    if compact {
        block["props"] = json!({"preserveWhitespace": true});
    }
    block
}

pub(super) fn render(
    mut sections: Vec<(&str, Value)>,
    wrap: &str,
    adaptive: bool,
    compact: bool,
) -> Value {
    if sections.is_empty() {
        return Value::Null;
    }
    if !adaptive {
        let blocks = sections
            .into_iter()
            .enumerate()
            .map(|(index, (_, section))| {
                if index == 0 {
                    section
                } else {
                    inline(vec![colored("|", METADATA, false), section], 1)
                }
            })
            .collect();
        return row(blocks, 1, wrap, compact);
    }

    sections.sort_by_key(|(kind, _)| match *kind {
        "prompt" => 0,
        "model" => 1,
        "context" => 2,
        "rate_limits" => 3,
        "tokens" => 4,
        "goal" => 5,
        "delegations" => 6,
        "handoff" => 7,
        "skills" => 8,
        "mcp" => 9,
        "duration" => 11,
        _ => 10,
    });
    let mut blocks = Vec::new();
    for (kind, mut section) in sections {
        match kind {
            "rate_limits" => {
                if let Value::Array(gauges) = section["children"].take() {
                    blocks.extend(gauges);
                }
            }
            "prompt" if section["type"] == "row" => {
                if let Value::Array(children) = section["children"].take() {
                    blocks.push(text(children, compact));
                }
            }
            "prompt" | "model" if compact => {
                // Codex can split an overlong word at grapheme boundaries in
                // preserved text, including a directory name without spaces.
                section["props"]["preserveWhitespace"] = json!(true);
                blocks.push(section);
            }
            "goal" | "delegations" | "skills" | "mcp" if section["type"] == "row" => {
                section["props"]["wrap"] = json!("wrap");
                if compact {
                    section["props"]["rowGap"] = json!(0);
                }
                blocks.push(section);
            }
            _ => blocks.push(section),
        }
    }
    row(blocks, 2, wrap, compact)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modern_auto_orders_sections_and_wraps_independent_quotas() {
        let identity = inline(
            vec![
                colored("你@host", "green", true),
                json!(":"),
                colored("/é/🧑‍💻", "blue", true),
            ],
            0,
        );
        let limits = vec![
            colored("5h", METADATA, false),
            colored("7d", METADATA, false),
        ];
        let agents = inline(vec![json!("agents:"), colored("2 完了", "green", false)], 1);
        let goal = inline(
            vec![
                colored("goal", METADATA, false),
                colored("active", "cyan", false),
            ],
            1,
        );
        for compact in [false, true] {
            let footer = render(
                vec![
                    ("prompt", identity.clone()),
                    ("context", colored("ctx", METADATA, false)),
                    ("rate_limits", row(limits.clone(), 1, "wrap", compact)),
                    ("goal", goal.clone()),
                    ("delegations", agents.clone()),
                ],
                "wrap",
                true,
                compact,
            );
            assert_eq!(footer["props"]["wrap"], "wrap");
            assert_eq!(footer["props"]["gap"], 2);
            assert_eq!(footer["props"]["rowGap"].as_u64(), compact.then_some(0));
            let blocks = footer["children"].as_array().unwrap();
            assert_eq!(blocks.len(), 6);
            assert_eq!(blocks[0]["children"], identity["children"]);
            assert_eq!(
                blocks[0]["props"]["preserveWhitespace"].as_bool(),
                compact.then_some(true)
            );
            assert_eq!(blocks[1]["children"][0], "ctx");
            assert_eq!(blocks[2..4], limits);
            assert_eq!(blocks[4]["children"], goal["children"]);
            assert_eq!(blocks[4]["props"]["wrap"], "wrap");
            assert_eq!(blocks[5]["props"]["wrap"], "wrap");
            assert_eq!(blocks[5]["children"][1]["children"][0], "2 完了");
        }
    }

    #[test]
    fn adaptive_orders_all_sections() {
        let names = [
            "future",
            "mcp",
            "skills",
            "handoff",
            "delegations",
            "goal",
            "duration",
            "tokens",
            "rate_limits",
            "context",
            "model",
            "prompt",
        ];
        let sections = names
            .into_iter()
            .map(|name| {
                let value = if name == "rate_limits" {
                    row(vec![json!("5h"), json!("7d")], 1, "wrap", false)
                } else {
                    json!(name)
                };
                (name, value)
            })
            .collect();
        let footer = render(sections, "wrap", true, false);
        assert_eq!(
            footer["children"],
            json!([
                "prompt",
                "model",
                "context",
                "5h",
                "7d",
                "tokens",
                "goal",
                "delegations",
                "handoff",
                "skills",
                "mcp",
                "future",
                "duration"
            ])
        );
    }

    #[test]
    fn single_and_legacy_footers_keep_the_original_separator_and_order() {
        for (wrap, compact) in [("nowrap", true), ("wrap", false)] {
            let prompt = colored("user", "green", true);
            let ctx = colored("ctx", "cyan", true);
            let footer = render(
                vec![("prompt", prompt.clone()), ("context", ctx.clone())],
                wrap,
                false,
                compact,
            );
            assert_eq!(
                footer,
                row(
                    vec![prompt, inline(vec![colored("|", METADATA, false), ctx], 1)],
                    1,
                    wrap,
                    compact
                )
            );
        }
    }
}
