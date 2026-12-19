//! Repository automation tasks for Chronotary.

#![forbid(unsafe_code)]

mod check_deps;
mod check_fixture_flips;
mod check_workflows;
mod gen_queries;
mod rng;
mod smells;
mod wasm;
mod web_check;
mod zones;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <command>\ncommands: check-deps, check-fixture-flips, check-workflows, gen-queries, smells, wasm, web-check";

fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check-deps") => check_deps::run(),
        Some("check-fixture-flips") => check_fixture_flips::run(&args[1..]),
        Some("check-workflows") => check_workflows::run(),
        Some("gen-queries") => gen_queries::run(&args[1..]),
        Some("smells") => Ok(smells::run()),
        Some("wasm") => Ok(wasm::run(&args[1..])),
        Some("web-check") => Ok(web_check::run(&args[1..])),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(64))
        }
    }
}
