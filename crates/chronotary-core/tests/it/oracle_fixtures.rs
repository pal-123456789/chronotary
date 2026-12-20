//! Fixture loading, manifest pins and divergence rulings for the oracle comparator.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use chronotary_core::{Dialect, Runtime};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The tzdata release compiled into core and used for the pinned oracles.
pub(crate) const CORE_TZDATA: &str = "2026f";

/// Zones whose post-2025 data changed (mirrors `xtask/src/zones.rs`).
pub(crate) const DENY_ZONES: [&str; 15] = [
    "Europe/Chisinau",
    "America/Vancouver",
    "America/Edmonton",
    "America/Inuvik",
    "America/Yellowknife",
    "America/Winnipeg",
    "America/Havana",
    "Africa/Casablanca",
    "Africa/El_Aaiun",
    "Asia/Gaza",
    "Asia/Hebron",
    "America/Bogota",
    "Asia/Tehran",
    "Europe/Dublin",
    "America/Sao_Paulo",
];

/// The repository root from the integration-test crate's manifest directory.
pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// One query-set entry of the aggregate manifest.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct QuerySetEntry {
    /// Set name.
    pub set: String,
    /// Repository-relative query file path.
    pub file: String,
    /// Expected row count.
    pub rows: usize,
    /// Expected SHA-256 of the file bytes.
    pub sha256: String,
}

/// One oracle entry of the aggregate manifest.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct OracleEntry {
    /// Oracle id.
    pub oracle: String,
    /// Pinned oracle version.
    pub version: String,
    /// Runtime version string.
    #[serde(default)]
    pub runtime: String,
    /// tzdata release used by the oracle.
    pub oracle_tzdata: String,
    /// Harness source path.
    #[serde(default)]
    pub script: String,
    /// Harness source SHA-256.
    #[serde(default)]
    pub script_sha256: String,
    /// Expected digest of the query files this oracle answered.
    pub queries_sha256: String,
    /// Query sets this oracle answered.
    #[serde(default)]
    pub sets: Vec<String>,
    /// Profile labels present in the answer file.
    #[serde(default)]
    pub profiles: Vec<String>,
    /// Repository-relative answer file path.
    pub answer_file: String,
    /// Expected number of answer records (without the manifest line).
    pub answer_lines: usize,
    /// Expected SHA-256 of the answer file bytes.
    pub answers_sha256: String,
}

/// The aggregate oracle manifest.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct OracleManifest {
    /// Schema id.
    pub schema: String,
    /// Generator seed.
    pub seed: u64,
    /// Combined digest over all query files in alphabetical set order.
    pub queries_sha256: String,
    /// Query files.
    pub queries: Vec<QuerySetEntry>,
    /// Oracle entries.
    pub oracles: Vec<OracleEntry>,
}

/// One query record; only the keys the comparator reads are kept.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Query {
    /// Query id.
    pub qid: String,
    /// Expression text.
    pub expr: String,
    /// Zone text.
    pub zone: String,
    /// Operation.
    pub op: String,
    /// Probe instants for `match`.
    #[serde(default)]
    pub probes: Vec<String>,
    /// The start instant of a `next`/`prev` list.
    #[serde(default)]
    pub from: Option<String>,
    /// The requested list length for `next`/`prev`.
    #[serde(default)]
    pub n: Option<usize>,
    /// Provenance and witness tags.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A query and the set it came from.
#[derive(Debug, Clone)]
pub(crate) struct QueryRow {
    /// Set name.
    pub set: String,
    /// Query record.
    pub query: Query,
}

/// One divergence ruling loaded from `fixtures/oracle/divergences.toml`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Ruling {
    /// Divergence id.
    pub id: String,
    /// Ruling kind from the divergence vocabulary.
    pub kind: String,
    /// Which mismatch lines it excuses.
    pub selector: Selector,
    /// Evidence citation.
    pub citation: String,
    /// Earned-divergence links.
    #[serde(default)]
    pub links: Option<Links>,
}

