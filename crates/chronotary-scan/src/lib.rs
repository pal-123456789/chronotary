//! Repository scanner and reporters for Chronotary.

#![forbid(unsafe_code)]

mod classify;
mod extract;
mod finding;
mod meta;
mod walk;

pub mod report;

use std::path::{Path, PathBuf};

use chronotary_core::{
    Certifier, Dialect, Limits, LintCtx, LintFinding, ParseOptions, Runtime, Schedule, ScheduleRef,
    Severity, Span, ZoneSource, ZoneSpec, escape_for_display, lint, parse,
};
use jiff::Timestamp;

pub use extract::{Extracted, QuoteStyle, RawSpan};
pub use finding::{Confidence, Finding};
pub use meta::{LineEnding, SourceKind, SourceMeta};
pub use report::{
    LINT_URI, render_github, render_json, render_lint_github, render_lint_sarif, render_sarif,
    render_text,
};

use extract::Extraction;
use finding::{FindingDraft, canonical_expr, fingerprint, zone_name};

/// Output format requested by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// Human-readable grouped text.
    #[default]
    Text,
    /// `chronotary/scan/v1` JSON.
    Json,
    /// SARIF 2.1.0.
    Sarif,
    /// GitHub workflow-command annotations.
    Github,
}

/// One root passed to a multi-path scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanRoot {
    /// Filesystem path.
    pub path: std::path::PathBuf,
    /// Display prefix; empty in single-path mode.
    pub display: String,
}

/// YAML parser budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YamlBudget {
    /// Maximum alias events.
    pub max_aliases: usize,
    /// Maximum nesting depth.
    pub max_depth: usize,
    /// Maximum nodes.
    pub max_nodes: usize,
    /// Maximum documents per file.
    pub max_documents: usize,
    /// Maximum parser events.
    pub max_events: usize,
    /// Maximum replayed alias events.
    pub max_total_replayed_events: usize,
    /// Maximum alias replay stack depth.
    pub max_replay_stack_depth: usize,
}

impl Default for YamlBudget {
    fn default() -> Self {
        Self {
            max_aliases: 64,
            max_depth: 64,
            max_nodes: 100_000,
            max_documents: 4_096,
            max_events: 200_000,
            max_total_replayed_events: 10_000,
            max_replay_stack_depth: 16,
        }
    }
}

/// Scanner limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanLimits {
    /// Maximum file size in bytes.
    pub max_file_bytes: u64,
    /// Maximum regular files to scan.
    pub max_files: u32,
    /// Maximum directory depth.
    pub max_depth: usize,
    /// YAML budgets.
    pub yaml: YamlBudget,
    /// Maximum SARIF results.
    pub max_results: u32,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1_048_576,
            max_files: 10_000,
            max_depth: 32,
            yaml: YamlBudget::default(),
            max_results: 5_000,
        }
    }
}

/// Options for one repository scan.
#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// Output format.
    pub format: Format,
    /// Lowest severity that makes the command fail.
    pub fail_on: Severity,
    /// Runtime used for crontab files.
    pub runtime_crontab: Runtime,
    /// Default zone for crontab files.
    pub tz_crontab: Option<ZoneSpec>,
    /// Default zone for Kubernetes `CronJobs` without `timeZone`.
    pub assume_k8s_zone: Option<ZoneSpec>,
    /// Maximum schedules per file for collision analysis.
    pub collision_limit: u32,
    /// Glob patterns to exclude.
    pub exclude: Vec<String>,
    /// Limits.
    pub limits: ScanLimits,
    /// The current instant in Unix seconds, supplied by the caller.
    pub now: i64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            format: Format::Text,
            fail_on: Severity::Warning,
            runtime_crontab: Runtime::Cronie,
            tz_crontab: None,
            assume_k8s_zone: None,
            collision_limit: 200,
            exclude: Vec::new(),
            limits: ScanLimits::default(),
            now: 0,
        }
    }
}

/// Abilities the CLI injects into a scan.
pub trait Recheck {
    /// The certifier used for collision witnesses.
    fn certifier(&self) -> &dyn Certifier;
    /// Cross-parse one extracted expression; `Err` means a model mismatch.
    fn cross_parse(&self, text: &str, s: &Schedule) -> Result<(), String>;
}

/// A scan-level failure.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// The root path does not exist or cannot be read.
    #[error("input path not found")]
    NoInput,
    /// The text parser disagreed with the core parser.
    #[error("parse model mismatch: {0}")]
    Mismatch(String),
    /// Building the lint context or running the rules returned core diagnostics.
    #[error("lint failed: {0}")]
    Diagnostics(chronotary_core::Diagnostics),
}

impl ScanError {
    /// The process exit code this failure maps to.
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::NoInput => 66,
            Self::Mismatch(_) => 7,
            Self::Diagnostics(diagnostics) => i32::from(diagnostics.exit_class() as u8),
        }
    }
}

/// A scanner note not tied to a schedule finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanNote {
    /// File URI.
    pub file: String,
    /// One-based line.
    pub line: u32,
    /// One-based UTF-16 column.
    pub col: u32,
    /// Escaped message.
    pub message: String,
}

