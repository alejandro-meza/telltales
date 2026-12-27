//! Management commands shared by the command line and interactive menu.
use crate::common::{handoff_installed, one_line};
use crate::{claude, config, storage};
use clap::{Parser, Subcommand};
use serde_json::{Map, Value, json};
use std::{
    env,
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};
use unicode_general_category::get_general_category;
use unicode_width::UnicodeWidthStr;

#[path = "menu.rs"]
mod menu;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BACKENDS: &[&str] = &["claude", "codex-native", "codex-mcp"];
#[derive(Parser)]
#[command(
    name = "telltales",
    version,
    disable_help_subcommand = true,
    about = "Configure Telltales for Claude Code and Codex CLI.",
    after_help = "Use render for Claude stdin, codex-mcp for the Codex stdio provider, or inventory to inspect Codex resources."
)]
struct Cli {
    /// Use a numbered menu without colour.
    #[arg(long, global = true)]
    plain: bool,
    /// Choose claude, codex-native (preset) or codex-mcp (custom footer).
    #[arg(long, global = true, default_value = "claude")]
    backend: String,
    /// Use this project directory. For registration, select project scope.
    #[arg(long, global = true)]
    project_path: Option<OsString>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show registration and effective settings.
    Status {
        /// Use machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Turn a section on.
    Enable {
        section: String,
        /// Write the global layer.
        #[arg(long)]
        global: bool,
    },
    /// Turn a section off.
    Disable {
        section: String,
        /// Write the global layer.
        #[arg(long)]
        global: bool,
    },
    /// Set an option in the project or global layer.
    Set {
        key: String,
        value: String,
        #[arg(long)]
        global: bool,
    },
    /// Inspect configuration layers.
    #[command(subcommand)]
    Config(ConfigCommand),
    /// Plan registration. Apply only with --write.
    Install {
        #[arg(long)]
        write: bool,
        /// Replace a registration owned by another tool.
        #[arg(long)]
        force: bool,
    },
    /// Plan removal of a Telltales registration. Apply only with --write.
    Uninstall {
        #[arg(long)]
        write: bool,
    },
    /// Show or change the language of the menu.
    Language {
        /// en or es.
        language: Option<String>,
    },
    #[command(external_subcommand)]
    Unknown(Vec<OsString>),
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Show configuration paths in order of priority.
    Path,
    /// Print merged settings as JSON.
    Show,
    #[command(external_subcommand)]
    Unknown(Vec<OsString>),
}

pub(crate) struct Context {
    backend: &'static str,
    project: PathBuf,
    project_registration: bool,
    plain: bool,
    /// `--plain` was given. `NO_COLOR` alone keeps the full-screen menu.
    numbered: bool,
}

type Outcome = Result<u8, String>;

pub fn run(args: &[OsString]) -> u8 {
    let cli = match Cli::try_parse_from(
        std::iter::once(OsString::from("tell")).chain(args.iter().cloned()),
    ) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return e.exit_code() as u8;
        }
    };
    let Some(&backend) = BACKENDS.iter().find(|&&b| b == cli.backend) else {
        // Preserve the original diagnostic for existing automation. The new
        // custom provider is also offered in --help and the menu.
        println!(
            "✗ unknown backend: {}\nknown: claude, codex-native",
            cli.backend
        );
        return 2;
    };
    let selected = cli
        .project_path
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    let project = match selected.as_deref() {
        Some(path) => path.canonicalize().or_else(|_| std::path::absolute(path)),
        None => env::current_dir(),
    };
    let Ok(project) = project else {
        println!("✗ could not resolve the project directory");
        return 1;
    };
    let mut ctx = Context {
        backend,
        project,
        project_registration: selected.is_some(),
        plain: cli.plain || env::var_os("NO_COLOR").is_some(),
        numbered: cli.plain,
    };
    let result = match cli.command {
        None => menu::run(&mut ctx),
        Some(command) => ctx.execute(command),
    };
    ctx.finish(result)
}