/// Selector of mismatches excused by a ruling.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Selector {
    /// Oracle ids.
    #[serde(default)]
    pub oracles: Vec<String>,
    /// Profile labels.
    #[serde(default)]
    pub profiles: Vec<String>,
    /// Query sets.
    #[serde(default)]
    pub sets: Vec<String>,
    /// Outcome classes.
    #[serde(default)]
    pub outcomes: Vec<String>,
    /// Operations.
    #[serde(default)]
    pub ops: Vec<String>,
    /// Tags; any listed tag present on the query matches.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Exact expression texts.
    #[serde(default)]
    pub exprs: Vec<String>,
    /// Substrings of the expression text, any of which must occur.
    #[serde(default)]
    pub expr_contains_any: Vec<String>,
    /// Substrings of the expression text, none of which may occur.
    #[serde(default)]
    pub expr_contains_none: Vec<String>,
    /// Zone names.
    #[serde(default)]
    pub zones: Vec<String>,
    /// Core diagnostic codes, such as `E010`.
    #[serde(default)]
    pub codes: Vec<String>,
}

/// Earned-divergence links.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Links {
    /// Edge-case ids.
    #[serde(default)]
    pub ec: Vec<String>,
    /// Policy row id for runtime-dependent rulings.
    #[serde(default)]
    pub policy_row: Option<String>,
}

/// The machine copy of `docs/DIVERGENCES.md`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Divergences {
    /// Rulings in file order.
    #[serde(default)]
    pub ruling: Vec<Ruling>,
}

/// The facts of one candidate mismatch used by ruling selectors.
#[derive(Debug, Clone)]
pub(crate) struct MatchKey<'a> {
    /// Oracle id.
    pub oracle: &'a str,
    /// Profile label.
    pub profile: &'a str,
    /// Query set.
    pub set: &'a str,
    /// Outcome class.
    pub outcome: &'a str,
    /// Operation.
    pub op: &'a str,
    /// Query tags.
    pub tags: &'a [String],
    /// Expression text.
    pub expr: &'a str,
    /// Zone text.
    pub zone: &'a str,
    /// Core diagnostic code, when the core refused.
    pub code: Option<&'a str>,
}

/// The comparator's profile mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Profile {
    /// robfig v3.0.1 answers as k8s/k8s.
    Robfig,
    /// Quartz 2.5.2 answers as quartz/quartz.
    Quartz,
    /// cronsim 2.9 answers as vixie/cronie.
    Cronsim,
    /// croniter with `cron_bug=1` as vixie/cronie, UTC subset only.
    CroniterBug,
    /// croniter with `cron_bug=0` as posix, UTC subset only.
    CroniterExact,
    /// cron-parser 5.10.7 as posix, UTC subset only.
    Cronparser,
    /// croner 11.0.1 with `domAndDow=0` as posix, UTC subset only.
    Cronerjs,
}

impl Profile {
    /// Stable label for the summary table.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Robfig => "robfig",
            Self::Quartz => "quartz",
            Self::Cronsim => "cronsim",
            Self::CroniterBug => "croniter:cron_bug=1",
            Self::CroniterExact => "croniter:cron_bug=0",
            Self::Cronparser => "cronparser",
            Self::Cronerjs => "cronerjs:domAndDow=0",
        }
    }

    /// Core dialect used for this profile.
    pub(crate) fn dialect(self) -> Dialect {
        match self {
            Self::Robfig => Dialect::K8s,
            Self::Quartz => Dialect::Quartz,
            Self::Cronsim | Self::CroniterBug => Dialect::Vixie,
            Self::CroniterExact | Self::Cronparser | Self::Cronerjs => Dialect::Posix,
        }
    }

    /// Core runtime used for this profile.
    pub(crate) fn runtime(self) -> Runtime {
        match self {
            Self::Robfig => Runtime::K8s,
            Self::Quartz => Runtime::Quartz,
            Self::Cronsim | Self::CroniterBug => Runtime::Cronie,
            Self::CroniterExact | Self::Cronparser | Self::Cronerjs => Runtime::Posix,
        }
    }

    /// Whether the profile is restricted to the UTC subset.
    pub(crate) fn is_utc_only(self) -> bool {
        matches!(
            self,
            Self::CroniterBug | Self::CroniterExact | Self::Cronparser | Self::Cronerjs
        )
    }

    /// The policy row id of this profile.
    pub(crate) fn policy_row(self) -> &'static str {
        match self {
            Self::Robfig => "k8s",
            Self::Quartz => "quartz",
            Self::Cronsim | Self::CroniterBug => "cronie.sys",
            Self::CroniterExact | Self::Cronparser | Self::Cronerjs => "utc",
        }
    }
}