impl ScanNote {
    /// Build a note.
    pub(crate) fn new(file: &str, line: u32, col: u32, message: &str) -> Self {
        Self {
            file: file.to_string(),
            line,
            col,
            message: escape_for_display(message).into_owned(),
        }
    }
}

/// One extracted schedule in the inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleEntry {
    /// File URI.
    pub file: String,
    /// One-based line.
    pub line: u32,
    /// One-based UTF-16 column.
    pub col: u32,
    /// Source kind.
    pub kind: SourceKind,
    /// Job or workflow name.
    pub name: Option<String>,
    /// Expression text.
    pub expr: String,
    /// Dialect.
    pub dialect: Dialect,
    /// Runtime.
    pub runtime: Runtime,
    /// Canonical zone name, when one was supplied.
    pub zone: Option<String>,
    /// Where the zone came from.
    pub zone_source: String,
}

/// Findings and schedules of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileReport {
    /// Root-relative display path.
    pub path: String,
    /// Percent-encoded URI used by JSON and SARIF.
    pub uri: String,
    /// Classified kind, when known.
    pub kind: Option<SourceKind>,
    /// Findings sorted by line, column and rule.
    pub findings: Vec<Finding>,
    /// Extracted schedules sorted by line and column.
    pub schedules: Vec<ScheduleEntry>,
}

/// Totals for a scan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanStats {
    /// Files visited.
    pub files_scanned: usize,
    /// Schedules extracted.
    pub schedules_found: usize,
    /// Error findings.
    pub errors: usize,
    /// Warning findings.
    pub warnings: usize,
    /// Note findings.
    pub notes: usize,
}

/// One proved `would-fix` replacement for SARIF (OD-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SarifFix {
    /// Artifact URI of the finding this fix belongs to.
    pub file: String,
    /// Rule id of the owning finding.
    pub rule: String,
    /// One-based line of the owning finding.
    pub line: u32,
    /// One-based UTF-16 column of the owning finding.
    pub col: u32,
    /// SARIF fix description.
    pub description: String,
    /// One-based line of the replaced region.
    pub start_line: u32,
    /// One-based UTF-16 column of the replaced region.
    pub start_column: u32,
    /// One-based end line of the replaced region.
    pub end_line: u32,
    /// One-based UTF-16 end column (exclusive) of the replaced region.
    pub end_column: u32,
    /// Replacement text.
    pub inserted_text: String,
}

/// A witness echoed in a SARIF refusal property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SarifWitness {
    /// UTC instant.
    pub utc: String,
    /// Whether the left side fires.
    pub left_fires: bool,
    /// Whether the right side fires.
    pub right_fires: bool,
    /// The certifying oracle's name, when certified.
    pub certified_by: Option<String>,
}

/// One refused fix for the SARIF `properties.fix_refusal` property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SarifFixRefusal {
    /// Artifact URI of the finding this refusal belongs to.
    pub file: String,
    /// Rule id of the owning finding.
    pub rule: String,
    /// One-based line of the owning finding.
    pub line: u32,
    /// One-based UTF-16 column of the owning finding.
    pub col: u32,
    /// The lint-fix outcome word.
    pub outcome: String,
    /// A short reason, when one is known.
    pub reason: Option<String>,
    /// The certified witness, when the refusal has one.
    pub witness: Option<SarifWitness>,
}

/// The result of scanning one tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanReport {
    /// Root path as supplied.
    pub root: String,
    /// Additional roots in multi-path mode; omitted by JSON in single mode.
    pub roots: Vec<String>,
    /// Per-file reports sorted by path.
    pub files: Vec<FileReport>,
    /// Scanner notes.
    pub notes: Vec<ScanNote>,
    /// Totals.
    pub stats: ScanStats,
    /// Maximum SARIF results.
    pub max_results: u32,
    /// Proved `would-fix` entries for `lint --path --fix --dry-run --format sarif`.
    pub fixes: Vec<SarifFix>,
    /// Refused fixes for the same SARIF run; they only reach `properties.fix_refusal`.
    pub fix_refusals: Vec<SarifFixRefusal>,
}

impl ScanReport {
    /// Iterate all findings in report order.
    pub fn findings(&self) -> impl Iterator<Item = &Finding> {
        self.files.iter().flat_map(|file| file.findings.iter())
    }

    /// Whether any finding is at or above `fail_on`.
    pub fn fails(&self, fail_on: Severity) -> bool {
        self.findings()
            .any(|finding| severity_rank(finding.severity) >= severity_rank(fail_on))
    }
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
        Severity::Note => 0,
    }
}

struct Processed {
    report: Option<FileReport>,
    notes: Vec<ScanNote>,
}

/// Scan one repository tree.
pub fn scan(
    root: &Path,
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
) -> Result<ScanReport, ScanError> {
    scan_paths(
        &[ScanRoot {
            path: root.to_path_buf(),
            display: String::new(),
        }],
        opts,
        recheck,
    )
}

