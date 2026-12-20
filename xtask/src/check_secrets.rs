//! `cargo xtask check-secrets`: fail on token-shaped strings in tracked files.

use std::process::{Command, ExitCode};

use anyhow::{Context, Result};

/// Patterns are assembled so this file never matches its own scan.
fn patterns() -> Vec<String> {
    vec![
        format!("{}{}", "ghp", "_"),
        format!("{}{}", "github", "_pat_"),
        format!("{}{}", "AKIA", "[0-9A-Z]{16}"),
        format!("{}-BEGIN [A-Z ]*PRIVATE KEY", "-----"),
        format!("{}{}", "xox", "[abprs]-"),
    ]
}

/// Search tracked files with `git grep`; print each hit and exit 1 when any match.
pub(crate) fn run(args: &[String]) -> Result<ExitCode> {
    if let Some(argument) = args.first() {
        eprintln!("usage: cargo xtask check-secrets (unknown argument: {argument})");
        return Ok(ExitCode::from(64));
    }
    let mut found = false;
    for pattern in patterns() {
        let output = Command::new("git")
            .args(["grep", "-nE", "-I", "-e", &pattern, "--", "."])
            .output()
            .context("run git grep for check-secrets")?;
        if output.status.success() {
            found = true;
            print!("{}", String::from_utf8_lossy(&output.stdout));
        } else if output.status.code() != Some(1) {
            eprintln!(
                "xtask check-secrets: git grep failed for one pattern: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return Ok(ExitCode::from(1));
        }
    }
    if found {
        eprintln!("xtask check-secrets: FAILED (token-shaped strings found)");
        Ok(ExitCode::from(1))
    } else {
        println!("xtask check-secrets: OK");
        Ok(ExitCode::SUCCESS)
    }
}
