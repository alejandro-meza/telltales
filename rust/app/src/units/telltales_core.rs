//! Glue from the Rust Anything front door to the native commands.

use std::ffi::OsString;
use std::process::ExitCode;

use clap::ArgMatches;

pub fn run(command: &str, _matches: &ArgMatches) -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    crate::native(command, &args)
}
