//! `cargo xtask check-history`: NN-01 window, conventional subjects and large commits.

use anyhow::{Context, Result};
use jiff::Timestamp;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask check-history [--since TIMESTAMP]";
const DEFAULT_SINCE: &str = "2026-12-18T18:00:00Z";
const DEFAULT_UNTIL: &str = "2026-12-21T18:00:00Z";
const LARGE_COMMIT_LINES: u64 = 1_500;
const CONVENTIONAL_TYPES: [&str; 9] = [
    "feat", "fix", "docs", "test", "ci", "build", "refactor", "perf", "chore",
];

/// One commit as read from `git log`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Commit {
    hash: String,
    committer: String,
    author: String,
    subject: String,
}

/// Parse `%H%x09%cI%x09%aI%x09%s` lines into commits.
fn parse_log(text: &str) -> Result<Vec<Commit>, String> {
    let mut commits = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(4, '\t');
        let hash = fields
            .next()
            .ok_or_else(|| format!("line {}: missing hash", index + 1))?;
        let committer = fields
            .next()
            .ok_or_else(|| format!("line {}: missing committer date", index + 1))?;
        let author = fields
            .next()
            .ok_or_else(|| format!("line {}: missing author date", index + 1))?;
        let subject = fields
            .next()
            .ok_or_else(|| format!("line {}: missing subject", index + 1))?;
        commits.push(Commit {
            hash: hash.to_string(),
            committer: committer.to_string(),
            author: author.to_string(),
            subject: subject.to_string(),
        });
    }
    Ok(commits)
}

/// Check every author and committer date against the inclusive window.
fn window_problems(commits: &[Commit], since: Timestamp, until: Timestamp) -> Vec<String> {
    let mut problems = Vec::new();
    for commit in commits {
        for (label, raw) in [("author", &commit.author), ("committer", &commit.committer)] {
            match raw.parse::<Timestamp>() {
                Ok(instant) if instant >= since && instant <= until => {}
                Ok(instant) => problems.push(format!(
                    "{}: {label} date {instant} is outside {since}..{until}",
                    commit.hash
                )),
                Err(error) => problems.push(format!(
                    "{}: {label} date {raw:?} is not an RFC 3339 timestamp: {error}",
                    commit.hash
                )),
            }
        }
    }
    problems
}

/// Whether a subject follows the conventional-commit prefix grammar.
fn is_conventional(subject: &str) -> bool {
    for kind in CONVENTIONAL_TYPES {
        let Some(rest) = subject.strip_prefix(kind) else {
            continue;
        };
        if rest.starts_with(": ") {
            return true;
        }
        if let Some(scoped) = rest.strip_prefix('(')
            && let Some((scope, _)) = scoped.split_once("): ")
            && !scope.is_empty()
        {
            return true;
        }
    }
    false
}

/// Collect warnings for subjects that do not follow the conventional grammar.
fn subject_warnings(commits: &[Commit]) -> Vec<String> {
    commits
        .iter()
        .filter(|commit| !is_conventional(&commit.subject))
        .map(|commit| {
            format!(
                "warning: {} subject is not conventional: {}",
                commit.hash, commit.subject
            )
        })
        .collect()
}

/// Sum the added lines in `git show --numstat` output; binary rows are `-` and are ignored.
fn numstat_added(text: &str) -> u64 {
    let mut added = 0u64;
    for line in text.lines() {
        let mut fields = line.split('\t');
        let Some(added_text) = fields.next() else {
            continue;
        };
        let Some(deleted_text) = fields.next() else {
            continue;
        };
        if added_text == "-" || deleted_text == "-" {
            continue;
        }
        if let Ok(count) = added_text.parse::<u64>() {
            added = added.saturating_add(count);
        }
    }
    added
}

fn is_large_commit(added: u64) -> bool {
    added > LARGE_COMMIT_LINES
}

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("run git {}: {error}", args.join(" ")))
}

