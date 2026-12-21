//! `cargo xtask mutants-summary FILE...`: score cargo-mutants outcomes with the
//! shared A-48 formula.

use crate::mutants::{self, Counts};
use anyhow::Result;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask mutants-summary FILE [FILE...]";

/// Runs `mutants-summary` over one or more cargo-mutants outcomes files.
pub fn run(args: &[String]) -> Result<ExitCode> {
    if args.is_empty() {
        eprintln!("{USAGE}");
        return Ok(ExitCode::from(64));
    }
    let mut total = Counts::default();
    for argument in args {
        let counts = mutants::counts_from_outcomes_file(Path::new(argument))?;
        total.add(counts);
    }
    let Some(score) = total.score_permille() else {
        eprintln!("mutants-summary: no viable mutants in the given outcomes");
        return Ok(ExitCode::from(1));
    };
    println!("{}", mutants::format_score(total, score));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn outcomes() -> Value {
        serde_json::json!([
            {"scenario": "Baseline", "summary": "Success"},
            {"scenario": {"Mutant": {"name": "a"}}, "summary": "CaughtMutant"},
            {"scenario": {"Mutant": {"name": "b"}}, "summary": "CaughtMutant"},
            {"scenario": {"Mutant": {"name": "c"}}, "summary": "CaughtMutant"},
            {"scenario": {"Mutant": {"name": "d"}}, "summary": "MissedMutant"},
            {"scenario": {"Mutant": {"name": "e"}}, "summary": "Timeout"},
            {"scenario": {"Mutant": {"name": "f"}}, "summary": "Unviable"}
        ])
    }

    /// The score is caught / (caught + missed + timeout); unviable is outside it.
    #[test]
    fn score_uses_caught_over_caught_missed_timeout() {
        let counts = mutants::counts_from_outcomes(&outcomes()).expect("outcomes parse");
        assert_eq!(counts.caught, 3);
        assert_eq!(counts.missed, 1);
        assert_eq!(counts.timeout, 1);
        assert_eq!(counts.unviable, 1);
        let score = counts.score_permille().expect("viable mutants");
        assert_eq!(score, 600);
        let line = mutants::format_score(counts, score);
        assert!(line.contains("60.0% of 5 mutants"), "{line}");
        assert!(line.contains("timeout 1"), "{line}");
        assert!(line.contains("unviable 1"), "{line}");
    }

    /// A baseline outcome does not count as a mutant, and unknown summaries fail loudly.
    #[test]
    fn baseline_is_ignored_and_unknown_summaries_are_errors() {
        let baseline = serde_json::json!([{"scenario": "Baseline", "summary": "Success"}]);
        assert_eq!(
            mutants::counts_from_outcomes(&baseline)
                .expect("baseline")
                .viable(),
            0
        );
        let unknown = serde_json::json!([{"scenario": {"Mutant": {}}, "summary": "Weird"}]);
        assert!(mutants::counts_from_outcomes(&unknown).is_err());
        let empty = serde_json::json!([]);
        assert_eq!(
            mutants::counts_from_outcomes(&empty)
                .expect("empty")
                .score_permille(),
            None
        );
    }

    /// The no-arguments form is a usage error.
    #[test]
    fn no_arguments_is_usage() {
        let code = run(&[]).expect("io-free usage check");
        assert_eq!(code, ExitCode::from(64));
    }
}