/// Scan one or more roots and merge them into one deterministic report.
#[expect(clippy::too_many_lines)]
pub fn scan_paths(
    roots: &[ScanRoot],
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
) -> Result<ScanReport, ScanError> {
    if roots.is_empty() {
        return Err(ScanError::NoInput);
    }
    let multi = roots.len() >= 2 || roots.iter().any(|root| !root.display.is_empty());
    if !multi {
        let root = &roots[0];
        let metadata = std::fs::metadata(&root.path).map_err(|_| ScanError::NoInput)?;
        let root_is_file = metadata.is_file();
        let root_dir = if root_is_file {
            root.path.parent().unwrap_or(Path::new("."))
        } else {
            root.path.as_path()
        };
        let prefix = walk::classification_prefix(root_dir);
        let uri_prefix = walk::uri_prefix_for(&root.path, root_is_file);
        let entries = walk::collect_entries(&root.path, root_is_file, opts, &prefix);
        let run = ScanRun::new(opts, recheck, uri_prefix);
        let (files, notes, files_scanned) = run.execute(entries)?;
        return Ok(assemble_report(
            &root.path,
            Vec::new(),
            files,
            notes,
            files_scanned,
            opts,
        ));
    }
    let mut rows: Vec<(String, usize, walk::WalkEntry)> = Vec::new();
    for (index, root) in roots.iter().enumerate() {
        let metadata = std::fs::metadata(&root.path).map_err(|_| ScanError::NoInput)?;
        let root_is_file = metadata.is_file();
        let root_dir = if root_is_file {
            root.path.parent().unwrap_or(Path::new("."))
        } else {
            root.path.as_path()
        };
        let prefix = walk::classification_prefix(root_dir);
        let entries = walk::collect_entries(&root.path, root_is_file, opts, &prefix);
        for entry in entries {
            let display = match &entry {
                walk::WalkEntry::File(file) | walk::WalkEntry::Symlink(file) => {
                    multi_display(&root.display, &file.rel, root_is_file)
                }
                walk::WalkEntry::Error { rel, .. } => {
                    multi_display(&root.display, rel, root_is_file)
                }
            };
            rows.push((display, index, entry));
        }
    }
    rows.sort_by(|left, right| {
        (
            left.0.as_str(),
            std::cmp::Reverse(roots[left.1].display.len()),
            left.1,
        )
            .cmp(&(
                right.0.as_str(),
                std::cmp::Reverse(roots[right.1].display.len()),
                right.1,
            ))
    });
    let mut seen = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for (display, _, entry) in rows {
        if !seen.insert(display.clone()) {
            continue;
        }
        entries.push(rewrite_entry(entry, &display));
    }
    let run = ScanRun::new(opts, recheck, String::new());
    let (files, notes, files_scanned) = run.execute(entries)?;
    let mut displays: Vec<String> = roots.iter().map(|root| root.display.clone()).collect();
    displays.sort();
    Ok(assemble_report(
        Path::new("."),
        displays,
        files,
        notes,
        files_scanned,
        opts,
    ))
}

fn multi_display(prefix: &str, rel: &str, root_is_file: bool) -> String {
    if root_is_file {
        return prefix.to_string();
    }
    if prefix.is_empty() || prefix == "." {
        rel.to_string()
    } else if rel.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}/{rel}")
    }
}

fn encode_display_path(display: &str) -> String {
    display
        .split('/')
        .map(|component| walk::percent_encode(std::ffi::OsStr::new(component)))
        .collect::<Vec<_>>()
        .join("/")
}

fn rewrite_entry(entry: walk::WalkEntry, display: &str) -> walk::WalkEntry {
    let uri = encode_display_path(display);
    match entry {
        walk::WalkEntry::File(mut file) => {
            file.rel = display.to_string();
            file.rel_uri = uri;
            walk::WalkEntry::File(file)
        }
        walk::WalkEntry::Symlink(mut file) => {
            file.rel = display.to_string();
            file.rel_uri = uri;
            walk::WalkEntry::Symlink(file)
        }
        walk::WalkEntry::Error { .. } => walk::WalkEntry::Error {
            rel: display.to_string(),
            rel_uri: uri,
        },
    }
}

/// Extract schedules from an in-memory document, classified by its path hint.
pub fn extract_in_memory(path_hint: &str, text: &str) -> Vec<Extracted> {
    let rel = path_hint.replace('\\', "/");
    let content = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(classified) = classify::classify_detail(&rel, content.as_bytes()) else {
        return Vec::new();
    };
    let opts = ScanOptions::default();
    extract_for(&rel, content, &opts, classified).schedules
}

/// Extract schedules from an in-memory document using a known source kind and
/// crontab layout (used by `lint --fix`'s re-extraction check).
pub fn extract_in_memory_kind(
    kind: SourceKind,
    system_tab: bool,
    rel: &str,
    text: &str,
    opts: &ScanOptions,
) -> Vec<Extracted> {
    let classified = classify::Classified {
        kind,
        system_tab,
        sniffed: false,
    };
    extract_for(rel, text, opts, classified).schedules
}

