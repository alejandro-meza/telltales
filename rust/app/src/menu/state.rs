//! What the menu knows and what each key does. Nothing here draws.
use super::super::{Context, label};
use super::text::{self, Lang};
use super::view::Color;
use crate::common::abbreviate;
use crate::storage::{self, Plan, Registered};
use crate::{config, inventory};
use console::Key;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Sections,
    Options,
    Inventory,
    Files,
    Tool,
    Install,
    Uninstall,
    Discard,
}

type Group = (&'static str, &'static [&'static str]);

/// Two columns of sections by topic.
pub const CLAUDE_GROUPS: [&[Group]; 2] = [
    &[
        ("Identity", &["prompt", "model"]),
        ("Session", &["context", "rate_limits"]),
        ("Project", &["handoff", "skills"]),
        ("Time", &["duration"]),
    ],
    &[(
        "Plugins",
        &[
            "codex", "kimi", "kilo", "api", "cline", "lumo", "pi", "agy", "jev",
        ],
    )],
];
pub const CODEX_GROUPS: [&[Group]; 2] = [
    &[
        ("Identity", &["prompt", "model"]),
        ("Session", &["context", "rate_limits", "goal", "tokens"]),
        ("Time", &["duration"]),
    ],
    &[
        ("Project", &["handoff", "skills"]),
        ("Codex", &["mcp", "delegations"]),
    ],
];
pub const SCOPES: [&str; 2] = ["this project", "all projects"];

pub struct Menu<'a> {
    pub ctx: &'a mut Context,
    pub lang: Lang,
    pub page: Page,
    pub focus: &'static str,
    pub global: bool,
    pub pending: Vec<(&'static str, Value)>,
    pub notice: Vec<(Color, String)>,
    /// Told again in the normal screen when the menu closes.
    pub written: Vec<String>,
    pub plan: Result<Plan, String>,
    pub turned_off: bool,
    pub inventory: (Option<bool>, bool),
    pub done: bool,
    /// The sections of tools that are installed. The rest stay out of the menu.
    pub shown: Vec<&'static str>,
    /// Set while a slow action is about to run, so the screen can say so first.
    pub waiting: Option<(&'static str, bool)>,
    home_focus: Option<&'static str>,
    back_to: Page,
}

impl<'a> Menu<'a> {
    pub fn new(ctx: &'a mut Context, lang: Lang) -> Self {
        let mut menu = Self {
            shown: ctx.installed_sections(),
            ctx,
            lang,
            page: Page::Home,
            focus: "",
            global: false,
            pending: Vec::new(),
            notice: Vec::new(),
            written: Vec::new(),
            plan: Err(String::new()),
            turned_off: false,
            inventory: (None, false),
            done: false,
            waiting: None,
            home_focus: None,
            back_to: Page::Home,
        };
        menu.go(Page::Home);
        menu
    }

    pub fn t(&self, text: &str) -> String {
        self.lang.t(text, &[])
    }

    // ── what is on disk ──────────────────────────────────────────────────

    fn refresh(&mut self) {
        let project = self.ctx.registration_project();
        self.plan = storage::plan(self.ctx.backend, project);
        self.turned_off = self.ctx.codex()
            && self.registered()
            && storage::status(self.ctx.backend, project).is_ok_and(|s| s["enabled"] == false);
        if self.ctx.codex() {
            self.inventory = inventory::preferences(&self.ctx.project);
        }
    }

    pub fn registered(&self) -> bool {
        matches!(&self.plan, Ok(plan) if matches!(plan.state, Registered::Yes | Registered::Outdated))
    }

    pub fn target(&self) -> String {
        self.plan
            .as_ref()
            .map(|plan| abbreviate(&plan.path.to_string_lossy()))
            .unwrap_or_default()
    }

    pub fn scope(&self) -> &'static str {
        if self.global { "home" } else { "project" }
    }

    fn config_path(&self) -> std::path::PathBuf {
        config::target(
            (!self.global).then_some(&self.ctx.project),
            self.ctx.codex(),
        )
    }

    /// The configuration once the pending changes are saved.
    pub fn draft(&self) -> config::Config {
        let draft = config::Draft {
            scope: self.scope(),
            changes: &self.pending,
        };
        config::load_draft(Some(&self.ctx.project), self.ctx.codex(), Some(draft))
    }

    pub fn is_pending(&self, key: &str) -> bool {
        self.pending.iter().any(|(k, _)| *k == key)
    }

    /// What the person asked for, even if another file wins in the end.
    pub fn wanted(&self, key: &str, cfg: &config::Config) -> Value {
        self.pending
            .iter()
            .find(|(k, _)| *k == key)
            .map_or_else(|| setting(cfg, key), |(_, value)| value.clone())
    }

    fn change(&mut self, key: &'static str, value: Value) {
        self.notice.clear();
        self.pending.retain(|(k, _)| *k != key);
        if value != setting(&self.ctx.load(), key) {
            self.pending.push((key, value));
        }
    }

    fn save(&mut self) {
        if self.pending.is_empty() {
            self.notice = vec![(Color::Muted, self.t("Nothing to save."))];
            return;
        }
        let path = self.config_path();
        let owner = (!self.global).then_some(self.ctx.project.as_path());
        let changed = match config::set_all(&path, &self.pending, self.ctx.codex(), owner) {
            Ok(changed) => changed,
            Err(error) => {
                self.notice = vec![
                    (Color::Error, format!("✗ {}", one_line(&error))),
                    (
                        Color::Text,
                        self.t("Nothing was saved. Your changes are still here."),
                    ),
                ];
                return;
            }
        };
        let place = abbreviate(&path.to_string_lossy());
        self.notice = if changed == 0 {
            vec![(Color::Muted, self.t("Nothing to save."))]
        } else {
            let text = if changed == 1 {
                "Saved 1 change to {0}"
            } else {
                "Saved {1} changes to {0}"
            };
            let done = self.lang.t(text, &[&place, &changed.to_string()]);
            self.written.push(done.clone());
            vec![(Color::On, format!("✓ {done}"))]
        };
        let cfg = self.ctx.load();
        for (key, value) in std::mem::take(&mut self.pending) {
            let actual = setting(&cfg, key);
            if actual != value {
                let word = match &actual {
                    Value::Bool(on) => self.t(if *on { "on" } else { "off" }),
                    other => other.as_str().unwrap_or_default().to_owned(),
                };
                let winner = label(cfg.source(key));
                let text = self.lang.t(
                    "{0} is still {1}: {2} wins over this file",
                    &[key, &word, winner],
                );
                self.notice.push((Color::Warn, format!("! {text}")));
            }
        }
    }

    // ── moving around ────────────────────────────────────────────────────

    /// The groups without the sections, or the titles, that have nothing installed.
    pub fn groups(&self) -> [Vec<(&'static str, Vec<&'static str>)>; 2] {
        let groups = if self.ctx.codex() {
            CODEX_GROUPS
        } else {
            CLAUDE_GROUPS
        };
        groups.map(|column| {
            column
                .iter()
                .map(|(title, names)| {
                    let mut names = names.to_vec();
                    names.retain(|name| self.shown.contains(name));
                    (*title, names)
                })
                .filter(|(_, names)| !names.is_empty())
                .collect()
        })
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        if matches!(
            page,
            Page::Home | Page::Files | Page::Install | Page::Uninstall
        ) {
            self.refresh();
        }
        let items = self.items();
        self.focus = match page {
            Page::Home => {
                let first = if self.registered() {
                    "sections"
                } else {
                    "install"
                };
                self.home_focus
                    .into_iter()
                    .chain([first])
                    .find(|key| items.contains(key))
                    .unwrap_or(items[0])
            }
            Page::Tool => self.ctx.backend,
            _ => items[0],
        };
    }

    pub fn items(&self) -> Vec<&'static str> {
        match self.page {
            Page::Home => {
                let mut items = Vec::new();
                let state = self.plan.as_ref().ok().map(|plan| &plan.state);
                if state != Some(&Registered::Yes) {
                    items.push("install");
                }
                if self.ctx.backend != "codex-native" {
                    items.extend(["sections", "options"]);
                }
                if self.ctx.codex() {
                    items.push("inventory");
                }
                items.extend(["files", "tool", "language"]);
                if self.registered() {
                    items.push("uninstall");
                }
                items.push("quit");
                items
            }
            Page::Sections => self
                .groups()
                .into_iter()
                .flatten()
                .flat_map(|(_, names)| names)
                .collect(),
            Page::Options => config::OPTIONS.iter().map(|(key, _)| *key).collect(),
            Page::Inventory => SCOPES.to_vec(),
            Page::Files => vec!["back"],
            Page::Tool => vec!["claude", "codex-mcp", "codex-native"],
            Page::Install => match &self.plan {
                Ok(plan) if !matches!(plan.state, Registered::Foreign(_)) => {
                    vec!["apply", "cancel"]
                }
                _ => vec!["back"],
            },
            Page::Uninstall => vec!["cancel", "apply"],
            Page::Discard => vec!["keep", "drop"],
        }
    }

    fn step(&mut self, by: isize) {
        let items = self.items();
        let at = items.iter().position(|i| *i == self.focus).unwrap_or(0) as isize;
        self.focus = items[(at + by).rem_euclid(items.len() as isize) as usize];
    }

    fn side(&mut self, by: isize) {
        let turn = |values: &[&'static str], current: &str| {
            let at = values.iter().position(|v| *v == current).unwrap_or(0) as isize;
            values[(at + by).rem_euclid(values.len() as isize) as usize]
        };
        match self.page {
            Page::Options => {
                let Some(&(key, values)) = config::OPTIONS.iter().find(|(k, _)| *k == self.focus)
                else {
                    return;
                };
                let current = self.wanted(key, &self.ctx.load());
                let next = turn(values, current.as_str().unwrap_or_default());
                self.change(key, next.into());
            }
            Page::Inventory => {
                let values = inventory_values(self.focus);
                let next = turn(values, self.inventory_value(self.focus));
                self.set_inventory(next);
            }
            Page::Sections => {
                let columns = self.groups().map(|column| {
                    column
                        .into_iter()
                        .flat_map(|(_, names)| names)
                        .collect::<Vec<_>>()
                });
                let here = usize::from(!columns[0].contains(&self.focus));
                let at = columns[here].iter().position(|k| *k == self.focus);
                let other = &columns[1 - here];
                if let Some(last) = other.len().checked_sub(1) {
                    self.focus = other[at.unwrap_or(0).min(last)];
                }
            }
            _ => {}
        }
    }

    // ── keys ─────────────────────────────────────────────────────────────

    pub fn press(&mut self, key: Key) {
        match key {
            Key::CtrlC => self.done = true,
            Key::ArrowUp | Key::Char('k') => self.step(-1),
            Key::ArrowDown | Key::Char('j') => self.step(1),
            Key::ArrowLeft | Key::Char('h') => self.side(-1),
            Key::ArrowRight => self.side(1),
            Key::Home => self.focus = self.items()[0],
            Key::End => self.focus = self.items().last().copied().unwrap_or(self.focus),
            Key::Char('l' | 'L') if self.page == Page::Home => self.switch_language(),
            Key::Char('l') => self.side(1),
            Key::Tab if matches!(self.page, Page::Sections | Page::Options) => {
                self.global = !self.global;
                self.notice.clear();
            }
            Key::Char(' ') => match self.page {
                Page::Sections => {
                    let on = self.wanted(self.focus, &self.ctx.load()) == Value::Bool(true);
                    self.change(self.focus, Value::Bool(!on));
                }
                Page::Options | Page::Inventory => self.side(1),
                _ => self.enter(),
            },
            Key::Enter => self.enter(),
            Key::Escape | Key::Char('q') => self.back(),
            _ => {}
        }
    }

    fn enter(&mut self) {
        match (self.page, self.focus) {
            (Page::Home, focus) => {
                self.home_focus = Some(focus);
                self.notice.clear();
                match focus {
                    "install" => self.go(Page::Install),
                    "sections" => self.go(Page::Sections),
                    "options" => self.go(Page::Options),
                    "inventory" => self.go(Page::Inventory),
                    "files" => self.go(Page::Files),
                    "tool" => self.go(Page::Tool),
                    "language" => self.switch_language(),
                    "uninstall" => self.go(Page::Uninstall),
                    _ => self.done = true,
                }
            }
            (Page::Sections | Page::Options, _) => self.save(),
            (Page::Inventory, _) => self.side(1),
            (Page::Tool, tool) => {
                self.ctx.backend = tool;
                self.shown = self.ctx.installed_sections();
                self.home_focus = None;
                self.go(Page::Home);
            }
            (Page::Install, "apply") => self.register(true),
            (Page::Uninstall, "apply") => self.register(false),
            (Page::Discard, "drop") => {
                self.pending.clear();
                self.go(Page::Home);
            }
            (Page::Discard, _) => self.go(self.back_to),
            _ => self.go(Page::Home),
        }
    }

    fn back(&mut self) {
        match self.page {
            Page::Home => self.done = true,
            Page::Discard => self.go(self.back_to),
            _ if !self.pending.is_empty() => {
                self.back_to = self.page;
                self.go(Page::Discard);
            }
            _ => {
                self.notice.clear();
                self.go(Page::Home);
            }
        }
    }

    fn switch_language(&mut self) {
        self.lang = self.lang.other();
        self.notice.clear();
        // With TELLTALES_LANG set the choice lasts until the menu closes.
        if text::override_lang().is_none()
            && let Err(error) = text::save(self.lang)
        {
            self.notice = vec![(Color::Warn, format!("! {}", one_line(&error)))];
        }
    }

    fn register(&mut self, install: bool) {
        let target = self.target();
        let result = storage::registration(
            self.ctx.backend,
            self.ctx.registration_project(),
            install,
            false,
            true,
        );
        match result {
            Ok(_) => {
                let text = if install {
                    "Registered in {0}"
                } else {
                    "Removed from {0}"
                };
                let done = self.lang.t(text, &[&target]);
                self.written.push(done.clone());
                self.notice = vec![(Color::On, format!("✓ {done}"))];
                if install && self.ctx.codex() {
                    let next = self.t("In Codex, open /statusline and choose Telltales.");
                    self.written.push(next.clone());
                    self.notice.push((Color::Text, format!("  {next}")));
                }
                self.home_focus = None;
                self.go(Page::Home);
            }
            Err(error) => {
                self.go(if install {
                    Page::Install
                } else {
                    Page::Uninstall
                });
                self.notice = vec![(Color::Error, format!("✗ {}", one_line(&error)))];
            }
        }
    }

    // ── inventory ────────────────────────────────────────────────────────

    pub fn inventory_value(&self, scope: &str) -> &'static str {
        match (scope == SCOPES[0], self.inventory) {
            (true, (None, _)) => "follow all",
            (true, (Some(true), _)) | (false, (_, true)) => "on",
            _ => "off",
        }
    }

    fn set_inventory(&mut self, value: &'static str) {
        let project = self.focus == SCOPES[0];
        if project && value == "on" {
            self.waiting = Some((self.focus, true));
            self.notice = vec![(
                Color::Muted,
                self.t("Asking Codex, this can take a few seconds…"),
            )];
            return;
        }
        let result = if project {
            let own = (value == "off").then_some(false);
            inventory::set_project(&self.ctx.project, own)
        } else {
            inventory::set_global(value == "on")
        };
        self.report_inventory(result);
    }

    /// Run the slow action announced in the last frame.
    pub fn work(&mut self) {
        if self.waiting.take().is_some() {
            let result = inventory::set_project(&self.ctx.project, Some(true));
            self.report_inventory(result);
        }
    }

    fn report_inventory(&mut self, result: Result<(), String>) {
        self.refresh();
        self.notice = match result {
            Ok(()) => {
                let done = self.t("Inventory updated");
                if !self.written.contains(&done) {
                    self.written.push(done.clone());
                }
                vec![(Color::On, format!("✓ {done}"))]
            }
            Err(error) => vec![(Color::Error, format!("✗ {}", one_line(&error)))],
        };
    }
}

pub fn inventory_values(scope: &str) -> &'static [&'static str] {
    if scope == SCOPES[0] {
        &["follow all", "on", "off"]
    } else {
        &["on", "off"]
    }
}

pub fn setting(cfg: &config::Config, key: &str) -> Value {
    if config::OPTIONS.iter().any(|(name, _)| *name == key) {
        cfg.option(key).into()
    } else {
        cfg.enabled(key).into()
    }
}

/// Errors can quote a file. Keep them on one row and free of control characters.
pub fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
