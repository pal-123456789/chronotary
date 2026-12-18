//! Repository automation tasks for Chronotary.

#![forbid(unsafe_code)]

mod check_deps;
mod smells;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <command>\ncommands: check-deps, smells";

fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check-deps") => check_deps::run(),
        Some("smells") => Ok(smells::run()),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(64))
        }
    }
}