/// One file read for `lint --fix`, with its raw value spans and bytes.
#[derive(Clone, Debug)]
pub struct RawFile {
    /// Host path of the file.
    pub path: PathBuf,
    /// Root-relative display path with `/` separators.
    pub rel: String,
    /// Report URI (root prefix plus percent-encoded path).
    pub uri: String,
    /// Classified source kind.
    pub kind: SourceKind,
    /// Whether a crontab has a user field.
    pub system_tab: bool,
    /// The full original file bytes, including a BOM when present.
    pub bytes: Vec<u8>,
    /// Whether the file starts with a UTF-8 BOM.
    pub bom: bool,
    /// UTF-8 file content with the BOM stripped.
    pub content: String,
    /// Whether the path itself is a symbolic link.
    pub symlink: bool,
    /// Extracted schedules, in file order, with `raw` spans.
    pub schedules: Vec<Extracted>,
}

/// Walk a path exactly like [`scan`], but return raw extractions for fixes.
///
/// The walk, classification and extraction budgets are the scanner's own.
/// Symbolic links inside a directory are not followed (as in `scan`); a path
/// that names a link directly is read so the caller can report it as skipped.
pub fn extract_raw(root: &Path, opts: &ScanOptions) -> Result<Vec<RawFile>, ScanError> {
    let metadata = std::fs::metadata(root).map_err(|_| ScanError::NoInput)?;
    let root_is_file = metadata.is_file();
    let root_dir = if root_is_file {
        root.parent().unwrap_or(Path::new("."))
    } else {
        root
    };
    let prefix = walk::classification_prefix(root_dir);
    let uri_prefix = walk::uri_prefix_for(root, root_is_file);
    let entries = walk::collect_entries(root, root_is_file, opts, &prefix);
    let mut files = Vec::new();
    for entry in entries {
        let walk::WalkEntry::File(file) = entry else {
            continue;
        };
        let size = std::fs::metadata(&file.path).map_or(0, |meta| meta.len());
        if size > opts.limits.max_file_bytes {
            continue;
        }
        let Ok(bytes) = std::fs::read(&file.path) else {
            continue;
        };
        let (bom, content_bytes) = strip_bom(&bytes);
        let Ok(text) = std::str::from_utf8(content_bytes) else {
            continue;
        };
        let content = text.to_string();
        let Some(classified) = classify::classify_detail(&file.match_path, content_bytes) else {
            continue;
        };
        let kind = classified.kind;
        let system_tab = classified.system_tab;
        let mut schedules = extract_for(&file.rel, text, opts, classified).schedules;
        for extracted in &mut schedules {
            apply_options(extracted, opts, kind);
        }
        let symlink =
            std::fs::symlink_metadata(&file.path).is_ok_and(|meta| meta.file_type().is_symlink());
        let uri = join_uri(&uri_prefix, &file.rel_uri);
        files.push(RawFile {
            path: file.path,
            rel: file.rel,
            uri,
            kind,
            system_tab,
            bytes,
            bom,
            content,
            symlink,
            schedules,
        });
    }
    Ok(files)
}

/// Scan one in-memory document exactly like a file, without touching the filesystem.
pub fn scan_document(
    uri: &str,
    path_hint: &str,
    text: &str,
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
) -> Result<FileReport, ScanError> {
    let rel = path_hint.replace('\\', "/");
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > opts.limits.max_file_bytes {
        return Ok(single_finding_report(
            &rel,
            uri,
            None,
            FindingDraft::at(
                "SC002",
                1,
                1,
                1,
                2,
                format!(
                    "file skipped: larger than {} bytes",
                    opts.limits.max_file_bytes
                ),
            ),
        ));
    }
    let (bom, content) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let Some(classified) = classify::classify_detail(&rel, content.as_bytes()) else {
        if bom {
            return Ok(single_finding_report(
                &rel,
                uri,
                None,
                FindingDraft::at("SC007", 1, 1, 1, 2, "byte-order mark stripped".to_string()),
            ));
        }
        return Ok(FileReport {
            path: rel,
            uri: uri.to_string(),
            kind: None,
            findings: Vec::new(),
            schedules: Vec::new(),
        });
    };
    let processed = process_classified(&rel, uri, content, bom, classified, opts, recheck)?;
    Ok(processed.report.unwrap_or(FileReport {
        path: rel,
        uri: uri.to_string(),
        kind: None,
        findings: Vec::new(),
        schedules: Vec::new(),
    }))
}

/// The help URL of one scanner or lint rule at a release version.
pub fn rule_help_uri(rule: &str, version: &str) -> Option<String> {
    meta::rule(rule).map(|meta| meta.help_uri(version))
}

struct ScanRun<'a> {
    opts: &'a ScanOptions,
    recheck: Option<&'a dyn Recheck>,
    uri_prefix: String,
    files: Vec<FileReport>,
    notes: Vec<ScanNote>,
    files_scanned: usize,
    regular: usize,
    max_files: usize,
}

impl<'a> ScanRun<'a> {
    fn new(opts: &'a ScanOptions, recheck: Option<&'a dyn Recheck>, uri_prefix: String) -> Self {
        Self {
            opts,
            recheck,
            uri_prefix,
            files: Vec::new(),
            notes: Vec::new(),
            files_scanned: 0,
            regular: 0,
            max_files: usize::try_from(opts.limits.max_files).unwrap_or(usize::MAX),
        }
    }

