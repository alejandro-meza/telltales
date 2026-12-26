//! Draws each page as rows of coloured text. No terminal access, so tests can read it.
use super::state::{Menu, Page, SCOPES, inventory_values, one_line};
use crate::claude;
use crate::common::abbreviate;
use crate::config::{self, Config};
use crate::storage::Registered;
use serde_json::Value;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    Text,
    Focus,
    On,
    Warn,
    Error,
    Muted,
    Rgb([u8; 3]),
    /// A colour of the status line itself, from docs/colors.md.
    Line(claude::Style),
}

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub color: Color,
    pub bold: bool,
}

pub type Row = Vec<Span>;

pub fn span(color: Color, text: impl Into<String>) -> Span {
    Span {
        text: text.into(),
        color,
        bold: false,
    }
}

fn bold(color: Color, text: impl Into<String>) -> Span {
    Span {
        bold: true,
        ..span(color, text)
    }
}

fn cells(row: &Row) -> usize {
    row.iter().map(|span| span.text.width()).sum()
}

fn pad(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(text.width())))
}

const LOGO: &str = include_str!("../../../../telltales_cli/logo/logo.txt");
/// The palette in `telltales_cli/logo`, as a gradient across the width.
const LOGO_COLORS: [[f32; 3]; 3] = [[15., 118., 110.], [79., 70., 229.], [202., 138., 4.]];

fn logo_color(column: usize, width: usize) -> [u8; 3] {
    let position = 2. * column as f32 / width.saturating_sub(1).max(1) as f32;
    let start = (position as usize).min(1);
    let mix = position - start as f32;
    std::array::from_fn(|i| {
        let (from, to) = (LOGO_COLORS[start][i], LOGO_COLORS[start + 1][i]);
        (from + (to - from) * mix).round() as u8
    })
}

/// (name of the tool, short name, what it offers)
fn tool(backend: &str) -> (&'static str, &'static str, &'static str) {
    match backend {
        "codex-mcp" => (
            "Codex CLI · custom footer",
            "Custom footer",
            "Bars, goal and agents, 11 sections",
        ),
        "codex-native" => (
            "Codex CLI · built-in items",
            "Built-in items",
            "Fixed preset, nothing to configure",
        ),
        _ => (
            "Claude Code",
            "Status line",
            "Bars, plugins and skills, 16 sections",
        ),
    }
}

fn about(key: &str, codex: bool) -> &'static str {
    match key {
        "prompt" => "user@host and the project path",
        "model" => "the active model",
        "context" => "how full the context window is",
        "rate_limits" if codex => "quota used in each window",
        "rate_limits" => "5-hour and weekly quota, on Pro and Max plans",
        "handoff" => "whether the saved session state is still fresh",
        "skills" => "skills available: global, local and from plugins",
        "duration" => "how long the session has been open",
        "jev" => "whether Jev can be asked, and its last decision",
        "goal" => "the thread goal and its token budget",
        "tokens" => "total tokens used by the thread",
        "mcp" => "state of each MCP server",
        "delegations" => "child threads by model and state",
        _ => "what the last delegated job did",
    }
}

fn effect(value: &str) -> &'static str {
    match value {
        "auto" => "Use as many rows as the terminal needs.",
        "single" => "Keep everything on one row.",
        "project" => "Keep the project root as you move between folders.",
        "cwd" => "Follow the current folder.",
        "hide" => "Leave out plugins that are disabled in this project.",
        "grey" => "Show them in grey.",
        "on" => "Codex is asked in the background as you work.",
        "off" => "No background questions to Codex.",
        _ => "This project follows the setting for all projects.",
    }
}

/// Everything a page needs to draw itself at a given width.
pub struct View<'a> {
    menu: &'a Menu<'a>,
    width: usize,
    cfg: Config,
}

/// The rows of the current page, and the one that has the focus.
pub fn draw(menu: &Menu<'_>, columns: usize) -> (Vec<Row>, usize) {
    let view = View {
        menu,
        width: columns.min(100).saturating_sub(1),
        cfg: menu.draft(),
    };
    let rows = match menu.page {
        Page::Home => view.home(),
        Page::Sections => view.sections(),
        Page::Options => view.options(),
        Page::Inventory => view.inventory(),
        Page::Files => view.files(),
        Page::Tool => view.tools(),
        Page::Install => view.install(),
        Page::Uninstall => view.uninstall(),
        Page::Discard => view.discard(),
    };
    let focus = rows
        .iter()
        .position(|row| row.iter().any(|span| span.text.contains('❯')))
        .unwrap_or(0);
    (rows, focus)
}