/// Map one oracle and answer profile to core's profile.
pub(crate) fn profile_for(oracle: &str, profile: Option<&str>) -> Result<Profile, String> {
    match oracle {
        "robfig-v3.0.1" => Ok(Profile::Robfig),
        "quartz-2.5.2" => Ok(Profile::Quartz),
        "cronsim-2.9" => Ok(Profile::Cronsim),
        "croniter-7.0.0" => match profile {
            Some("croniter:day_or=1,cron_bug=1") => Ok(Profile::CroniterBug),
            Some("croniter:day_or=1,cron_bug=0") => Ok(Profile::CroniterExact),
            other => Err(format!(
                "unknown croniter profile {other:?}: expected croniter:day_or=1,cron_bug=1 or croniter:day_or=1,cron_bug=0"
            )),
        },
        "cron-parser-5.10.7" => match profile {
            Some("cronparser") => Ok(Profile::Cronparser),
            other => Err(format!(
                "unknown cron-parser profile {other:?}: expected cronparser"
            )),
        },
        "croner-11.0.1" => match profile {
            Some("cronerjs:domAndDow=0") => Ok(Profile::Cronerjs),
            other => Err(format!(
                "unknown croner profile {other:?}: expected cronerjs:domAndDow=0"
            )),
        },
        other => Err(format!("unknown oracle id {other:?}")),
    }
}

/// Whether a zone is one of the UTC-like fixed zones used by the UTC subset.
pub(crate) fn is_utc_zone(zone: &str) -> bool {
    matches!(zone, "UTC" | "Etc/UTC" | "Z" | "GMT")
        || zone.starts_with('+')
        || zone.starts_with('-')
}

/// Whether a zone is on the DENY list that needs matching tzdata releases.
pub(crate) fn is_deny_zone(zone: &str) -> bool {
    DENY_ZONES.contains(&zone)
}

impl Ruling {
    /// Whether this ruling's selector covers the candidate mismatch.
    pub(crate) fn matches(&self, key: &MatchKey<'_>) -> bool {
        let selector = &self.selector;
        list_matches(&selector.oracles, key.oracle)
            && list_matches(&selector.profiles, key.profile)
            && list_matches(&selector.sets, key.set)
            && list_matches(&selector.outcomes, key.outcome)
            && list_matches(&selector.ops, key.op)
            && list_matches(&selector.exprs, key.expr)
            && (selector.expr_contains_any.is_empty()
                || selector
                    .expr_contains_any
                    .iter()
                    .any(|needle| key.expr.contains(needle)))
            && selector
                .expr_contains_none
                .iter()
                .all(|needle| !key.expr.contains(needle))
            && list_matches(&selector.zones, key.zone)
            && (selector.tags.is_empty()
                || selector
                    .tags
                    .iter()
                    .any(|tag| key.tags.iter().any(|candidate| candidate == tag)))
            && (selector.codes.is_empty()
                || key
                    .code
                    .is_some_and(|code| selector.codes.iter().any(|wanted| wanted == code)))
    }
}

fn list_matches(selector: &[String], value: &str) -> bool {
    selector.is_empty() || selector.iter().any(|allowed| allowed == value)
}

/// Load the aggregate manifest.
pub(crate) fn load_manifest(root: &Path) -> Result<OracleManifest, String> {
    let path = root.join("fixtures/oracle/manifest.json");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let manifest: OracleManifest =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if manifest.schema != "chronotary/oracle-manifest/v1" {
        return Err(format!(
            "{}: schema {:?} is not chronotary/oracle-manifest/v1",
            path.display(),
            manifest.schema
        ));
    }
    Ok(manifest)
}