    fn execute(
        mut self,
        entries: Vec<walk::WalkEntry>,
    ) -> Result<(Vec<FileReport>, Vec<ScanNote>, usize), ScanError> {
        for entry in entries {
            if !self.handle_entry(entry)? {
                break;
            }
        }
        Ok((self.files, self.notes, self.files_scanned))
    }

    fn handle_entry(&mut self, entry: walk::WalkEntry) -> Result<bool, ScanError> {
        match entry {
            walk::WalkEntry::File(file) => self.handle_file(&file),
            walk::WalkEntry::Symlink(file) => {
                let uri = join_uri(&self.uri_prefix, &file.rel_uri);
                self.files.push(single_finding_report(
                    &file.rel,
                    &uri,
                    None,
                    FindingDraft::at("SC006", 1, 1, 1, 2, "symlink not followed".to_string()),
                ));
                Ok(true)
            }
            walk::WalkEntry::Error { rel, rel_uri } => {
                let uri = join_uri(&self.uri_prefix, &rel_uri);
                self.files.push(single_finding_report(
                    &rel,
                    &uri,
                    None,
                    FindingDraft::at("SC001", 1, 1, 1, 2, "path could not be walked".to_string()),
                ));
                Ok(true)
            }
        }
    }

    fn handle_file(&mut self, file: &walk::WalkFile) -> Result<bool, ScanError> {
        if self.regular >= self.max_files {
            let uri = join_uri(&self.uri_prefix, &file.rel_uri);
            self.files.push(single_finding_report(
                &file.rel,
                &uri,
                None,
                FindingDraft::at(
                    "SC003",
                    1,
                    1,
                    1,
                    2,
                    format!("scan stopped at {} files; scan truncated", self.max_files),
                ),
            ));
            return Ok(false);
        }
        self.regular = self.regular.saturating_add(1);
        self.files_scanned = self.files_scanned.saturating_add(1);
        let processed = process_file(file, self.opts, self.recheck, &self.uri_prefix)?;
        self.notes.extend(processed.notes);
        if let Some(report) = processed.report {
            self.files.push(report);
        }
        Ok(true)
    }
}

fn assemble_report(
    root: &Path,
    roots: Vec<String>,
    mut files: Vec<FileReport>,
    mut notes: Vec<ScanNote>,
    files_scanned: usize,
    opts: &ScanOptions,
) -> ScanReport {
    files.sort_by(|left, right| left.path.cmp(&right.path));
    for file in &mut files {
        sort_file_report(file);
    }
    notes.sort_by(|left, right| {
        (
            left.file.as_str(),
            left.line,
            left.col,
            left.message.as_str(),
        )
            .cmp(&(
                right.file.as_str(),
                right.line,
                right.col,
                right.message.as_str(),
            ))
    });
    let stats = stats_for(&files, files_scanned);
    ScanReport {
        root: root.to_string_lossy().replace('\\', "/"),
        roots,
        files,
        notes,
        stats,
        max_results: opts.limits.max_results,
        fixes: Vec::new(),
        fix_refusals: Vec::new(),
    }
}

fn sort_file_report(file: &mut FileReport) {
    file.findings.sort_by(|left, right| {
        (left.line, left.col, left.rule.as_str()).cmp(&(right.line, right.col, right.rule.as_str()))
    });
    file.schedules.sort_by_key(|left| (left.line, left.col));
}

fn stats_for(files: &[FileReport], files_scanned: usize) -> ScanStats {
    let mut stats = ScanStats {
        files_scanned,
        ..ScanStats::default()
    };
    for file in files {
        for finding in &file.findings {
            match finding.severity {
                Severity::Error => stats.errors = stats.errors.saturating_add(1),
                Severity::Warning => stats.warnings = stats.warnings.saturating_add(1),
                Severity::Note => stats.notes = stats.notes.saturating_add(1),
            }
        }
        stats.schedules_found = stats.schedules_found.saturating_add(file.schedules.len());
    }
    stats
}

fn join_uri(prefix: &str, rel_uri: &str) -> String {
    if prefix.is_empty() {
        rel_uri.to_string()
    } else {
        format!("{prefix}/{rel_uri}")
    }
}

fn single_finding_report(
    rel: &str,
    uri: &str,
    kind: Option<SourceKind>,
    draft: FindingDraft,
) -> FileReport {
    FileReport {
        path: rel.to_string(),
        uri: uri.to_string(),
        kind,
        findings: vec![finish_finding(draft, uri, kind)],
        schedules: Vec::new(),
    }
}

struct FileParts {
    drafts: Vec<FindingDraft>,
    schedules: Vec<ScheduleEntry>,
    notes: Vec<ScanNote>,
}

impl FileParts {
    fn new() -> Self {
        Self {
            drafts: Vec::new(),
            schedules: Vec::new(),
            notes: Vec::new(),
        }
    }
}

