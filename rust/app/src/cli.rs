use std::ffi::OsString;

use clap::{Arg, Command, value_parser};

/// The command `units::dispatch` gets when argv names no subcommand.
pub const ROOT: &str = "telltales";

fn rest() -> Arg {
    Arg::new("args")
        .num_args(0..)
        .trailing_var_arg(true)
        .allow_hyphen_values(true)
        .value_parser(value_parser!(OsString))
}

fn route(name: &'static str) -> Command {
    Command::new(name)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .arg(rest())
}

/// Identify the entry point. Each native command handles its own arguments.
pub fn command() -> Command {
    route(ROOT)
        .args_conflicts_with_subcommands(true)
        .subcommands(
            [
                "render",
                "codex-mcp",
                "config",
                "status",
                "install",
                "uninstall",
                "set",
                "enable",
                "disable",
                "inventory",
            ]
            .into_iter()
            .map(route),
        )
}