fn large_commits(root: &Path, commits: &[Commit]) -> Result<Vec<(String, u64)>, String> {
    let mut large = Vec::new();
    for commit in commits {
        let output = git(
            root,
            &["show", "--numstat", "--format=", commit.hash.as_str()],
        )?;
        if !output.status.success() {
            return Err(format!(
                "git show --numstat failed for {}: {}",
                commit.hash,
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let added = numstat_added(&String::from_utf8_lossy(&output.stdout));
        if is_large_commit(added) {
            large.push((commit.hash.clone(), added));
        }
    }
    Ok(large)
}

fn normalized(raw: &str) -> String {
    raw.parse::<Timestamp>()
        .map_or_else(|_| raw.to_string(), |instant| instant.to_string())
}

fn parse_since(args: &[String]) -> std::result::Result<Timestamp, String> {
    let mut since = DEFAULT_SINCE
        .parse::<Timestamp>()
        .map_err(|error| error.to_string())?;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--since" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --since\n{USAGE}"));
                };
                since = value
                    .parse::<Timestamp>()
                    .map_err(|error| format!("invalid --since timestamp {value:?}: {error}"))?;
                index += 2;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(since)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

struct HistoryReport {
    commits: usize,
    first: String,
    last: String,
    conventional: usize,
    warnings: Vec<String>,
    large: Vec<(String, u64)>,
    problems: Vec<String>,
}

fn load_commits(root: &Path) -> Result<Vec<Commit>, String> {
    let output = git(
        root,
        &["log", "--reverse", "--format=%H%x09%cI%x09%aI%x09%s"],
    )?;
    if !output.status.success() {
        return Err(format!(
            "git log failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    parse_log(&String::from_utf8_lossy(&output.stdout))
}

fn evaluate(root: &Path, commits: &[Commit], since: Timestamp, until: Timestamp) -> HistoryReport {
    let mut problems = window_problems(commits, since, until);
    if commits.is_empty() {
        problems.push("git log returned no commits".to_string());
    }
    let warnings = subject_warnings(commits);
    let large = match large_commits(root, commits) {
        Ok(large) => large,
        Err(message) => {
            problems.push(message);
            Vec::new()
        }
    };
    let conventional = commits.len().saturating_sub(warnings.len());
    let first = commits.first().map_or_else(
        || "none".to_string(),
        |commit| normalized(&commit.committer),
    );
    let last = commits.last().map_or_else(
        || "none".to_string(),
        |commit| normalized(&commit.committer),
    );
    HistoryReport {
        commits: commits.len(),
        first,
        last,
        conventional,
        warnings,
        large,
        problems,
    }
}

fn print_report(report: &HistoryReport) -> ExitCode {
    println!(
        "commits: {}; first {}; last {}; conventional: {}/{}; large: {}",
        report.commits,
        report.first,
        report.last,
        report.conventional,
        report.commits,
        report.large.len()
    );
    for warning in &report.warnings {
        println!("{warning}");
    }
    for (hash, added) in &report.large {
        println!("warning: {hash} adds {added} lines (>{LARGE_COMMIT_LINES})");
    }
    for problem in &report.problems {
        println!("problem: {problem}");
    }
    if report.problems.is_empty() {
        println!("xtask check-history: OK");
        ExitCode::SUCCESS
    } else {
        println!(
            "xtask check-history: FAILED ({} problems)",
            report.problems.len()
        );
        ExitCode::from(1)
    }
}

/// Run the history check and return exit code 0 or 1.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let since = match parse_since(args) {
        Ok(since) => since,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let until = DEFAULT_UNTIL
        .parse::<Timestamp>()
        .context("parse the fixed history window end")?;
    let root = repo_root();
    let commits = match load_commits(&root) {
        Ok(commits) => commits,
        Err(message) => {
            println!("problem: {message}");
            println!("xtask check-history: FAILED (1 problems)");
            return Ok(ExitCode::from(1));
        }
    };
    let report = evaluate(&root, &commits, since, until);
    Ok(print_report(&report))
}

#[cfg(test)]
mod tests {
    use super::{
        Commit, DEFAULT_SINCE, DEFAULT_UNTIL, is_conventional, numstat_added, parse_log,
        subject_warnings, window_problems,
    };

    fn commit(hash: &str, committer: &str, author: &str, subject: &str) -> Commit {
        Commit {
            hash: hash.to_string(),
            committer: committer.to_string(),
            author: author.to_string(),
            subject: subject.to_string(),
        }
    }

    fn window() -> (jiff::Timestamp, jiff::Timestamp) {
        (
            DEFAULT_SINCE.parse().unwrap(),
            DEFAULT_UNTIL.parse().unwrap(),
        )
    }

    /// A first commit before kickoff must fail the NN-01 check.
    #[test]
    fn t_20_001_check_history_rejects_a_first_commit_before_kickoff() {
        let text = "abc\t2026-12-18T17:59:59Z\t2026-12-18T17:59:59Z\tchore: early\n";
        let commits = parse_log(text).unwrap();
        let (since, until) = window();
        let problems = window_problems(&commits, since, until);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().all(|problem| problem.contains("17:59:59")));
    }

    /// An IST-offset date at 23:45 is 18:15Z and must pass the kickoff boundary.
    #[test]
    fn t_20_001_ist_offset_commit_passes_the_kickoff_boundary() {
        let text = "abc\t2026-12-18T23:45:00+05:30\t2026-12-18T23:45:00+05:30\tchore: start\n";
        let commits = parse_log(text).unwrap();
        let (since, until) = window();
        assert!(window_problems(&commits, since, until).is_empty());
    }

    /// A commit after the history deadline must fail the window check.
    #[test]
    fn t_20_022_commit_after_the_window_end_fails_the_check() {
        let text = "abc\t2026-12-21T18:00:01Z\t2026-12-21T18:00:01Z\tchore: late\n";
        let commits = parse_log(text).unwrap();
        let (since, until) = window();
        let problems = window_problems(&commits, since, until);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().all(|problem| problem.contains("18:00:01")));
    }

    /// Both boundaries are inclusive, because the window is a closed interval.
    #[test]
    fn window_boundaries_are_inclusive_for_both_roles() {
        let commits = vec![
            commit(
                "a",
                "2026-12-18T18:00:00Z",
                "2026-12-18T18:00:00Z",
                "ci: start",
            ),
            commit(
                "b",
                "2026-12-21T18:00:00Z",
                "2026-12-21T18:00:00Z",
                "ci: end",
            ),
        ];
        let (since, until) = window();
        assert!(window_problems(&commits, since, until).is_empty());
    }

    /// An author date before kickoff fails even when the committer date is in the window.
    #[test]
    fn author_and_committer_dates_are_both_checked() {
        let commit = commit(
            "abc",
            "2026-12-19T00:00:00Z",
            "2026-12-18T17:00:00Z",
            "chore: authored early",
        );
        let (since, until) = window();
        let problems = window_problems(&[commit], since, until);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("author"));
    }

    /// Malformed dates fail instead of silently comparing strings.
    #[test]
    fn malformed_dates_are_reported_as_problems() {
        let commit = commit(
            "abc",
            "not-a-date",
            "2026-12-19T00:00:00Z",
            "chore: bad date",
        );
        let (since, until) = window();
        let problems = window_problems(&[commit], since, until);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("RFC 3339"));
    }

    /// Conventional subjects pass and merge or free-form subjects warn.
    #[test]
    fn conventional_subjects_are_recognised_and_others_warn() {
        assert!(is_conventional("feat(core/vixie): parse ranges"));
        assert!(is_conventional("docs: record the gate"));
        assert!(is_conventional("ci: test on Windows"));
        assert!(is_conventional("build(xtask): dependency checks"));
        assert!(!is_conventional("merge: P-016T engine ask"));
        assert!(!is_conventional("update things"));
        assert!(!is_conventional("feature: unknown type"));
        assert!(!is_conventional("feat(scope):missing space"));
        assert!(!is_conventional("feat(): empty scope"));
        let commits = vec![
            commit(
                "a",
                "2026-12-19T00:00:00Z",
                "2026-12-19T00:00:00Z",
                "feat: ok",
            ),
            commit(
                "b",
                "2026-12-19T00:00:00Z",
                "2026-12-19T00:00:00Z",
                "not conventional",
            ),
        ];
        let warnings = subject_warnings(&commits);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("not conventional"));
    }

    /// Numstat parsing counts added lines, ignores deletions and skips binary rows.
    #[test]
    fn numstat_parsing_counts_added_lines_and_skips_binary_rows() {
        let text = "10\t2\tsrc/lib.rs\n-\t-\tassets/logo.png\n5\t0\tREADME.md\n";
        assert_eq!(numstat_added(text), 15);
        assert_eq!(numstat_added(""), 0);
    }

    /// A commit adding more than the threshold is flagged as large.
    #[test]
    fn large_commit_threshold_is_checked_against_added_lines() {
        assert!(!super::is_large_commit(1_500));
        assert!(super::is_large_commit(1_501));
        assert_eq!(numstat_added("1501\t0\tfile\n"), 1_501);
        let commit = commit(
            "abc",
            "2026-12-19T00:00:00Z",
            "2026-12-19T00:00:00Z",
            "feat: big",
        );
        assert_eq!(commit.subject, "feat: big");
    }
}
