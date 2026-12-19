//! `cargo xtask dogfood`: run the scanner on `.github` with warnings failing.

use chronotary_core::Severity;
use chronotary_scan::{Format, ScanOptions, render_text, scan};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask dogfood";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn scan_options() -> ScanOptions {
    ScanOptions {
        format: Format::Text,
        fail_on: Severity::Warning,
        ..ScanOptions::default()
    }
}

fn dogfood_report(root: &Path) -> Result<chronotary_scan::ScanReport, chronotary_scan::ScanError> {
    scan(root, &scan_options(), None)
}

/// Scan `.github`, print the text report and fail on warnings or errors.
pub fn run(args: &[String]) -> ExitCode {
    if let Some(other) = args.first() {
        eprintln!("{USAGE}\nunknown argument `{other}`");
        return ExitCode::from(64);
    }
    let root = repo_root().join(".github");
    let report = match dogfood_report(&root) {
        Ok(report) => report,
        Err(error) => {
            println!("problem: {error}");
            println!("xtask dogfood: FAILED (1 problems)");
            return ExitCode::from(1);
        }
    };
    print!("{}", render_text(&report));
    if report.fails(Severity::Warning) {
        println!(
            "xtask dogfood: FAILED ({} findings)",
            report.stats.errors + report.stats.warnings
        );
        ExitCode::from(1)
    } else {
        println!("xtask dogfood: OK");
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::{dogfood_report, repo_root};
    use chronotary_core::Severity;

    /// The repository's own `.github` tree must scan clean with warnings failing.
    #[test]
    fn t_20_017_dogfood_scan_of_github_has_no_warnings() {
        let root = repo_root().join(".github");
        let report = dogfood_report(&root).expect("scan .github");
        assert!(
            report.stats.files_scanned >= 1,
            "no workflow file was scanned"
        );
        assert!(
            !report.fails(Severity::Warning),
            "dogfood findings: {:?}",
            report
                .findings()
                .map(|finding| format!(
                    "{}:{}:{} {} {}",
                    finding.file, finding.line, finding.col, finding.rule, finding.message
                ))
                .collect::<Vec<_>>()
        );
    }
}
