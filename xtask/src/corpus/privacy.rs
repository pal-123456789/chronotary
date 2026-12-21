//! The corpus row schema and its privacy validator.
//!
//! A row is a short factual extract: a schedule string, its zone and a public
//! source URL with the commit it came from. Nothing else from the file is
//! stored, so a command, an address or an environment line can never leak.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The four corpus kinds, spelled exactly as the scan `SourceKind` names.
pub const KINDS: [&str; 4] = ["gha-workflow", "k8s-cron-job", "crontab", "cron-d"];

/// The scan zone-source vocabulary; `config` never occurs in the corpus.
pub const ZONE_SOURCES: [&str; 4] = ["timezone", "timeZone", "CRON_TZ", "assumed"];

/// The licences the corpus accepts. Anything else is dropped uncounted.
pub const LICENSES: [&str; 15] = [
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "MPL-2.0",
    "GPL-2.0",
    "GPL-3.0",
    "LGPL-2.1",
    "LGPL-3.0",
    "AGPL-3.0",
    "EPL-2.0",
    "Unlicense",
    "CC0-1.0",
    "0BSD",
];

/// One committed corpus row. Field order is the binding JSON key order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Stable id, `CORP-<KIND>-<six digits>`.
    pub id: String,
    /// One of [`KINDS`].
    pub kind: String,
    /// The schedule text only; no command, no comment.
    pub expr: String,
    /// The explicit zone, or `null` when the source gave none.
    pub zone: Option<String>,
    /// One of [`ZONE_SOURCES`]; `assumed` iff `zone` is `null`.
    pub zone_source: String,
    /// `https://github.com/<owner>/<repo>/blob/<40 hex>/<path>#L<n>`.
    pub source: String,
    /// The blob sha that identifies the deduplicated file.
    pub blob_sha: String,
    /// How many search hits shared the blob; `1` or more.
    pub copies: u64,
    /// The repository licence's SPDX id, one of [`LICENSES`].
    pub license: String,
    /// The collection date, `YYYY-MM-DD`.
    pub collected: String,
}

/// The result of validating one raw JSONL line.
///
/// The error names the rule that failed; it never echoes a stored command.
pub fn validate_row(line: &str) -> Result<Row, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("empty row".to_string());
    }
    let row: Row = serde_json::from_str(trimmed).map_err(|error| {
        let text = error.to_string();
        if text.contains("unknown field") {
            format!("extra key: {text}")
        } else if text.contains("missing field") {
            format!("missing key: {text}")
        } else {
            format!("invalid JSON: {text}")
        }
    })?;
    validate_fields(&row)?;
    let canonical = serde_json::to_string(&row).map_err(|error| error.to_string())?;
    if canonical != trimmed {
        return Err("keys are not exactly the binding keys in order".to_string());
    }
    Ok(row)
}

fn validate_fields(row: &Row) -> Result<(), String> {
    if !KINDS.contains(&row.kind.as_str()) {
        return Err(format!("unknown kind `{}`", row.kind));
    }
    let prefix = match row.kind.as_str() {
        "gha-workflow" => "CORP-GHA",
        "k8s-cron-job" => "CORP-K8S",
        "crontab" => "CORP-CRON",
        "cron-d" => "CORP-CROND",
        _ => return Err(format!("unknown kind `{}`", row.kind)),
    };
    validate_id(&row.id, prefix)?;
    validate_expr(&row.expr)?;
    validate_zone(row)?;
    validate_source(&row.source)?;
    validate_sha(&row.blob_sha)?;
    if row.copies == 0 {
        return Err("copies must be at least 1".to_string());
    }
    if !LICENSES.contains(&row.license.as_str()) {
        return Err(format!("licence `{}` is not accepted", row.license));
    }
    validate_date(&row.collected)?;
    Ok(())
}

fn validate_id(id: &str, prefix: &str) -> Result<(), String> {
    let rest = id
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('-'))
        .ok_or_else(|| format!("id `{id}` does not start with `{prefix}-`"))?;
    if rest.len() != 6 || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("id `{id}` needs six digits after `{prefix}-`"));
    }
    Ok(())
}

/// The expression character set: everything real cron syntax uses, and `@`
/// only as the first character of a recognised macro.
fn validate_expr(expr: &str) -> Result<(), String> {
    if expr.is_empty() {
        return Err("expr is empty".to_string());
    }
    if expr.len() > 256 {
        return Err("expr is longer than 256 bytes".to_string());
    }
    if expr.contains("://") {
        return Err("expr contains `://`".to_string());
    }
    if expr.starts_with('@') {
        return validate_macro(expr);
    }
    for character in expr.chars() {
        let allowed = character.is_ascii_alphanumeric()
            || matches!(
                character,
                '*' | ',' | '/' | '-' | '?' | '#' | '+' | '~' | '=' | '_' | ' '
            );
        if !allowed {
            return Err(format!(
                "expr contains a character outside the corpus set: U+{:04X}",
                u32::from(character)
            ));
        }
    }
    Ok(())
}