fn label(source: &str) -> &str {
    match source {
        "sibling" => "next to the script",
        "home" => "global",
        "env" => "$TELLTALES_CONFIG",
        name => name,
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

// Python's repr() quotes option values and command names in diagnostics.
fn quoted(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut result = String::from(quote);
    for ch in text.chars() {
        match ch {
            '\n' => result.push_str("\\n"),
            '\t' => result.push_str("\\t"),
            '\r' => result.push_str("\\r"),
            _ if ch == quote || ch == '\\' => {
                result.push('\\');
                result.push(ch);
            }
            _ if ch != ' '
                && get_general_category(ch)
                    .abbreviation()
                    .starts_with(['C', 'Z']) =>
            {
                let n = ch as u32;
                result.push_str(&match n {
                    0..=255 => format!("\\x{n:02x}"),
                    256..=65535 => format!("\\u{n:04x}"),
                    _ => format!("\\U{n:08x}"),
                });
            }
            _ => result.push(ch),
        }
    }
    result.push(quote);
    result
}

fn unknown_command(path: &str, words: &[OsString]) -> u8 {
    let name = words
        .first()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let message = format!("No such command {}.", quoted(&name));
    let width = env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(80)
        .clamp(10, 16384);
    let pad = width.saturating_sub(message.width() + 3);
    eprintln!("Usage: {path} [OPTIONS] COMMAND [ARGS]...\nTry '{path} --help' for help.");
    eprintln!("╭─ Error {}╮", "─".repeat(width - 10));
    eprintln!("│ {message}{}│", " ".repeat(pad));
    eprintln!("╰{}╯", "─".repeat(width - 2));
    2
}

impl Context {
    fn codex(&self) -> bool {
        self.backend == "codex-mcp"
    }

    fn sections(&self) -> &'static [&'static str] {
        if self.codex() {
            config::MCP_SECTIONS
        } else {
            config::SECTIONS
        }
    }

    /// The sections worth showing: a tool that is not installed has nothing to set.
    fn installed_sections(&self) -> Vec<&'static str> {
        if !self.codex() {
            return claude::installed_sections(&self.project);
        }
        let mut names = config::MCP_SECTIONS.to_vec();
        names.retain(|name| *name != "handoff" || handoff_installed(&self.project, true));
        names
    }

    fn registration_project(&self) -> Option<&Path> {
        self.project_registration.then_some(&self.project)
    }

    fn load(&self) -> config::Config {
        config::load(Some(&self.project), self.codex())
    }

    fn say(&self, line: &str) {
        // Messages quote paths and values from the project.
        let line = line.split('\n').map(one_line).collect::<Vec<_>>();
        let line = line.join("\n");
        let color = match line.chars().next() {
            Some('✗') => "31",
            Some('✓') => "32",
            Some('!') => "33",
            _ => "",
        };
        if !self.plain && io::stdout().is_terminal() && !color.is_empty() {
            println!("\x1b[{color}m{line}\x1b[0m");
        } else {
            println!("{line}");
        }
    }

    fn finish(&self, result: Outcome) -> u8 {
        match result {
            Ok(code) => code,
            Err(e) => {
                if e.starts_with('!') {
                    self.say(&e);
                } else {
                    self.say(&format!("✗ {e}"));
                }
                1
            }
        }
    }

    fn execute(&self, command: Command) -> Outcome {
        match command {
            Command::Status { json } => self.status(json),
            Command::Install { write, force } => self.registration(true, force, write),
            Command::Uninstall { write } => self.registration(false, false, write),
            Command::Language { language } => self.language(language.as_deref()),
            Command::Unknown(rest) => Ok(unknown_command("tell", &rest)),
            Command::Config(ConfigCommand::Unknown(rest)) => {
                Ok(unknown_command("tell config", &rest))
            }
            _ if self.backend == "codex-native" => {
                self.say("✗ codex-native uses a fixed preset. Use --backend codex-mcp for footer settings.");
                Ok(2)
            }
            Command::Config(action) => {
                let cfg = self.load();
                if matches!(action, ConfigCommand::Show) {
                    println!("{:#}", cfg.values);
                } else {
                    print_layers(&cfg, false);
                }
                Ok(0)
            }
            Command::Enable { section, global } => self.edit(&section, Value::Bool(true), global),
            Command::Disable { section, global } => self.edit(&section, Value::Bool(false), global),
            Command::Set { key, value, global } => self.edit(&key, Value::String(value), global),
        }
    }

    fn language(&self, code: Option<&str>) -> Outcome {
        use menu::text::{self, Lang};
        let Some(code) = code else {
            println!("{}", text::current().code());
            return Ok(0);
        };
        let Some(lang) = Lang::from_code(code) else {
            self.say(&format!("✗ unknown language: {code}"));
            println!("known: en, es");
            return Ok(2);
        };
        text::save(lang)?;
        self.say(&format!("✓ menu language → {}", lang.name()));
        if text::override_lang().is_some_and(|active| active != lang) {
            self.say("! but $TELLTALES_LANG overrides it.");
        }
        Ok(0)
    }

    fn registration(&self, install: bool, force: bool, write: bool) -> Outcome {
        for line in storage::registration(
            self.backend,
            self.registration_project(),
            install,
            force,
            write,
        )? {
            self.say(&line);
        }
        Ok(0)
    }

    fn edit(&self, key: &str, value: Value, global: bool) -> Outcome {
        let word = if let Some(toggle) = value.as_bool() {
            if !self.sections().contains(&key) {
                self.say(&format!("✗ unknown section: {key}"));
                println!("known: {}", self.sections().join(", "));
                return Ok(2);
            }
            on_off(toggle)
        } else {
            let Some((_, allowed)) = config::OPTIONS.iter().find(|(name, _)| *name == key) else {
                self.say(&format!("✗ unknown option: {key}"));
                println!(
                    "known: {}",
                    config::OPTIONS
                        .iter()
                        .map(|(k, _)| *k)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                return Ok(2);
            };
            let word = text(&value);
            if !allowed.contains(&word) {
                self.say(&format!(
                    "✗ {key} takes {}, not {}",
                    allowed.join(" or "),
                    quoted(word)
                ));
                return Ok(2);
            }
            word
        };
        let scope = if global { "global" } else { "project" };
        let owner = (!global).then_some(self.project.as_path());
        let path = config::target(owner, self.codex());
        if config::set_all(&path, &[(key, value.clone())], self.codex(), owner)? > 0 {
            self.say(&format!("✓ {key} → {word}  ({scope}: {})", path.display()));
        } else {
            println!("{key} is already {word} in the {scope} layer");
        }
        let cfg = self.load();
        let (prefix, effective) = if value.is_boolean() {
            ("", on_off(cfg.enabled(key)))
        } else {
            ("as ", cfg.option(key))
        };
        if effective != word {
            self.say(&format!(
                "! but {key} still renders {prefix}{effective}: the {} layer overrides this one.",
                label(cfg.source(key))
            ));
        }
        Ok(0)
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn joined(value: &Value) -> String {
    let values = value.as_array().map(Vec::as_slice).unwrap_or_default();
    if values.is_empty() {
        "—".into()
    } else {
        let values: Vec<_> = values.iter().map(|value| one_line(text(value))).collect();
        values.join(", ")
    }
}

fn print_layers(cfg: &config::Config, verbose: bool) {
    for layer in &cfg.layers {
        let present = layer["exists"] == true;
        let mark = if !present {
            "·"
        } else if verbose && layer["readable"] != true {
            "✗"
        } else {
            "✓"
        };
        println!(
            "{mark} {:20} {}",
            label(text(&layer["scope"])),
            one_line(text(&layer["path"]))
        );
        if verbose && present {
            println!("    declares: {}", joined(&layer["declares"]));
        }
    }
}

fn write_status_json(report: &Value, code: u8) -> u8 {
    let mut output = io::stdout().lock();
    match writeln!(output, "{report:#}").and_then(|()| output.flush()) {
        Ok(()) => code,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => code,
        Err(error) => {
            let _ = writeln!(
                io::stderr().lock(),
                "✗ could not write status JSON: {error}"
            );
            1
        }
    }
}

impl Context {
    fn status(&self, as_json: bool) -> Outcome {
        let mut report = storage::status(self.backend, self.registration_project())?;
        let registered = report["registered"] == true;
        let code = if registered { 0 } else { 3 };
        if self.backend == "codex-native" {
            if as_json {
                return Ok(write_status_json(&report, code));
            }
            println!("backend     codex-native");
            println!("config      {}", one_line(text(&report["path"])));
            println!("items       {}", joined(&report["items"]));
            self.say(if registered {
                "✓ native status line registered with Codex"
            } else if report["items"].is_null() {
                "! native status line not registered — run `tell install --backend codex-native`"
            } else {
                "! Codex has a native status line that is not the Telltales preset"
            });
            return Ok(code);
        }

        let cfg = self.load();
        if as_json {
            if !self.codex() {
                report = json!({"version":VERSION, "script":report["script"], "registered":registered, "yaml":true});
            }
            let sections = self
                .sections()
                .iter()
                .map(|&name| {
                    (
                        name.to_string(),
                        json!({"enabled":cfg.enabled(name), "source":cfg.source(name)}),
                    )
                })
                .collect::<Map<_, _>>();
            let options = config::OPTIONS
                .iter()
                .map(|&(name, _)| {
                    (
                        name.to_string(),
                        json!({"value":cfg.option(name), "source":cfg.source(name)}),
                    )
                })
                .collect::<Map<_, _>>();
            report["sections"] = Value::Object(sections);
            report["options"] = Value::Object(options);
            report["layers"] = Value::Array(cfg.layers);
            return Ok(write_status_json(&report, code));
        }

        if self.codex() {
            println!("backend     codex-mcp");
            println!("config      {}", one_line(text(&report["path"])));
            println!("server      {}", text(&report["server"]));
        } else {
            println!("script      {}", one_line(text(&report["script"])));
        }
        println!(
            "project     {}\n",
            one_line(&self.project.to_string_lossy())
        );
        self.table(
            ["section", "state", "decided by"],
            self.installed_sections()
                .into_iter()
                .map(|key| [key, on_off(cfg.enabled(key)), label(cfg.source(key))]),
        );
        self.table(
            ["option", "value", "decided by"],
            config::OPTIONS
                .iter()
                .map(|&(key, _)| [key, cfg.option(key), label(cfg.source(key))]),
        );
        print_layers(&cfg, true);
        println!();
        self.say(match (self.codex(), registered) {
            (false, true) => "✓ statusLine registered in ~/.claude/settings.json",
            (false, false) => "! statusLine not registered — run `tell install`",
            (true, true) if report["enabled"] != true => {
                "! MCP server registered but disabled in Codex"
            }
            (true, true) => "✓ MCP server registered with Codex. Select Telltales in /statusline.",
            (true, false) => "! MCP server not registered — run `tell install --backend codex-mcp`",
        });
        Ok(code)
    }

    fn table<'a>(&self, header: [&'a str; 3], rows: impl Iterator<Item = [&'a str; 3]>) {
        let rows: Vec<_> = std::iter::once(header).chain(rows).collect();
        let mut widths = [0; 3];
        for row in &rows {
            for (width, field) in widths.iter_mut().zip(row) {
                *width = (*width).max(field.width());
            }
        }
        let color = !self.plain && io::stdout().is_terminal();
        for row in rows {
            for (column, field) in row.into_iter().enumerate() {
                let style = match field {
                    "on" => "32",
                    "off" => "90",
                    _ => "2",
                };
                if color {
                    print!("\x1b[{style}m{field}\x1b[0m");
                } else {
                    print!("{field}");
                }
                print!("{}", " ".repeat(widths[column] - field.width()));
                if column != 2 {
                    print!("  ");
                }
            }
            println!();
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_and_scope_follow_nested_commands() {
        let cli = Cli::try_parse_from([
            "telltales",
            "config",
            "path",
            "--backend",
            "codex-mcp",
            "--project-path",
            "a b",
        ])
        .unwrap();
        assert_eq!(cli.backend, "codex-mcp");
        assert_eq!(
            cli.project_path.as_deref(),
            Some(std::ffi::OsStr::new("a b"))
        );
        assert!(matches!(
            cli.command,
            Some(Command::Config(ConfigCommand::Path))
        ));
        assert!(Cli::try_parse_from(["telltales", "uninstall", "--force"]).is_err());
    }

    #[test]
    fn empty_project_path_is_a_value_and_missing_argument_is_an_error() {
        let cli = Cli::try_parse_from(["telltales", "install", "--project-path", ""]).unwrap();
        assert_eq!(cli.project_path, Some(OsString::new()));
        assert!(Cli::try_parse_from(["telltales", "install", "--project-path"]).is_err());
    }

    #[test]
    fn diagnostics_escape_hidden_characters() {
        assert_eq!(quoted("don't"), "\"don't\"");
        assert_eq!(quoted("a\u{a0}b"), "'a\\xa0b'");
        assert_eq!(quoted("👩\u{200d}💻"), "'👩\\u200d💻'");
        assert_eq!(quoted("e\u{301}"), "'e\u{301}'");
    }
}
