//! `cargo xtask mutants-summary FILE...`: score cargo-mutants outcomes with the A-48 formula.

use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask mutants-summary FILE [FILE...]";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    caught: u64,
    missed: u64,
    timeout: u64,
    unviable: u64,
}

enum Variant {
    Caught,
    Missed,
    Timeout,
    Unviable,
}

impl Counts {
    fn add(&mut self, other: Self) {
        self.caught = self.caught.saturating_add(other.caught);
        self.missed = self.missed.saturating_add(other.missed);
        self.timeout = self.timeout.saturating_add(other.timeout);
        self.unviable = self.unviable.saturating_add(other.unviable);
    }

    fn viable(self) -> u64 {
        self.caught
            .saturating_add(self.missed)
            .saturating_add(self.timeout)
    }

    fn score_permille(self) -> Option<u64> {
        let viable = self.viable();
        if viable == 0 {
            return None;
        }
        self.caught
            .checked_mul(1000)
            .and_then(|scaled| scaled.checked_div(viable))
    }
}

fn is_baseline(item: &Value) -> bool {
    match item.get("scenario") {
        Some(Value::String(name)) => name.eq_ignore_ascii_case("baseline"),
        Some(Value::Object(map)) => map.keys().any(|key| key.eq_ignore_ascii_case("baseline")),
        _ => false,
    }
}

fn summary_text(item: &Value) -> Result<&str> {
    match item.get("summary") {
        Some(Value::String(text)) => Ok(text.as_str()),
        Some(Value::Object(map)) => map
            .keys()
            .next()
            .map(String::as_str)
            .ok_or_else(|| anyhow!("outcome has an empty summary object")),
        _ => Err(anyhow!("outcome has no summary field")),
    }
}

fn classify(summary: &str) -> Result<Variant> {
    let lower = summary.to_ascii_lowercase();
    if lower.contains("caught") {
        Ok(Variant::Caught)
    } else if lower.contains("missed") {
        Ok(Variant::Missed)
    } else if lower.contains("timeout") || lower.contains("timed out") {
        Ok(Variant::Timeout)
    } else if lower.contains("unviable") {
        Ok(Variant::Unviable)
    } else {
        Err(anyhow!("unknown outcome summary {summary:?}"))
    }
}

fn counts_from_value(value: &Value) -> Result<Counts> {
    let items = match value {
        Value::Array(items) => items.as_slice(),
        Value::Object(map) => map
            .get("outcomes")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("expected an array of outcomes"))?
            .as_slice(),
        _ => return Err(anyhow!("expected an array of outcomes")),
    };
    let mut counts = Counts::default();
    for item in items {
        if is_baseline(item) {
            continue;
        }
        match classify(summary_text(item)?)? {
            Variant::Caught => counts.caught = counts.caught.saturating_add(1),
            Variant::Missed => counts.missed = counts.missed.saturating_add(1),
            Variant::Timeout => counts.timeout = counts.timeout.saturating_add(1),
            Variant::Unviable => counts.unviable = counts.unviable.saturating_add(1),
        }
    }
    Ok(counts)
}

fn parse_file(path: &Path) -> Result<Counts> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("parse {} as JSON", path.display()))?;
    counts_from_value(&value).with_context(|| format!("read outcomes in {}", path.display()))
}

fn format_score(counts: Counts, permille: u64) -> String {
    format!(
        "mutation score: {}.{}% of {} mutants (caught {}, missed {}, timeout {}, unviable {})",
        permille / 10,
        permille % 10,
        counts.viable(),
        counts.caught,
        counts.missed,
        counts.timeout,
        counts.unviable
    )
}

/// Runs `mutants-summary` over one or more cargo-mutants outcomes files.
pub fn run(args: &[String]) -> Result<ExitCode> {
    if args.is_empty() {
        eprintln!("{USAGE}");
        return Ok(ExitCode::from(64));
    }
    let mut total = Counts::default();
    for argument in args {
        total.add(parse_file(Path::new(argument))?);
    }
    let Some(score) = total.score_permille() else {
        eprintln!("mutants-summary: no viable mutants in the given outcomes");
        return Ok(ExitCode::from(1));
    };
    println!("{}", format_score(total, score));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let counts = counts_from_value(&outcomes()).expect("outcomes parse");
        assert_eq!(counts.caught, 3);
        assert_eq!(counts.missed, 1);
        assert_eq!(counts.timeout, 1);
        assert_eq!(counts.unviable, 1);
        let score = counts.score_permille().expect("viable mutants");
        assert_eq!(score, 600);
        let line = format_score(counts, score);
        assert!(line.contains("60.0% of 5 mutants"), "{line}");
        assert!(line.contains("timeout 1"), "{line}");
        assert!(line.contains("unviable 1"), "{line}");
    }

    /// A baseline outcome does not count as a mutant, and unknown summaries fail loudly.
    #[test]
    fn baseline_is_ignored_and_unknown_summaries_are_errors() {
        let baseline = serde_json::json!([{"scenario": "Baseline", "summary": "Success"}]);
        assert_eq!(counts_from_value(&baseline).expect("baseline").viable(), 0);
        let unknown = serde_json::json!([{"scenario": {"Mutant": {}}, "summary": "Weird"}]);
        assert!(counts_from_value(&unknown).is_err());
        let empty = serde_json::json!([]);
        assert_eq!(
            counts_from_value(&empty).expect("empty").score_permille(),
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
