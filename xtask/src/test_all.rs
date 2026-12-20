//! `cargo xtask test-all`: the release suite plus the locked pre-push checks.

use std::process::{Command, ExitCode};

use anyhow::{Context, Result};

/// Steps of the local pre-push run, in the order MOD-20 section 8 lists them.
const STEPS: &[(&str, &[&str])] = &[
    ("fmt", &["fmt", "--all", "--check"]),
    (
        "clippy",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    ),
    (
        "tests (release)",
        &["test", "--workspace", "--release", "--locked"],
    ),
    (
        "docs-check",
        &[
            "run",
            "--quiet",
            "--locked",
            "-p",
            "xtask",
            "--",
            "docs-check",
            "--verify",
        ],
    ),
];

/// Run fmt, clippy, the full release suite and the docs marker verification.
pub(crate) fn run(args: &[String]) -> Result<ExitCode> {
    if let Some(argument) = args.first() {
        eprintln!("usage: cargo xtask test-all (unknown argument: {argument})");
        return Ok(ExitCode::from(64));
    }
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut failed = false;
    for (name, arguments) in STEPS {
        println!("==> {name}");
        let status = Command::new(&cargo)
            .args(*arguments)
            .status()
            .with_context(|| format!("run cargo {} for test-all", arguments.join(" ")))?;
        if !status.success() {
            eprintln!("xtask test-all: FAILED at {name} ({status})");
            failed = true;
        }
    }
    if failed {
        Ok(ExitCode::from(1))
    } else {
        println!("xtask test-all: OK");
        Ok(ExitCode::SUCCESS)
    }
}

#[cfg(test)]
mod tests {
    use super::STEPS;

    /// The pre-push run covers the four locked checks MOD-20 names.
    #[test]
    fn test_all_steps_include_the_documented_checks() {
        let names: Vec<&str> = STEPS.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec!["fmt", "clippy", "tests (release)", "docs-check"]
        );
        let tests: &[&str] = STEPS
            .iter()
            .find(|(name, _)| *name == "tests (release)")
            .map_or(&[], |(_, arguments)| *arguments);
        assert!(
            tests
                .windows(2)
                .any(|pair| pair == ["--release", "--locked"])
        );
    }
}