fn single_processed(
    file: &walk::WalkFile,
    uri: &str,
    rule: &'static str,
    message: String,
) -> Processed {
    Processed {
        report: Some(single_finding_report(
            &file.rel,
            uri,
            None,
            FindingDraft::at(rule, 1, 1, 1, 2, message),
        )),
        notes: Vec::new(),
    }
}

fn process_file(
    file: &walk::WalkFile,
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
    uri_prefix: &str,
) -> Result<Processed, ScanError> {
    let uri = join_uri(uri_prefix, &file.rel_uri);
    let size = std::fs::metadata(&file.path).map_or(0, |meta| meta.len());
    if size > opts.limits.max_file_bytes {
        return Ok(single_processed(
            file,
            &uri,
            "SC002",
            format!(
                "file skipped: larger than {} bytes",
                opts.limits.max_file_bytes
            ),
        ));
    }
    let bytes = match std::fs::read(&file.path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Ok(single_processed(
                file,
                &uri,
                "SC001",
                format!(
                    "file could not be read: {}",
                    escape_for_display(&error.to_string())
                ),
            ));
        }
    };
    let (bom, content) = strip_bom(&bytes);
    let Ok(text) = std::str::from_utf8(content) else {
        return Ok(single_processed(
            file,
            &uri,
            "SC007",
            "not valid UTF-8; skipped".to_string(),
        ));
    };
    let Some(classified) = classify::classify_detail(&file.match_path, content) else {
        if bom {
            return Ok(single_processed(
                file,
                &uri,
                "SC007",
                "byte-order mark stripped".to_string(),
            ));
        }
        return Ok(Processed {
            report: None,
            notes: Vec::new(),
        });
    };
    process_classified(&file.rel, &uri, text, bom, classified, opts, recheck)
}

fn process_classified(
    rel: &str,
    uri: &str,
    text: &str,
    bom: bool,
    classified: classify::Classified,
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
) -> Result<Processed, ScanError> {
    let kind = classified.kind;
    let mut parts = FileParts::new();
    if bom {
        // EC-SCAN-040: a BOM makes cronie drop the first line of a crontab.
        let message = if matches!(kind, SourceKind::Crontab | SourceKind::CronD) {
            "byte-order mark stripped; cronie ignores the first line of this file"
        } else {
            "byte-order mark stripped"
        };
        parts
            .drafts
            .push(FindingDraft::at("SC007", 1, 1, 1, 2, message.to_string()));
    }
    if classified.sniffed {
        parts
            .notes
            .push(ScanNote::new(uri, 1, 1, "classified by content"));
    }
    let extraction = extract_for(rel, text, opts, classified);
    parts.drafts.extend(extraction.findings);
    for mut note in extraction.notes {
        note.file = uri.to_string();
        parts.notes.push(note);
    }
    process_schedules(extraction.schedules, opts, recheck, uri, kind, &mut parts)?;
    let findings = parts
        .drafts
        .into_iter()
        .map(|draft| finish_finding(draft, uri, Some(kind)))
        .collect();
    let report = FileReport {
        path: rel.to_string(),
        uri: uri.to_string(),
        kind: Some(kind),
        findings,
        schedules: parts.schedules,
    };
    Ok(Processed {
        report: Some(report),
        notes: parts.notes,
    })
}

fn strip_bom(bytes: &[u8]) -> (bool, &[u8]) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (true, bytes.get(3..).unwrap_or(&[]))
    } else {
        (false, bytes)
    }
}

fn extract_for(
    rel: &str,
    text: &str,
    opts: &ScanOptions,
    classified: classify::Classified,
) -> Extraction {
    match classified.kind {
        SourceKind::GhaWorkflow => {
            extract::gha::extract_gha_with_budget(text, rel, &opts.limits.yaml)
        }
        SourceKind::K8sCronJob => {
            extract::k8s::extract_k8s_with_budget(text, rel, &opts.limits.yaml)
        }
        SourceKind::Crontab | SourceKind::CronD => extract::crontab::extract_crontab_inner_runtime(
            text,
            rel,
            classified.system_tab,
            opts.runtime_crontab,
        ),
        SourceKind::Timer => extract::systemd::extract_systemd(text, rel),
        SourceKind::Terraform => extract::aws::extract_terraform(text, rel),
        SourceKind::Sam => extract::aws::extract_sam(text, rel, &opts.limits.yaml),
        SourceKind::Serverless => extract::aws::extract_serverless(text, rel, &opts.limits.yaml),
        SourceKind::Expression => Extraction::default(),
    }
}