impl View<'_> {
    fn t(&self, text: &str) -> String {
        self.menu.t(text)
    }

    fn rule(&self, title: &str) -> Row {
        let head = if title.is_empty() {
            String::new()
        } else {
            format!("── {} ", self.t(title))
        };
        let rest = self.width.saturating_sub(1 + head.width());
        vec![span(Color::Muted, format!(" {head}{}", "─".repeat(rest)))]
    }

    fn pointer(&self, key: &str) -> Span {
        if key == self.menu.focus {
            bold(Color::Focus, " ❯ ")
        } else {
            span(Color::Text, "   ")
        }
    }

    fn row(&self, key: &str, label: &str, value: impl Into<String>) -> Row {
        let text = pad(&self.t(label), 21);
        let label = if key == self.menu.focus {
            bold(Color::Focus, text)
        } else {
            span(Color::Text, text)
        };
        vec![self.pointer(key), label, span(Color::Muted, value)]
    }

    fn help(&self, keys: &[(&str, &str)]) -> Row {
        let mut row = vec![span(Color::Text, " ")];
        for (key, text) in keys {
            row.push(bold(Color::Text, *key));
            row.push(span(Color::Muted, format!(" {text}   ")));
        }
        row
    }

    fn title(&self, name: &str) -> Row {
        vec![
            bold(Color::Text, format!(" {}", self.t(name))),
            span(
                Color::Muted,
                format!("  ·  {}", self.t(tool(self.menu.ctx.backend).0)),
            ),
        ]
    }

    /// The title and, at the right, where the changes go.
    fn editor_title(&self, name: &str) -> Row {
        let mut row = self.title(name);
        let mut right = vec![span(Color::Muted, format!("{} ", self.t("Save to")))];
        for (scope, global) in [("project", false), ("global", true)] {
            let name = self.t(scope);
            right.push(if global == self.menu.global {
                bold(Color::Focus, format!("[{name}]"))
            } else {
                span(Color::Muted, format!(" {name} "))
            });
        }
        let gap = self.width.saturating_sub(cells(&row) + cells(&right));
        row.push(span(Color::Text, " ".repeat(gap.max(2))));
        row.append(&mut right);
        row
    }

    fn notices(&self) -> Vec<Row> {
        self.menu
            .notice
            .iter()
            .map(|(color, text)| vec![span(*color, format!(" {text}"))])
            .collect()
    }

    // ── preview ──────────────────────────────────────────────────────────

    fn preview(&self) -> Vec<Row> {
        let width = self.width.saturating_sub(1);
        let (title, lines) = match self.menu.ctx.backend {
            "claude" => (
                "Preview · sample data",
                claude::sample(&self.cfg, width, self.menu.focus),
            ),
            "codex-mcp" => (
                "Preview · Codex decides the final look",
                codex_sample(&self.cfg, width),
            ),
            _ => (
                "Preview · Codex decides the final look",
                vec![vec![(
                    "laptop · ~/work/api · gpt high · 17% used · 5h 18% · weekly 45%".into(),
                    "",
                )]],
            ),
        };
        let mut rows = vec![self.rule(title)];
        for line in lines {
            let mut row = vec![span(Color::Text, " ")];
            row.extend(
                line.into_iter()
                    .map(|(text, style)| span(Color::Line(style), text)),
            );
            rows.push(row);
        }
        // Keep the page still while sections come and go.
        if self.menu.ctx.backend != "codex-native" {
            rows.resize(rows.len().max(4), Row::new());
        }
        rows
    }

    // ── pages ────────────────────────────────────────────────────────────

    fn state(&self) -> Row {
        let plan = match &self.menu.plan {
            Ok(plan) => plan,
            Err(_) => {
                return vec![bold(
                    Color::Error,
                    format!("✗ {}", self.t("Cannot read the settings")),
                )];
            }
        };
        let warn = |text: &str| vec![bold(Color::Warn, format!("▲ {}", self.t(text)))];
        match plan.state {
            Registered::No => warn("Not registered yet"),
            Registered::Foreign(_) => warn("Another tool is registered"),
            Registered::Outdated => warn("Registered by another version"),
            Registered::Yes if self.menu.turned_off => warn("Registered, but turned off in Codex"),
            Registered::Yes => vec![
                bold(Color::On, format!("● {}", self.t("Registered"))),
                span(Color::Muted, format!("  {}", self.menu.target())),
            ],
        }
    }

    fn header(&self) -> Vec<Row> {
        let side = [
            vec![
                bold(Color::Text, self.t(tool(self.menu.ctx.backend).0)),
                span(Color::Muted, format!("  {}", super::VERSION)),
            ],
            self.state(),
            vec![
                span(Color::Muted, format!("{}  ", self.t("Project"))),
                span(
                    Color::Text,
                    one_line(&abbreviate(&self.menu.ctx.project.to_string_lossy())),
                ),
            ],
        ];
        let logo = LOGO.lines().map(|line| {
            let width = line.chars().count();
            line.chars()
                .enumerate()
                .map(|(i, c)| bold(Color::Rgb(logo_color(i, width)), c))
                .collect::<Row>()
        });
        if self.width < 72 {
            // No room for the state beside the logo.
            return side
                .into_iter()
                .map(|mut row| {
                    row.insert(0, span(Color::Text, " "));
                    row
                })
                .collect();
        }
        logo.zip(side)
            .map(|(mut art, mut side)| {
                art.insert(0, span(Color::Text, " "));
                art.push(span(Color::Text, "  "));
                art.append(&mut side);
                art
            })
            .collect()
    }

    fn home(&self) -> Vec<Row> {
        let menu = self.menu;
        let items = menu.items();
        let host = if menu.ctx.backend == "claude" {
            "Claude Code"
        } else {
            "Codex"
        };
        let mut rows = vec![Row::new()];
        rows.extend(self.header());
        rows.push(Row::new());
        rows.extend(self.preview());
        rows.push(Row::new());
        if !menu.notice.is_empty() {
            rows.extend(self.notices());
            rows.push(Row::new());
        }
        let groups: [(&str, &[&str]); 4] = [
            ("Start here", &["install"]),
            ("Customize", &["sections", "options", "inventory"]),
            ("Setup", &["files", "tool", "language", "uninstall"]),
            ("", &["quit"]),
        ];
        for (title, keys) in groups {
            let keys: Vec<_> = keys.iter().filter(|key| items.contains(key)).collect();
            if keys.is_empty() {
                continue;
            }
            rows.push(self.rule(title));
            for key in keys {
                rows.push(match *key {
                    "install" if menu.registered() => self.row(
                        key,
                        "Update",
                        menu.lang.t("Point {0} to this copy", &[host]),
                    ),
                    "install" => self.row(
                        key,
                        "Install",
                        menu.lang.t("Show telltales in {0}", &[host]),
                    ),
                    "sections" => {
                        let all = menu.ctx.sections();
                        let on = all.iter().filter(|name| self.cfg.enabled(name)).count();
                        let count = [on.to_string(), all.len().to_string()];
                        let text = menu.lang.t("{0} of {1} on", &[&count[0], &count[1]]);
                        self.row(key, "Sections", text)
                    }
                    "options" => {
                        let values: Vec<_> = config::OPTIONS
                            .iter()
                            .map(|(name, _)| self.cfg.option(name))
                            .collect();
                        self.row(key, "Options", values.join(" · "))
                    }
                    "inventory" => self.row(
                        key,
                        "Inventory",
                        self.t("MCP servers and agents in the footer"),
                    ),
                    "files" => self.row(
                        key,
                        "Status and files",
                        self.t("Which file decides each value"),
                    ),
                    "tool" => self.row(key, "Switch tool", self.t(tool(menu.ctx.backend).0)),
                    "language" => self.row(key, "Language", menu.lang.name()),
                    "uninstall" => self.row(
                        key,
                        "Uninstall",
                        menu.lang.t("Take it out of {0}", &[&menu.target()]),
                    ),
                    _ => self.row(key, "Quit", ""),
                });
            }
        }
        rows.push(Row::new());
        rows.push(self.help(&[
            ("↑↓", &self.t("move")),
            ("Enter", &self.t("open")),
            ("L", menu.lang.other().name()),
            ("Esc", &self.t("quit")),
        ]));
        rows
    }

    fn source(&self, key: &str) -> String {
        match self.cfg.source(key) {
            "sibling" => self.t("executable"),
            "home" => self.t("global"),
            "env" => "$TELLTALES_CONFIG".into(),
            "project" => self.t("project"),
            _ => self.t("default"),
        }
    }

    fn section(&self, key: &str) -> Row {
        let on = self.menu.wanted(key, &self.cfg) == Value::Bool(true);
        let effective = self.cfg.enabled(key);
        let (color, note) = match (on, effective) {
            (false, true) => (Color::Warn, self.t("still on")),
            (true, false) => (Color::Warn, self.t("still off")),
            _ => (Color::Muted, self.source(key)),
        };
        let name = format!(" {key:<12}");
        vec![
            self.pointer(key),
            if on {
                span(Color::On, "[✓]")
            } else {
                span(Color::Muted, "[ ]")
            },
            if key == self.menu.focus {
                bold(Color::Focus, name)
            } else {
                span(if on { Color::Text } else { Color::Muted }, name)
            },
            bold(
                Color::Warn,
                if self.menu.is_pending(key) { "*" } else { " " },
            ),
            span(color, format!(" {note}")),
        ]
    }

    fn sections(&self) -> Vec<Row> {
        const HALF: usize = 39;
        let columns = self.menu.groups().map(|column| {
            let mut rows = Vec::new();
            for (title, keys) in column {
                let title = self.t(title);
                let line = "─".repeat(26usize.saturating_sub(title.width()));
                rows.push(vec![span(Color::Muted, format!("   ── {title} {line}"))]);
                rows.extend(keys.iter().map(|key| self.section(key)));
            }
            rows
        });
        let mut rows = vec![Row::new(), self.editor_title("Sections"), Row::new()];
        rows.extend(self.preview());
        rows.push(Row::new());
        let [left, right] = columns;
        if self.width < 2 * HALF - 1 {
            rows.extend(left);
            rows.extend(right);
        } else {
            for i in 0..left.len().max(right.len()) {
                let mut row = left.get(i).cloned().unwrap_or_default();
                row.push(span(
                    Color::Text,
                    " ".repeat(HALF.saturating_sub(cells(&row))),
                ));
                row.extend(right.get(i).cloned().unwrap_or_default());
                rows.push(row);
            }
        }
        let focus = self.menu.focus;
        rows.extend(self.footer(focus, about(focus, self.menu.ctx.codex())));
        rows.push(self.edit_help(&[("↑↓←→", "move"), ("Space", "on/off")]));
        rows
    }

    /// A line about the focused item, and any news.
    fn footer(&self, name: &str, text: &str) -> Vec<Row> {
        let mut rows = vec![
            self.rule(""),
            vec![
                bold(Color::Text, format!(" {name}")),
                span(Color::Muted, format!("  {}", self.t(text))),
            ],
        ];
        rows.extend(self.notices());
        if self.menu.notice.is_empty() {
            rows.push(Row::new());
        }
        rows
    }

    fn edit_help(&self, first: &[(&str, &str)]) -> Row {
        let save = match self.menu.pending.len() {
            0 => self.t("save"),
            n => self.menu.lang.t("save {0}", &[&n.to_string()]),
        };
        let first: Vec<_> = first
            .iter()
            .map(|(key, text)| {
                let key = if *key == "Space" {
                    self.t(key)
                } else {
                    (*key).to_owned()
                };
                (key, self.t(text))
            })
            .collect();
        let (scope, back) = (self.t("project/global"), self.t("back"));
        let mut keys: Vec<(&str, &str)> = first
            .iter()
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .collect();
        keys.extend([("Tab", &*scope), ("Enter", &*save), ("Esc", &*back)]);
        self.help(&keys)
    }

    fn choices(&self, key: &str, label: &str, values: &[&str], chosen: &str, width: usize) -> Row {
        let label = pad(label, width);
        let mut row = vec![
            self.pointer(key),
            if key == self.menu.focus {
                bold(Color::Focus, label)
            } else {
                span(Color::Text, label)
            },
        ];
        for value in values {
            row.push(if *value == chosen {
                bold(Color::On, pad(&format!("● {}", self.value(value)), 14))
            } else {
                span(Color::Muted, pad(&format!("○ {}", self.value(value)), 14))
            });
        }
        row
    }

    /// Option values stay as they are written in the file; inventory ones are words.
    fn value(&self, value: &str) -> String {
        if self.menu.page == Page::Inventory {
            self.t(value)
        } else {
            value.to_owned()
        }
    }

    fn options(&self) -> Vec<Row> {
        let mut rows = vec![Row::new(), self.editor_title("Options"), Row::new()];
        rows.extend(self.preview());
        rows.push(Row::new());
        rows.push(self.rule("Choose with ← →"));
        let mut help = "";
        for (key, values) in config::OPTIONS {
            let wanted = self.menu.wanted(key, &self.cfg);
            let wanted = wanted.as_str().unwrap_or_default();
            let mut row = self.choices(key, key, values, wanted, 11);
            row.push(bold(
                Color::Warn,
                if self.menu.is_pending(key) {
                    "* "
                } else {
                    "  "
                },
            ));
            row.push(if self.cfg.option(key) == wanted {
                span(Color::Muted, self.source(key))
            } else {
                span(Color::Warn, "$TELLTALES_CONFIG")
            });
            rows.push(row);
            if *key == self.menu.focus {
                help = values.iter().find(|v| **v == wanted).copied().unwrap_or("");
            }
        }
        rows.extend(self.footer(help, effect(help)));
        rows.push(self.edit_help(&[("↑↓", "move"), ("←→", "change")]));
        rows
    }

    fn inventory(&self) -> Vec<Row> {
        let mut rows = vec![
            Row::new(),
            self.title("Inventory"),
            Row::new(),
            self.rule("Choose with ← →"),
        ];
        for scope in SCOPES {
            let chosen = self.menu.inventory_value(scope);
            let label = self.t(scope);
            rows.push(self.choices(scope, &label, inventory_values(scope), chosen, 17));
        }
        let chosen = self.menu.inventory_value(self.menu.focus);
        rows.extend(self.footer(&self.t(chosen), effect(chosen)));
        rows.push(self.help(&[
            ("↑↓", &self.t("move")),
            ("←→", &self.t("change")),
            ("Esc", &self.t("back")),
        ]));
        rows
    }

    fn files(&self) -> Vec<Row> {
        let mut rows = vec![
            Row::new(),
            self.title("Status and files"),
            Row::new(),
            self.rule("Registration"),
        ];
        let mut state = vec![span(Color::Text, "   ")];
        state.extend(self.state());
        rows.push(state);
        if let Err(error) = &self.menu.plan {
            rows.push(vec![span(Color::Text, format!("     {}", one_line(error)))]);
        }
        if self.menu.ctx.backend != "codex-native" {
            rows.push(Row::new());
            rows.push(self.rule("Configuration · the lower one wins"));
            rows.push(vec![
                span(Color::Muted, "   ○ "),
                span(Color::Text, pad(&self.t("default"), 19)),
                span(Color::Muted, self.t("built in")),
            ]);
            for layer in &self.cfg.layers {
                rows.extend(self.layer(layer));
            }
        }
        rows.push(self.rule(""));
        rows.push(self.row("back", "Back", ""));
        rows.push(Row::new());
        rows.push(self.help(&[("Enter", &self.t("back"))]));
        rows
    }

    fn layer(&self, layer: &Value) -> Vec<Row> {
        let name = match layer["scope"].as_str().unwrap_or_default() {
            "sibling" => self.t("executable"),
            "home" => self.t("global"),
            "project" => self.t("project"),
            _ => "$TELLTALES_CONFIG".into(),
        };
        let path = one_line(&abbreviate(layer["path"].as_str().unwrap_or_default()));
        let exists = layer["exists"] == true;
        let broken = exists && layer["readable"] != true;
        let (color, mark) = match (exists, broken) {
            (_, true) => (Color::Error, "✗"),
            (true, _) => (Color::On, "●"),
            _ => (Color::Muted, "○"),
        };
        let mut rows = vec![vec![
            span(color, format!("   {mark} ")),
            span(Color::Text, pad(&name, 19)),
            span(Color::Muted, path),
        ]];
        let declares: Vec<_> = layer["declares"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(one_line)
            .collect();
        let indent = " ".repeat(24);
        if broken {
            let text = self.t("cannot be read, ignored");
            rows.push(vec![span(Color::Error, format!("{indent}{text}"))]);
        } else if !declares.is_empty() {
            let text = declares.join(", ");
            rows.push(vec![span(Color::Text, format!("{indent}{text}"))]);
        }
        rows
    }

    fn tools(&self) -> Vec<Row> {
        let mut rows = vec![
            Row::new(),
            vec![
                bold(Color::Text, format!(" {}", self.t("Switch tool"))),
                span(
                    Color::Muted,
                    format!("  ·  {}", self.t("which one do you want to configure?")),
                ),
            ],
            Row::new(),
        ];
        let project = self.menu.ctx.registration_project();
        let groups: [(&str, &[&str]); 2] = [
            ("Claude Code", &["claude"]),
            ("Codex CLI", &["codex-mcp", "codex-native"]),
        ];
        for (title, backends) in groups {
            rows.push(self.rule(title));
            for backend in backends {
                let (_, name, offers) = tool(backend);
                let mut row = self.row(backend, name, pad(&self.t(offers), 38));
                let registered = crate::storage::plan(backend, project)
                    .is_ok_and(|plan| matches!(plan.state, Registered::Yes | Registered::Outdated));
                row.push(if registered {
                    span(Color::On, format!("● {}", self.t("registered")))
                } else {
                    span(Color::Muted, format!("○ {}", self.t("not registered")))
                });
                rows.push(row);
            }
        }
        rows.push(Row::new());
        rows.push(self.help(&[
            ("↑↓", &self.t("move")),
            ("Enter", &self.t("choose")),
            ("Esc", &self.t("back")),
        ]));
        rows
    }

    fn field(&self, label: &str, color: Color, text: impl Into<String>) -> Row {
        vec![
            span(Color::Muted, format!("   {}", pad(&self.t(label), 10))),
            span(color, text),
        ]
    }

    fn confirm_help(&self) -> Row {
        self.help(&[
            ("↑↓", &self.t("move")),
            ("Enter", &self.t("confirm")),
            ("Esc", &self.t("back")),
        ])
    }

    fn install(&self) -> Vec<Row> {
        let label = if self.menu.registered() {
            "Update"
        } else {
            "Install"
        };
        let mut rows = vec![
            Row::new(),
            self.title(label),
            Row::new(),
            self.rule("What will change"),
        ];
        match &self.menu.plan {
            Err(error) => {
                rows.push(vec![span(Color::Error, format!(" ✗ {}", one_line(error)))]);
                let text = self.t("Fix the file and try again. Nothing was changed.");
                rows.push(vec![span(Color::Text, format!("   {text}"))]);
                rows.push(Row::new());
                rows.push(self.rule(""));
                rows.push(self.row("back", "Back", ""));
            }
            Ok(plan) => {
                rows.push(self.field("File", Color::Text, self.menu.target()));
                if let Registered::Foreign(current) = &plan.state {
                    rows.push(self.field("Now", Color::Text, one_line(current)));
                    rows.push(Row::new());
                    let text =
                        self.t("Another tool owns this status line. Nothing will be changed.");
                    rows.push(vec![bold(Color::Warn, format!(" ▲ {text}"))]);
                    rows.push(vec![span(
                        Color::Muted,
                        format!("   {}", self.t("To replace it on purpose:")),
                    )]);
                    let command = format!(
                        "   tell install --backend {} --force --write",
                        self.menu.ctx.backend
                    );
                    rows.push(vec![span(Color::Text, command)]);
                    rows.push(Row::new());
                    rows.push(self.rule(""));
                    rows.push(self.row("back", "Back", ""));
                } else {
                    let adds = format!("+ {}", one_line(&abbreviate(&plan.adds)));
                    rows.push(self.field("Adds", Color::On, adds));
                    let keeps = self.t("every other setting in the file");
                    rows.push(self.field("Keeps", Color::Text, keeps));
                    rows.push(Row::new());
                    rows.push(self.rule("Nothing is written until you confirm"));
                    rows.push(self.row("apply", label, ""));
                    rows.push(self.row("cancel", "Cancel", ""));
                }
            }
        }
        rows.push(Row::new());
        rows.extend(self.notices());
        rows.push(self.confirm_help());
        rows
    }

    fn uninstall(&self) -> Vec<Row> {
        let mut rows = vec![
            Row::new(),
            self.title("Uninstall"),
            Row::new(),
            self.rule("What will change"),
            self.field("File", Color::Text, self.menu.target()),
            self.field("Removes", Color::Error, "- telltales"),
            self.field("Keeps", Color::Text, self.t("your sections and options")),
            Row::new(),
            self.rule("Nothing is written until you confirm"),
            self.row("cancel", "Cancel", ""),
            self.row("apply", "Uninstall", ""),
            Row::new(),
        ];
        rows.extend(self.notices());
        rows.push(self.confirm_help());
        rows
    }

    fn discard(&self) -> Vec<Row> {
        let n = self.menu.pending.len();
        let text = if n == 1 {
            self.t("You have 1 unsaved change")
        } else {
            self.menu
                .lang
                .t("You have {0} unsaved changes", &[&n.to_string()])
        };
        vec![
            Row::new(),
            vec![bold(Color::Text, format!(" {text}"))],
            Row::new(),
            self.rule(""),
            self.row("keep", "Keep editing", ""),
            self.row("drop", "Discard", ""),
            Row::new(),
            self.help(&[("↑↓", &self.t("move")), ("Enter", &self.t("choose"))]),
        ]
    }
}

