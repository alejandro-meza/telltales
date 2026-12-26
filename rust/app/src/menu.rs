//! Interactive and numbered presentations of the management commands.
use super::{BACKENDS, Context, Outcome, VERSION, label, on_off};
use crate::config;
use dialoguer::{
    Select,
    console::{Term, style},
    theme::ColorfulTheme,
};
use std::io::{self, IsTerminal, Write};

const ACTIONS: &[&str] = &[
    "Status — what is on, and which layer decided it",
    "Sections — turn them on and off",
    "Options — the layout, and which path the prompt draws",
    "Install — register with Claude Code or Codex",
    "Uninstall — remove the registration",
    "Quit",
];
const BACK: &str = "← back";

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

fn banner(plain: bool) {
    if plain {
        println!("telltales {VERSION}");
        return;
    }
    let logo = include_str!("../../../telltales_cli/logo/logo.txt");
    let tty = io::stdout().is_terminal();
    for row in logo.lines() {
        if tty {
            let width = row.chars().count();
            for (i, c) in row.chars().enumerate() {
                let [r, g, b] = logo_color(i, width);
                print!("\x1b[1;38;2;{r};{g};{b}m{c}\x1b[0m");
            }
            println!();
        } else {
            println!("{row}");
        }
    }
    println!("  {VERSION}\n");
}

impl Context {
    fn interactive(&self) -> bool {
        !self.plain && io::stdin().is_terminal() && io::stdout().is_terminal()
    }

    fn choose(&self, prompt: &str, items: &[impl AsRef<str>]) -> Option<usize> {
        if self.interactive() {
            let theme = ColorfulTheme {
                prompt_prefix: style("·".to_owned()),
                ..ColorfulTheme::default()
            };
            let labels: Vec<_> = items.iter().map(AsRef::as_ref).collect();
            return Select::with_theme(&theme)
                .with_prompt(prompt)
                .items(&labels)
                .default(0)
                .interact_on_opt(&Term::stdout())
                .ok()
                .flatten();
        }
        println!("· {prompt}");
        for (i, label) in items.iter().enumerate() {
            println!("  {}. {}", i + 1, label.as_ref());
        }
        print!("> ");
        io::stdout().flush().ok()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line).ok()?;
        let index = line.trim().parse::<usize>().ok()?.checked_sub(1)?;
        (index < items.len()).then_some(index)
    }

    fn pick_setting(&self, section: bool) -> Option<Outcome> {
        if self.backend == "codex-native" {
            self.say("! Select codex-mcp or claude to edit sections and options.");
            return None;
        }
        let cfg = self.load();
        let (key, value) = if section {
            let mut choices: Vec<_> = self
                .sections()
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
            let index = self.choose("Toggle which section?", &choices)?;
            let key = *self.sections().get(index)?;
            (key, (!cfg.enabled(key)).into())
        } else {
            let mut choices: Vec<_> = config::OPTIONS
                .iter()
                .map(|&(k, _)| format!("{:8} {k:8} ({})", cfg.option(k), label(cfg.source(k))))
                .collect();
            choices.push(BACK.into());
            let index = self.choose("Which option?", &choices)?;
            let &(key, options) = config::OPTIONS.get(index)?;
            let mut values = options.to_vec();
            values.push(BACK);
            let selected = self.choose(&format!("Set {key} to?"), &values)?;
            (key, (*options.get(selected)?).into())
        };
        let scopes = [
            format!("this project ({})", self.project.display()),
            format!("global ({})", config::target(None, self.codex()).display()),
            BACK.into(),
        ];
        match self.choose(&format!("Where should {key} be written?"), &scopes)? {
            n @ 0..=1 => Some(self.edit(key, value, n == 1)),
            _ => None,
        }
    }
}

pub(super) fn run(ctx: &mut Context) -> Outcome {
    banner(ctx.plain);
    loop {
        let mut actions = ACTIONS.to_vec();
        let backend = format!("Backend — {}", ctx.backend);
        if ctx.interactive() {
            actions.push(&backend);
        }
        match ctx.choose("What do you want to do?", &actions) {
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
            Some(6) => {
                if let Some(n) = ctx.choose("Which backend?", BACKENDS) {
                    ctx.backend = BACKENDS[n];
                }
            }
            _ => return Ok(0),
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_gradient_hits_every_stop() {
        assert_eq!(logo_color(0, 37), [15, 118, 110]);
        assert_eq!(logo_color(18, 37), [79, 70, 229]);
        assert_eq!(logo_color(36, 37), [202, 138, 4]);
        assert_eq!(logo_color(0, 1), [15, 118, 110]);
    }
}
