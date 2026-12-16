mod claude;
mod cli;
mod common;
mod config;
mod inventory;
mod manage;
#[cfg(feature = "reference")]
mod original;
mod provider;
mod storage;
mod units;

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::process::ExitCode;
pub(crate) use telltales_core::port;

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    #[cfg(target_os = "linux")]
    if let Some(code) = provider::reload_probe(&argv[1..]) {
        return ExitCode::from(code);
    }
    if argv.get(1).is_some_and(|arg| arg == inventory::WORKER_ARG) {
        inventory::run_auto_worker(&argv[2..]);
        return ExitCode::SUCCESS;
    }
    #[cfg(feature = "reference")]
    original::report_fallbacks();
    #[cfg(feature = "reference")]
    if std::env::var_os("RUST_ANYTHING_MODE").as_deref() == Some("old".as_ref()) {
        return original::run(&argv[1..]);
    }
    if let Ok(matches) = cli::command().try_get_matches_from(&argv) {
        let (command, sub) = matches.subcommand().unwrap_or((cli::ROOT, &matches));
        if let Some(code) = units::dispatch(command, sub) {
            return code;
        }
    }
    #[cfg(feature = "reference")]
    return original::run(&argv[1..]);
    #[cfg(not(feature = "reference"))]
    {
        let command = argv
            .get(1)
            .and_then(|arg| arg.to_str())
            .unwrap_or(cli::ROOT);
        native(command, &argv[1..])
    }
}

fn native(command: &str, args: &[OsString]) -> ExitCode {
    let code = match command {
        "render" => render(&args[1..]),
        "codex-mcp" => provider::run(),
        "inventory" => inventory::run(&args[1..]),
        _ => manage::run(args),
    };
    ExitCode::from(code)
}

fn render(args: &[OsString]) -> u8 {
    let mut stdout = io::stdout().lock();
    if args.iter().any(|arg| arg == "--version") {
        let _ = writeln!(stdout, "telltales {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    let mut input = Vec::new();
    if io::stdin().lock().read_to_end(&mut input).is_ok()
        && let Ok(data) = provider::decode_request(&input)
    {
        let line = if data.is_object() {
            claude::render(&data)
        } else {
            claude::render(&serde_json::Value::Null)
        };
        let _ = stdout.write_all(line.as_bytes());
    }
    0
}