fn process_schedules(
    schedules: Vec<Extracted>,
    opts: &ScanOptions,
    recheck: Option<&dyn Recheck>,
    uri: &str,
    kind: SourceKind,
    parts: &mut FileParts,
) -> Result<(), ScanError> {
    let mut parsed: Vec<(Extracted, Schedule)> = Vec::new();
    for mut extracted in schedules {
        apply_options(&mut extracted, opts, kind);
        let parse_options = ParseOptions {
            dialect: extracted.dialect,
            runtime: Some(extracted.runtime),
            zone: extracted.zone.clone(),
            limits: Limits::default(),
        };
        match parse(&extracted.expr, &parse_options) {
            Err(diagnostics) => {
                let rule = parse_error_rule(kind);
                for diagnostic in diagnostics.0 {
                    parts
                        .drafts
                        .push(parse_error_draft(&extracted, &diagnostic, rule));
                }
            }
            Ok(schedule) => {
                if let Some(recheck) = recheck
                    && let Err(message) = recheck.cross_parse(&extracted.expr, &schedule)
                {
                    return Err(ScanError::Mismatch(message));
                }
                parsed.push((extracted, schedule));
            }
        }
    }
    let collision_skipped = u32::try_from(parsed.len()).unwrap_or(u32::MAX) > opts.collision_limit;
    if collision_skipped {
        parts.notes.push(ScanNote::new(
            uri,
            1,
            1,
            &format!(
                "collision analysis skipped ({} > {})",
                parsed.len(),
                opts.collision_limit
            ),
        ));
    }
    for index in 0..parsed.len() {
        let (extracted, schedule) = &parsed[index];
        let peers = earlier_peers(&parsed, index, collision_skipped);
        let certifier = recheck.map(Recheck::certifier);
        for finding in lint_schedule(schedule, extracted, &peers, certifier, opts.now)? {
            parts.drafts.push(lint_draft(extracted, &finding));
        }
        parts
            .schedules
            .push(schedule_entry(extracted, schedule, uri, kind));
        for mut note in extracted.notes.clone() {
            note.file = uri.to_string();
            parts.notes.push(note);
        }
    }
    Ok(())
}

fn parse_error_rule(kind: SourceKind) -> &'static str {
    if kind == SourceKind::Timer {
        "SC009"
    } else {
        "SC008"
    }
}

fn earlier_peers(
    parsed: &[(Extracted, Schedule)],
    index: usize,
    collision_skipped: bool,
) -> Vec<ScheduleRef<'_>> {
    if collision_skipped {
        return Vec::new();
    }
    parsed[..index]
        .iter()
        .map(|(earlier, schedule)| ScheduleRef {
            schedule,
            name: earlier.name.as_deref(),
            line: Some(earlier.line),
            policy: None,
        })
        .collect()
}

fn apply_options(extracted: &mut Extracted, opts: &ScanOptions, kind: SourceKind) {
    if matches!(kind, SourceKind::Crontab | SourceKind::CronD) {
        extracted.runtime = opts.runtime_crontab;
    }
    if extracted.zone.is_some() {
        return;
    }
    if kind == SourceKind::K8sCronJob
        && let Some(zone) = opts.assume_k8s_zone.as_ref()
    {
        extracted.zone = Some(zone.clone());
        extracted.zone_source = ZoneSource::Flag;
    }
    if matches!(kind, SourceKind::Crontab | SourceKind::CronD)
        && let Some(zone) = opts.tz_crontab.as_ref()
    {
        extracted.zone = Some(zone.clone());
        extracted.zone_source = ZoneSource::Flag;
    }
}

fn schedule_entry(
    extracted: &Extracted,
    schedule: &Schedule,
    uri: &str,
    kind: SourceKind,
) -> ScheduleEntry {
    let effective_source = if schedule.flags.tz_prefix {
        ZoneSource::Prefix
    } else {
        extracted.zone_source
    };
    let zone = schedule.zone.as_ref().map(zone_name);
    let zone_source = if zone.is_none() {
        "assumed".to_string()
    } else {
        match effective_source {
            ZoneSource::YamlKey => {
                if kind == SourceKind::K8sCronJob {
                    "timeZone".to_string()
                } else {
                    "timezone".to_string()
                }
            }
            ZoneSource::CronTz | ZoneSource::Prefix => "CRON_TZ".to_string(),
            ZoneSource::Flag => "config".to_string(),
            ZoneSource::None => "assumed".to_string(),
        }
    };
    ScheduleEntry {
        file: uri.to_string(),
        line: extracted.line,
        col: extracted.col_utf16,
        kind: extracted.meta.kind,
        name: extracted.name.clone(),
        expr: extracted.expr.clone(),
        dialect: extracted.dialect,
        runtime: extracted.runtime,
        zone,
        zone_source,
    }
}