fn validate_macro(expr: &str) -> Result<(), String> {
    const NAMES: [&str; 8] = [
        "yearly", "annually", "monthly", "weekly", "daily", "midnight", "hourly", "reboot",
    ];
    let name = expr.trim_start_matches('@');
    if NAMES.contains(&name) {
        return Ok(());
    }
    if let Some(rest) = name.strip_prefix("every ")
        && !rest.is_empty()
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    {
        return Ok(());
    }
    Err(format!("unknown macro `{expr}`"))
}

fn validate_zone(row: &Row) -> Result<(), String> {
    if !ZONE_SOURCES.contains(&row.zone_source.as_str()) {
        return Err(format!("unknown zone_source `{}`", row.zone_source));
    }
    match (&row.zone, row.zone_source.as_str()) {
        (None, "assumed") => Ok(()),
        (None, _) => Err("zone_source is explicit but zone is null".to_string()),
        (Some(_), "assumed") => Err("zone is set but zone_source is `assumed`".to_string()),
        (Some(zone), _) => {
            if zone.is_empty() || zone.len() > 64 {
                return Err("zone must be 1 to 64 bytes".to_string());
            }
            if !zone.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'+' | b'-' | b'/')
            }) {
                return Err(format!(
                    "zone `{zone}` contains a character outside the set"
                ));
            }
            Ok(())
        }
    }
}

fn validate_source(source: &str) -> Result<(), String> {
    let rest = source
        .strip_prefix("https://github.com/")
        .ok_or_else(|| "source must be an https://github.com URL".to_string())?;
    let mut parts = rest.split('/');
    let owner = parts.next().unwrap_or_default();
    let repo = parts.next().unwrap_or_default();
    if owner.is_empty() || repo.is_empty() {
        return Err("source needs an owner and a repository".to_string());
    }
    if parts.next() != Some("blob") {
        return Err("source must name `/blob/`".to_string());
    }
    let sha = parts.next().unwrap_or_default();
    validate_sha(sha)?;
    let tail = parts.collect::<Vec<_>>().join("/");
    let Some((path, line)) = tail.rsplit_once("#L") else {
        return Err("source must end with `#L<line>`".to_string());
    };
    if path.is_empty() || path.contains('#') || path.contains('?') {
        return Err("source path is empty or has a fragment".to_string());
    }
    if line.is_empty() || !line.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("source line is not a number".to_string());
    }
    Ok(())
}

fn validate_sha(sha: &str) -> Result<(), String> {
    if sha.len() != 40
        || !sha
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("blob_sha must be 40 lowercase hex characters".to_string());
    }
    Ok(())
}

fn validate_date(date: &str) -> Result<(), String> {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return Err("collected must be YYYY-MM-DD".to_string());
    }
    Ok(())
}

/// Read a JSONL file, returning every row or the first failure.
pub fn read_rows(path: &std::path::Path) -> Result<Vec<Row>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row = validate_row(line)
            .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
        rows.push(row);
    }
    Ok(rows)
}

/// Validate every committed file and that ids are unique and ascending.
pub fn verify_dir(dir: &std::path::Path) -> Result<usize, Vec<String>> {
    let mut problems = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut previous: Option<String> = None;
    let mut total = 0usize;
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => return Err(vec![format!("{}: {error}", dir.display())]),
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    paths.sort();
    for path in paths {
        match read_rows(&path) {
            Ok(rows) => {
                for row in rows {
                    total += 1;
                    if !ids.insert(row.id.clone()) {
                        problems.push(format!("{}: duplicate id `{}`", path.display(), row.id));
                    }
                    if let Some(previous) = &previous
                        && row.id <= *previous
                    {
                        problems.push(format!(
                            "{}: id `{}` is not after `{}`",
                            path.display(),
                            row.id,
                            previous
                        ));
                    }
                    previous = Some(row.id);
                }
            }
            Err(error) => problems.push(error),
        }
    }
    if problems.is_empty() {
        Ok(total)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, validate_row};

    fn good() -> Row {
        Row {
            id: "CORP-GHA-000001".to_string(),
            kind: "gha-workflow".to_string(),
            expr: "30 2 * * *".to_string(),
            zone: None,
            zone_source: "assumed".to_string(),
            source: format!(
                "https://github.com/acme/app/blob/{}/.github/workflows/nightly.yml#L7",
                "0123456789abcdef0123456789abcdef01234567"
            ),
            blob_sha: "0123456789abcdef0123456789abcdef01234567".to_string(),
            copies: 3,
            license: "MIT".to_string(),
            collected: "2026-12-20".to_string(),
        }
    }

    #[test]
    fn canonical_row_passes() {
        let line = serde_json::to_string(&good()).unwrap();
        assert!(validate_row(&line).is_ok());
    }
}