/// The Codex footer with invented data, in the order the provider uses.
fn codex_sample(cfg: &Config, width: usize) -> Vec<Vec<(String, claude::Style)>> {
    type Part = Vec<(String, claude::Style)>;
    let bar = |label: &str, full: usize, pct: &str, style: claude::Style| -> Part {
        vec![
            (label.into(), "dim"),
            ("━".repeat(full), style),
            ("╌".repeat(12 - full), "dim"),
            (pct.into(), style),
        ]
    };
    let mut parts: Vec<Part> = Vec::new();
    for key in [
        "prompt",
        "model",
        "context",
        "rate_limits",
        "tokens",
        "goal",
        "delegations",
        "handoff",
        "skills",
        "mcp",
        "duration",
    ] {
        if !cfg.enabled(key) {
            continue;
        }
        let one = |text: &str, style| vec![vec![(text.to_owned(), style)]];
        parts.extend(match key {
            "prompt" => vec![vec![
                ("dev@laptop".into(), "bold green"),
                (":".into(), ""),
                (
                    if cfg.option("path") == "cwd" {
                        "~/work/api/src".into()
                    } else {
                        "~/work/api".into()
                    },
                    "bold blue",
                ),
            ]],
            "model" => one("gpt high", "bold cyan"),
            "context" => vec![bar("ctx:", 5, " 42% · 112k", "yellow")],
            "rate_limits" => vec![
                bar("5h:", 2, " 18%", "green"),
                bar("7d:", 5, " 45%", "yellow"),
            ],
            "tokens" => one("1.2M tokens", "dim"),
            "goal" => one("goal active 18k/100k", "cyan"),
            "delegations" => one("agents: Sol×3 ●2 ✓1", "cyan"),
            "handoff" => one("handoff", "cyan"),
            "skills" => one("skills:23", "cyan"),
            "mcp" => one("mcp ●●●", "green"),
            _ => one("⏱ 8m", "dim"),
        });
    }
    let single = cfg.option("layout") == "single";
    let mut rows: Vec<Part> = Vec::new();
    let mut used = 0;
    for part in parts {
        let size: usize = part.iter().map(|(text, _)| text.width()).sum();
        let gap = if single { " | " } else { "  " };
        match rows.last_mut() {
            Some(row) if single || used + gap.len() + size <= width => {
                row.push((gap.into(), "dim"));
                row.extend(part);
                used += gap.len() + size;
            }
            _ => {
                rows.push(part);
                used = size;
            }
        }
    }
    rows
}