fn lint_schedule(
    schedule: &Schedule,
    extracted: &Extracted,
    peers: &[ScheduleRef<'_>],
    certifier: Option<&dyn Certifier>,
    now: i64,
) -> Result<Vec<LintFinding>, ScanError> {
    let now = Timestamp::from_second(now).map_err(|error| {
        ScanError::Diagnostics(chronotary_core::Diagnostics::one(
            chronotary_core::Diagnostic::new(chronotary_core::ErrorCode::BadInstant)
                .arg("detail", error.to_string()),
        ))
    })?;
    let cx = LintCtx::for_schedule(schedule, None, now, &extracted.meta)
        .map_err(ScanError::Diagnostics)?
        .with_peers(peers)
        .with_certifier(certifier);
    let mut cx = cx;
    lint(schedule, &mut cx).map_err(ScanError::Diagnostics)
}

fn lint_draft(extracted: &Extracted, finding: &LintFinding) -> FindingDraft {
    let expr = &extracted.expr;
    let span = finding.span.unwrap_or_else(|| Span {
        start: 0,
        end: u32::try_from(expr.len()).unwrap_or(u32::MAX),
    });
    let start_col = extracted
        .col_utf16
        .saturating_add(utf16_prefix(expr, span.start));
    let end_col = extracted
        .col_utf16
        .saturating_add(utf16_prefix(expr, span.end));
    let mut draft = FindingDraft::at(
        &finding.rule.to_string(),
        extracted.line,
        start_col,
        extracted.line,
        end_col.max(start_col.saturating_add(1)),
        lint_message(finding),
    );
    draft.expr.clone_from(expr);
    draft.dialect = Some(extracted.dialect);
    draft.runtime = Some(extracted.runtime);
    draft.zone = extracted.zone.as_ref().map(zone_name);
    draft.evidence = finding
        .evidence
        .as_ref()
        .map(chronotary_core::Evidence::text);
    draft
}

fn lint_message(finding: &LintFinding) -> String {
    match finding.help.as_deref() {
        Some(help) => finding.message.strip_suffix(help).map_or_else(
            || finding.message.clone(),
            |text| text.trim_end().to_string(),
        ),
        None => finding.message.clone(),
    }
}

fn parse_error_draft(
    extracted: &Extracted,
    diagnostic: &chronotary_core::Diagnostic,
    rule: &'static str,
) -> FindingDraft {
    let expr = &extracted.expr;
    let span = diagnostic.span.unwrap_or_else(|| Span {
        start: 0,
        end: u32::try_from(expr.len()).unwrap_or(u32::MAX),
    });
    let start_col = extracted
        .col_utf16
        .saturating_add(utf16_prefix(expr, span.start));
    let end_col = extracted
        .col_utf16
        .saturating_add(utf16_prefix(expr, span.end));
    let mut message = format!("{}: {}", diagnostic.code.as_str(), diagnostic.message);
    if let Some(hint) = diagnostic.hint.as_deref() {
        message.push_str("; hint: ");
        message.push_str(hint);
    }
    if let Some(echo) = diagnostic.echo.as_deref() {
        message.push_str("; echo: ");
        message.push_str(echo);
    }
    let mut draft = FindingDraft::at(
        rule,
        extracted.line,
        start_col,
        extracted.line,
        end_col.max(start_col.saturating_add(1)),
        message,
    );
    draft.expr.clone_from(expr);
    draft.dialect = Some(extracted.dialect);
    draft.runtime = Some(extracted.runtime);
    draft.zone = extracted.zone.as_ref().map(zone_name);
    draft
}

fn utf16_prefix(text: &str, byte: u32) -> u32 {
    let mut index = usize::try_from(byte).unwrap_or(usize::MAX).min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index = index.saturating_sub(1);
    }
    u32::try_from(
        text.get(..index)
            .map_or(0, |prefix| prefix.encode_utf16().count()),
    )
    .unwrap_or(u32::MAX)
}

fn finish_finding(draft: FindingDraft, uri: &str, kind: Option<SourceKind>) -> Finding {
    let meta = meta::rule(&draft.rule);
    let severity = meta.map_or(Severity::Error, |rule| rule.severity);
    let confidence = meta.map_or(Confidence::Certain, |rule| rule.confidence);
    let (default_dialect, default_runtime) = kind_origin(kind);
    let dialect = draft.dialect.or(default_dialect);
    let runtime = draft.runtime.or(default_runtime);
    let canonical = canonical_expr(dialect, runtime, &draft.expr);
    let zone_text = draft.zone.clone().unwrap_or_default();
    let fingerprint = fingerprint(&draft.rule, uri, &canonical, &zone_text);
    Finding {
        id: format!("{}:{}:{}:{}", draft.rule, uri, draft.line, draft.col),
        rule: draft.rule,
        file: uri.to_string(),
        line: draft.line,
        col: draft.col,
        end_line: draft.end_line,
        end_col: draft.end_col,
        severity,
        message: draft.message,
        expr: draft.expr,
        dialect,
        runtime,
        zone: draft.zone,
        fingerprint,
        confidence,
        evidence: draft.evidence,
    }
}

fn kind_origin(kind: Option<SourceKind>) -> (Option<Dialect>, Option<Runtime>) {
    match kind {
        Some(SourceKind::GhaWorkflow) => (Some(Dialect::Gha), Some(Runtime::Gha)),
        Some(SourceKind::K8sCronJob) => (Some(Dialect::K8s), Some(Runtime::K8s)),
        Some(SourceKind::Crontab | SourceKind::CronD) => {
            (Some(Dialect::Vixie), Some(Runtime::Cronie))
        }
        Some(SourceKind::Timer) => (Some(Dialect::Systemd), Some(Runtime::Systemd)),
        Some(SourceKind::Terraform | SourceKind::Sam | SourceKind::Serverless) => {
            (Some(Dialect::Aws), None)
        }
        Some(SourceKind::Expression) | None => (None, None),
    }
}
