//! `tell` with no subcommand: a full-screen menu in a terminal, a numbered one elsewhere.
use super::{Context, Outcome, VERSION, label, on_off};
use crate::common::one_line;
use crate::config;
use std::env;
use std::io::{self, IsTerminal, Write};

#[path = "menu/screen.rs"]
mod screen;
#[path = "menu/state.rs"]
mod state;
#[path = "menu/text.rs"]
pub(super) mod text;
#[path = "menu/view.rs"]
mod view;

pub(super) fn run(ctx: &mut Context) -> Outcome {
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    let dumb = env::var("TERM").is_ok_and(|term| term == "dumb");
    if !ctx.numbered && terminal && !dumb {
        let (rows, columns) = console::Term::stdout().size();
        if usize::from(columns) >= screen::MIN_WIDTH && usize::from(rows) >= screen::MIN_HEIGHT {
            return full_screen(ctx);
        }
    }
    numbered(ctx)
}

fn full_screen(ctx: &mut Context) -> Outcome {
    let no_color = env::var_os("NO_COLOR").is_some();
    let plain = ctx.plain;
    let screen = screen::Screen::open(no_color).map_err(|err| err.to_string())?;
    let mut menu = state::Menu::new(ctx, text::current());
    let mut result = Ok(0);
    while !menu.done {
        let (rows, focus) = view::draw(&menu, screen.size().0);
        if let Err(error) = screen.paint(rows, focus) {
            result = Err(error.to_string());
            break;
        }
        if menu.waiting.is_some() {
            menu.work();
            continue;
        }
        match screen.key() {
            Ok(key) => menu.press(key),
            Err(error) => {
                result = Err(error.to_string());
                break;
            }
        }
    }
    let written = std::mem::take(&mut menu.written);
    drop(menu);
    drop(screen);
    for line in written.iter().map(|line| one_line(line)) {
        if plain {
            println!("✓ {line}");
        } else {
            println!("\x1b[32m✓\x1b[0m {line}");
        }
    }
    result
}

// ── numbered menu ────────────────────────────────────────────────────────────

const ACTIONS: &[&str] = &[
    "Status — what is on, and which layer decided it",
    "Sections — turn them on and off",
    "Options — the layout, and which path the prompt draws",
    "Install — register with Claude Code or Codex",
    "Uninstall — remove the registration",
    "Quit",
];
const BACK: &str = "← back";

fn choose(prompt: &str, items: &[impl AsRef<str>]) -> Option<usize> {
    println!("· {}", one_line(prompt));
    for (i, label) in items.iter().enumerate() {
        println!("  {}. {}", i + 1, one_line(label.as_ref()));
    }
    print!("> ");
    io::stdout().flush().ok()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line).ok()?;
    let index = line.trim().parse::<usize>().ok()?.checked_sub(1)?;
    (index < items.len()).then_some(index)
}

impl Context {
    fn pick_setting(&self, section: bool) -> Option<Outcome> {
        if self.backend == "codex-native" {
            self.say("! Select codex-mcp or claude to edit sections and options.");
            return None;
        }
        let cfg = self.load();
        let (key, value) = if section {
            let sections = self.installed_sections();
            let mut choices: Vec<_> = sections
                .iter()
                .map(|&k| {
                    format!(
                        "{:3}  {k:12} ({})",
                        on_off(cfg.enabled(k)),
                        label(cfg.source(k))
                    )
                })
                .collect();
            choices.push(BACK.into());
            let index = choose("Toggle which section?", &choices)?;
            let key = *sections.get(index)?;
            (key, (!cfg.enabled(key)).into())
        } else {
            let mut choices: Vec<_> = config::OPTIONS
                .iter()
                .map(|&(k, _)| format!("{:8} {k:8} ({})", cfg.option(k), label(cfg.source(k))))
                .collect();
            choices.push(BACK.into());
            let index = choose("Which option?", &choices)?;
            let &(key, options) = config::OPTIONS.get(index)?;
            let mut values = options.to_vec();
            values.push(BACK);
            let selected = choose(&format!("Set {key} to?"), &values)?;
            (key, (*options.get(selected)?).into())
        };
        let scopes = [
            format!("this project ({})", self.project.display()),
            format!("global ({})", config::target(None, self.codex()).display()),
            BACK.into(),
        ];
        match choose(&format!("Where should {key} be written?"), &scopes)? {
            n @ 0..=1 => Some(self.edit(key, value, n == 1)),
            _ => None,
        }
    }
}

fn numbered(ctx: &mut Context) -> Outcome {
    println!("telltales {VERSION}");
    loop {
        match choose("What do you want to do?", ACTIONS) {
            Some(0) => {
                ctx.finish(ctx.status(false));
            }
            Some(n @ 1..=2) => {
                if let Some(result) = ctx.pick_setting(n == 1) {
                    ctx.finish(result);
                }
            }
            Some(n @ 3..=4) => {
                let action = if n == 3 { "install" } else { "uninstall" };
                println!(
                    "Run `tell {action} --backend {} --write` to apply this change.",
                    ctx.backend
                );
            }
            _ => return Ok(0),
        }
        println!();
    }
}

#[cfg(test)]
#[path = "menu/tests.rs"]
mod tests;