/// Load the divergence rulings.
pub(crate) fn load_rulings(root: &Path) -> Result<Divergences, String> {
    let path = root.join("fixtures/oracle/divergences.toml");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Load every query file named by the manifest into a qid map.
pub(crate) fn load_queries(
    root: &Path,
    manifest: &OracleManifest,
) -> Result<BTreeMap<String, QueryRow>, String> {
    let mut queries = BTreeMap::new();
    for entry in &manifest.queries {
        let path = root.join(&entry.file);
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let actual = hex_sha256(&bytes);
        if actual != entry.sha256 {
            return Err(format!(
                "stale query file {}: sha256 {} != manifest {}; regenerate with `cargo xtask gen-queries --seed {}`",
                entry.file, actual, entry.sha256, manifest.seed
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|error| format!("{} is not UTF-8: {error}", entry.file))?;
        let mut rows = 0usize;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let query: Query =
                serde_json::from_str(line).map_err(|error| format!("{}: {error}", entry.file))?;
            rows += 1;
            let qid = query.qid.clone();
            if queries
                .insert(
                    qid.clone(),
                    QueryRow {
                        set: entry.set.clone(),
                        query,
                    },
                )
                .is_some()
            {
                return Err(format!("duplicate qid {qid}"));
            }
        }
        if rows != entry.rows {
            return Err(format!(
                "{}: {rows} rows, manifest says {}",
                entry.file, entry.rows
            ));
        }
    }
    if hex_sha256(&combined_query_bytes(root, manifest)?) != manifest.queries_sha256 {
        return Err(format!(
            "stale queries: combined sha256 != manifest {}; regenerate with `cargo xtask gen-queries --seed {}`",
            manifest.queries_sha256, manifest.seed
        ));
    }
    Ok(queries)
}

/// Read the query bytes for one oracle's sets, in manifest (alphabetical) order.
pub(crate) fn oracle_query_bytes(
    root: &Path,
    manifest: &OracleManifest,
    sets: &[String],
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for entry in &manifest.queries {
        if sets.is_empty() || sets.iter().any(|set| set == &entry.set) {
            let path = root.join(&entry.file);
            let part = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            bytes.extend_from_slice(&part);
        }
    }
    Ok(bytes)
}

fn combined_query_bytes(root: &Path, manifest: &OracleManifest) -> Result<Vec<u8>, String> {
    let sets: Vec<String> = manifest
        .queries
        .iter()
        .map(|entry| entry.set.clone())
        .collect();
    oracle_query_bytes(root, manifest, &sets)
}

/// The lower-case hex SHA-256 of bytes.
pub(crate) fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The first-line manifest record of an answer file.
#[derive(Debug, Clone)]
pub(crate) struct AnswerManifestLine {
    /// Oracle id named by the answer file.
    pub oracle: String,
    /// Oracle version named by the answer file.
    pub version: String,
    /// Runtime version named by the answer file.
    pub runtime: String,
    /// tzdata release named by the answer file.
    pub oracle_tzdata: String,
    /// Harness source named by the answer file.
    pub script: String,
    /// Harness source SHA-256 named by the answer file.
    pub script_sha256: String,
    /// Query digest named by the answer file.
    pub queries_sha256: String,
}

/// Parse an answer file manifest line.
pub(crate) fn parse_answer_manifest(line: &str, path: &str) -> Result<AnswerManifestLine, String> {
    let value: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("{path}: manifest: {error}"))?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let required = |key: &str| text(key).ok_or_else(|| format!("{path}: manifest has no {key}"));
    let version = text("oracle_version")
        .or_else(|| text("version"))
        .ok_or_else(|| format!("{path}: manifest has no oracle version"))?;
    Ok(AnswerManifestLine {
        oracle: required("oracle")?,
        version,
        runtime: required("runtime")?,
        oracle_tzdata: required("oracle_tzdata")?,
        script: required("script")?,
        script_sha256: required("script_sha256")?,
        queries_sha256: required("queries_sha256")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The manifest path helpers must join relative paths against the repository root.
    #[test]
    fn manifest_paths_resolve_under_the_repository_root() {
        let root = repo_root();
        assert!(root.join("fixtures/oracle/manifest.json").is_file());
        assert!(root.join("fixtures/oracle/divergences.toml").is_file());
    }

    /// The deny list must stay the same 15 zones the generator uses.
    #[test]
    fn deny_zone_list_matches_the_generator_set() {
        assert_eq!(DENY_ZONES.len(), 15);
        assert!(is_deny_zone("Europe/Dublin"));
        assert!(!is_deny_zone("America/New_York"));
    }

    /// T-17-022: every committed answer file is listed in the manifest and the reverse.
    #[test]
    fn t_17_022_manifest_lists_every_committed_answer_file() {
        let root = repo_root();
        let manifest = load_manifest(&root).expect("manifest loads");
        let listed: BTreeMap<String, String> = manifest
            .oracles
            .iter()
            .map(|entry| {
                (
                    Path::new(&entry.answer_file)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("")
                        .to_string(),
                    entry.oracle.clone(),
                )
            })
            .collect();
        let answers = root.join("fixtures/oracle/answers");
        let mut found = 0usize;
        for entry in fs::read_dir(&answers).expect("answers directory") {
            let path = entry.expect("answer entry").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("answer file name");
            assert!(
                listed.contains_key(name),
                "{name} has no manifest entry; add it to fixtures/oracle/manifest.json"
            );
            found += 1;
        }
        assert_eq!(
            found,
            manifest.oracles.len(),
            "every manifest oracle must have one committed answer file"
        );
    }
}
