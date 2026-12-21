//! `cargo xtask corpus`: the real-world schedule study.
//!
//! `collect` is the only network command and needs the human's `gh` login.
//! `verify` and `stats` are offline and run from the committed rows.

pub mod collect;
pub mod gh;
pub mod privacy;
pub mod stats;

use anyhow::{Result, anyhow};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask corpus <collect|verify|stats> [options]\n  collect --kind gha|k8s|crontab|all [--max-files N] [--resume] [--out DIR]\n  verify\n  stats [--now 2026-12-18T18:00:00Z]";

/// The repository root that contains this xtask crate.
pub fn repo_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| anyhow!("xtask has no parent directory"))
}

/// Dispatch one `corpus` subcommand.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let root = repo_root()?;
    match args.first().map(String::as_str) {
        Some("collect") => collect::run(&args[1..]),
        Some("verify") => {
            if args.len() > 1 {
                eprintln!("{USAGE}");
                return Ok(ExitCode::from(64));
            }
            Ok(stats::verify(&root))
        }
        Some("stats") => stats::run(&root, &args[1..]),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(64))
        }
    }
}
