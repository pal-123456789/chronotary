//! End-to-end scanner, reporter and Recheck tests.

// Test ids covered here: T-15-016 T-15-017 T-15-018 T-15-019 T-15-021 T-15-022
// T-15-023 T-15-024 T-15-025 T-15-026 T-15-030 T-15-031 T-15-032 T-15-039
// T-15-040 T-15-041 T-15-046 T-15-049 T-15-051 T-15-052 T-15-053.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use chronotary_core::{Certifier, CertifyError, Dialect, Runtime, Schedule, ZoneSpec};
use chronotary_engine::{CrossParse, OracleCertifier, cross_parse};
use chronotary_oracle::text::ODialect;
use chronotary_scan::{
    Recheck, ScanError, ScanOptions, ScanReport, render_json, render_sarif, render_text, scan,
};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "chronotary-scan-{name}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self { root }
    }

    fn write(&self, rel: &str, content: impl AsRef<[u8]>) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("temp parent");
        }
        fs::write(path, content).expect("temp file");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct FakeCertifier;

impl Certifier for FakeCertifier {
    fn fires_at(
        &self,
        _s: &Schedule,
        _zone: &ZoneSpec,
        _row_id: &str,
        _instant: i64,
    ) -> Result<bool, CertifyError> {
        Err(CertifyError::Unsupported("test certifier"))
    }

    fn explain_at(&self, _s: &Schedule, _zone: &ZoneSpec, _row_id: &str, _instant: i64) -> String {
        String::new()
    }

    fn name(&self) -> &'static str {
        "test-certifier"
    }
}

struct TestRecheck {
    fail: bool,
    calls: AtomicUsize,
}

impl Recheck for TestRecheck {
    fn certifier(&self) -> &dyn Certifier {
        &FakeCertifier
    }

    fn cross_parse(&self, _text: &str, _s: &Schedule) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            Err("test text mismatch".to_string())
        } else {
            Ok(())
        }
    }
}

/// The production-shaped double: the scanner passes every parsed expression to the
/// engine's clean-room text check; an unmodelled input is W010, not a mismatch.
struct EngineRecheck {
    certifier: OracleCertifier,
    calls: AtomicUsize,
    rejected: AtomicUsize,
}

impl EngineRecheck {
    fn new() -> Self {
        Self {
            certifier: OracleCertifier,
            calls: AtomicUsize::new(0),
            rejected: AtomicUsize::new(0),
        }
    }
}

impl Recheck for EngineRecheck {
    fn certifier(&self) -> &dyn Certifier {
        &self.certifier
    }

    fn cross_parse(&self, text: &str, s: &Schedule) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let Some(dialect) = oracle_dialect(s) else {
            return Ok(());
        };
        match cross_parse(text, dialect, s) {
            CrossParse::Agree => Ok(()),
            CrossParse::OracleRejected(_) => {
                self.rejected.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            CrossParse::Mismatch { .. } => Err(format!("text parser disagrees on `{text}`")),
        }
    }
}

fn oracle_dialect(schedule: &Schedule) -> Option<ODialect> {
    match schedule.dialect {
        Dialect::Vixie => Some(if matches!(schedule.runtime, Runtime::Cronie) {
            ODialect::Cronie
        } else {
            ODialect::Vixie
        }),
        Dialect::Posix => Some(ODialect::Posix),
        Dialect::Gha => Some(ODialect::Gha),
        Dialect::K8s => Some(ODialect::K8s),
        Dialect::Quartz => Some(ODialect::Quartz),
        Dialect::Aws | Dialect::Spring | Dialect::Systemd => None,
    }
}

fn scan_temp(tree: &TempTree) -> ScanReport {
    scan(&tree.root, &ScanOptions::default(), None).expect("scan succeeds")
}

fn workflow(cron: &str) -> String {
    format!("name: test\non:\n  schedule:\n    - cron: '{cron}'\n")
}

fn repo_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn rules(report: &ScanReport) -> Vec<String> {
    report
        .findings()
        .map(|finding| finding.rule.clone())
        .collect()
}

/// The scanner row shape used by the scan fixture format: path, line, col, rule.
#[derive(Debug, PartialEq, Eq)]
struct ScanRow {
    path: String,
    line: u32,
    col: u32,
    rule: String,
}

fn sarif_value(report: &ScanReport) -> serde_json::Value {
    serde_json::from_str(&render_sarif(report, "0.1.0")).expect("SARIF JSON")
}

/// The test double receives every parsed expression and a mismatch aborts with exit 7.
#[test]
fn recheck_double_sees_expressions_and_mismatch_has_exit_seven() {
    let tree = TempTree::new("recheck");
    tree.write(".github/workflows/a.yml", workflow("5 4 * * *"));
    let ok = TestRecheck {
        fail: false,
        calls: AtomicUsize::new(0),
    };
    let report = scan(&tree.root, &ScanOptions::default(), Some(&ok)).expect("recheck ok");
    assert_eq!(report.stats.schedules_found, 1);
    assert_eq!(ok.calls.load(Ordering::SeqCst), 1);
    let fail = TestRecheck {
        fail: true,
        calls: AtomicUsize::new(0),
    };
    let error = scan(&tree.root, &ScanOptions::default(), Some(&fail))
        .expect_err("mismatch must be returned");
    assert!(matches!(error, ScanError::Mismatch(_)));
    assert_eq!(error.exit_code(), 7);
    assert_eq!(fail.calls.load(Ordering::SeqCst), 1);
}

/// A file over the size cap is skipped with SC002 and never read as a schedule source.
#[test]
fn t_15_016_large_yaml_file_is_skipped_with_sc002() {
    let tree = TempTree::new("large");
    tree.write(".github/workflows/big.yml", "x".repeat(2 * 1024 * 1024));
    let report = scan_temp(&tree);
    assert_eq!(rules(&report), vec!["SC002".to_string()]);
    assert_eq!(report.stats.schedules_found, 0);
    assert_eq!(report.stats.notes, 1);
}

/// Symlinks are reported with SC006 and never followed, including a self-loop.
#[test]
fn t_15_017_symlinks_are_not_followed() {
    let tree = TempTree::new("symlink");
    tree.write(".github/workflows/real.yml", workflow("6 5 * * *"));
    if let Err(error) = make_symlink_file(
        &tree.root.join(".github/workflows/real.yml"),
        &tree.root.join(".github/workflows/link.yml"),
    ) {
        if error.raw_os_error() == Some(1314) {
            println!("skipped: symlinks need Developer Mode");
            return;
        }
        println!("skipped: symlinks unavailable: {error}");
        return;
    }
    let _ = make_symlink_file(
        &tree.root.join(".github/workflows/link.yml"),
        &tree.root.join(".github/workflows/loop.yml"),
    );
    let report = scan_temp(&tree);
    assert_eq!(report.stats.schedules_found, 1);
    assert!(report.findings().any(|finding| finding.rule == "SC006"));
}

/// A file whose content is not UTF-8 is reported as SC007 and skipped.
#[test]
fn t_15_018_non_utf8_file_is_sc007() {
    let tree = TempTree::new("nonutf8");
    tree.write(".github/workflows/bad.yml", [0xFF, 0xFE, 0x00]);
    let report = scan_temp(&tree);
    assert_eq!(rules(&report), vec!["SC007".to_string()]);
    assert_eq!(report.stats.schedules_found, 0);
}

/// An ANSI escape in a cron value is reported as SC008 and echoed escaped in every format.
#[test]
fn t_15_019_ansi_in_cron_value_is_escaped_in_all_reports() {
    let tree = TempTree::new("ansi");
    let yaml = "name: ansi\non:\n  schedule:\n    - cron: \"0 0 * * *\\x1b[31m\"\n";
    tree.write(".github/workflows/ansi.yml", yaml);
    let report = scan_temp(&tree);
    assert_eq!(rules(&report), vec!["SC008".to_string()]);
    let finding = report.findings().next().expect("finding");
    assert!(finding.message.contains("E003"));
    assert!(finding.message.contains("\\u{1b}"));
    let text = render_text(&report);
    assert!(text.contains("\\u{1b}"));
    assert!(!text.contains('\u{1b}'));
    let json = render_json(&report);
    let json_value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    let message = json_value["findings"][0]["message"]
        .as_str()
        .expect("message");
    assert!(message.contains("\\u{1b}"));
    let sarif = render_sarif(&report, "0.1.0");
    assert!(sarif.contains("\\u{1b}"));
    assert!(!sarif.contains('\u{1b}'));
}

/// SARIF columns are UTF-16 code units, so an astral character counts as two.
#[test]
fn sarif_uses_utf16_columns_after_astral_character() {
    let tree = TempTree::new("emoji");
    let yaml = "on:\n  schedule:\n  - {note: \"\u{1F552}\", cron: \"x\"}\n";
    tree.write(".github/workflows/emoji.yml", yaml);
    let report = scan_temp(&tree);
    let sarif = sarif_value(&report);
    let start_column = sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]
        ["startColumn"]
        .as_u64()
        .expect("startColumn");
    assert_eq!(start_column, 25);
}

/// Six thousand findings produce exactly 5,000 SARIF results and a truncation notification.
#[test]
fn t_15_021_sarif_caps_results_at_5000() {
    let tree = TempTree::new("cap");
    let mut yaml = String::from("on:\n  schedule:\n");
    for _ in 0..6_000 {
        yaml.push_str("    - cron: \"x\"\n");
    }
    tree.write(".github/workflows/many.yml", yaml);
    let report = scan_temp(&tree);
    assert_eq!(report.stats.errors, 6_000);
    let sarif = sarif_value(&report);
    assert_eq!(
        sarif["runs"][0]["results"]
            .as_array()
            .expect("results")
            .len(),
        5_000
    );
    let notifications = sarif["runs"][0]["invocations"][0]["toolExecutionNotifications"]
        .as_array()
        .expect("notifications");
    assert!(notifications.iter().any(|item| {
        item["message"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("truncated"))
    }));
}

/// URIs always use `/` and never carry a Windows drive letter; Unix odd names are percent-encoded.
#[test]
fn t_15_022_uris_use_forward_slashes_and_percent_encode_non_utf8() {
    let tree = TempTree::new("paths");
    tree.write(".github/workflows/nightly.yml", workflow("7 5 * * *"));
    let report = scan_temp(&tree);
    let schedule = &report.files[0].schedules[0];
    assert!(!schedule.file.contains('\\'));
    assert!(!schedule.file.contains(":/"));
    assert!(schedule.file.ends_with(".github/workflows/nightly.yml"));

    #[cfg(target_os = "linux")]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let dir = tree.root.join(".github/workflows");
        let name = OsString::from_vec(vec![b'c', b'a', b'f', 0xE9, b'.', b'y', b'm', b'l']);
        fs::write(
            dir.join(name),
            "on:\n  schedule:\n    - cron: 'not a cron'\n",
        )
        .expect("non-UTF-8 file");
        let report = scan_temp(&tree);
        assert_eq!(report.stats.schedules_found, 1);
        let odd = report
            .files
            .iter()
            .find(|file| file.uri.ends_with("caf%E9.yml"))
            .expect("percent-encoded URI");
        assert_eq!(odd.uri, ".github/workflows/caf%E9.yml");
        let json = render_json(&report);
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        assert!(
            value["findings"]
                .as_array()
                .expect("findings")
                .iter()
                .all(|finding| finding["file"] == odd.uri)
                || value["schedules"]
                    .as_array()
                    .expect("schedules")
                    .iter()
                    .any(|schedule| schedule["file"] == odd.uri)
        );
        let text = render_text(&report);
        assert!(!text.contains("caf%E9"));
        assert!(text.contains("caf\\u{fffd}.yml"));
    }
    #[cfg(not(target_os = "linux"))]
    {
        println!("skipped: non-UTF-8 file names are exercised on Linux only");
    }
}

/// An empty directory scans as zero files and zero schedules.
#[test]
fn t_15_023_empty_repo_reports_zero_schedules() {
    let tree = TempTree::new("empty");
    let report = scan_temp(&tree);
    assert_eq!(report.stats.files_scanned, 0);
    assert_eq!(report.stats.schedules_found, 0);
    assert_eq!(render_text(&report), "0 schedules found in 0 files\n");
}

/// A missing root is E300-equivalent `NoInput` and maps to exit 66.
#[test]
fn t_15_024_missing_root_is_noinput_exit_66() {
    let tree = TempTree::new("missing");
    let error = scan(
        &tree.root.join("does-not-exist"),
        &ScanOptions::default(),
        None,
    )
    .expect_err("missing root");
    assert!(matches!(error, ScanError::NoInput));
    assert_eq!(error.exit_code(), 66);
}

/// The trap repo yields its seeded schedules and exactly the shipped P0+P1 findings of the spec.
#[test]
fn t_15_025_trap_repo_extracts_seeded_schedules_and_scanner_findings() {
    let recheck = EngineRecheck::new();
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        Some(&recheck),
    )
    .expect("trap repo");
    assert_eq!(report.stats.schedules_found, 19);
    // One expression per extracted schedule reaches the text check (EC-SCAN-025); the
    // TZ= prefix is unmodelled by the text parser (W010), not a mismatch.
    assert_eq!(recheck.calls.load(Ordering::SeqCst), 19);
    assert_eq!(recheck.rejected.load(Ordering::SeqCst), 1);
    let rows = report
        .findings()
        .map(|finding| ScanRow {
            path: finding.file.clone(),
            line: finding.line,
            col: finding.col,
            rule: finding.rule.clone(),
        })
        .collect::<Vec<_>>();
    let row = |path: &str, line: u32, col: u32, rule: &str| ScanRow {
        path: path.to_string(),
        line,
        col,
        rule: rule.to_string(),
    };
    assert_eq!(
        rows,
        vec![
            row(".github/workflows/backup.yml", 4, 14, "CP021"),
            row(".github/workflows/bad-zone.yml", 5, 17, "SC010"),
            row(".github/workflows/leap.yml", 4, 14, "CP006"),
            row(".github/workflows/leap.yml", 4, 19, "CP011"),
            row(".github/workflows/nightly.yml", 5, 15, "CP001"),
            row(".github/workflows/poll.yml", 4, 14, "CP007"),
            row(".github/workflows/poll.yml", 4, 14, "CP008"),
            row(".github/workflows/report.yml", 4, 19, "CP003"),
            row(".github/workflows/unquoted.yml", 4, 13, "SC004"),
            row(".github/workflows/yearly.yml", 4, 14, "CP005"),
            row("deploy/k8s/cleanup-cronjob.yaml", 6, 14, "CP009"),
            row("deploy/k8s/multi.yaml", 9, 7, "SC004"),
            row("deploy/k8s/poller-cronjob.yaml", 6, 14, "CP029"),
            row("deploy/k8s/robfig-quirk.yaml", 6, 14, "CP016"),
            row("deploy/k8s/star-step.yaml", 6, 18, "CP004"),
            row("deploy/k8s/star-step.yaml", 6, 18, "CP027"),
            row("deploy/k8s/tz-in-schedule.yaml", 6, 14, "CP010"),
            row("ops/cron/etc/cron.d/backup", 2, 1, "CP001"),
            row("ops/cron/etc/cron.d/collide", 2, 1, "CP013"),
            row("ops/cron/etc/cron.d/stamp", 1, 1, "CP023"),
            row("ops/cron/hourly.crontab", 1, 1, "CP026"),
            row("ops/cron/user.crontab", 1, 1, "CP022"),
        ]
    );
    assert_eq!(report.stats.errors, 6);
    assert_eq!(report.stats.warnings, 10);
    assert_eq!(report.stats.notes, 6);
}

/// The clean control has seven schedules, no errors/warnings and one SC012 note.
#[test]
fn t_15_026_clean_repo_has_one_sc012_note_and_seven_schedules() {
    let recheck = EngineRecheck::new();
    let report = scan(
        &repo_path("examples/clean-repo"),
        &ScanOptions::default(),
        Some(&recheck),
    )
    .expect("clean repo");
    assert_eq!(report.stats.files_scanned, 8);
    assert_eq!(report.stats.schedules_found, 7);
    assert_eq!(report.stats.errors, 0);
    assert_eq!(report.stats.warnings, 0);
    assert_eq!(report.stats.notes, 1);
    // The Helm template is a note and yields no expression for the cross-parse check.
    assert_eq!(recheck.calls.load(Ordering::SeqCst), 7);
    let findings = report.findings().collect::<Vec<_>>();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].rule, "SC012");
    assert_eq!(findings[0].severity, chronotary_core::Severity::Note);
    assert_eq!(findings[0].file, "charts/app/templates/cronjob.yaml");
    assert_eq!(findings[0].line, 1);
    assert_eq!(findings[0].col, 1);
    assert!(
        findings[0]
            .message
            .contains("Go/Helm template: render first (`helm template . > out.yaml`)")
    );
}

/// The SARIF skeleton has one run, stable rules and complete locations.
#[test]
fn t_15_030_sarif_has_one_run_and_all_required_fields() {
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("trap repo");
    let sarif = sarif_value(&report);
    assert_eq!(sarif["version"], "2.1.0");
    assert!(
        sarif["$schema"]
            .as_str()
            .is_some_and(|url| url.contains("sarif"))
    );
    let runs = sarif["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(run["columnKind"], "utf16CodeUnits");
    assert_eq!(run["tool"]["driver"]["name"], "Chronotary");
    assert!(
        run["tool"]["driver"]["rules"]
            .as_array()
            .expect("rules")
            .iter()
            .all(|rule| rule["id"].as_str().is_some()
                && rule["name"].as_str().is_some()
                && rule["shortDescription"]["text"].as_str().is_some()
                && rule["fullDescription"]["text"].as_str().is_some()
                && rule["help"]["text"].as_str().is_some()
                && rule["helpUri"].as_str().is_some()
                && rule["defaultConfiguration"]["level"].as_str().is_some()
                && rule["properties"]["precision"].as_str().is_some())
    );
    assert!(!render_sarif(&report, "0.1.0").contains("uriBaseId"));
    assert!(!render_sarif(&report, "0.1.0").contains("originalUriBaseIds"));
    assert_sarif_results(run["results"].as_array().expect("results"));
}

fn assert_sarif_results(results: &[serde_json::Value]) {
    for result in results {
        assert!(result["ruleId"].as_str().is_some());
        assert!(result["ruleIndex"].as_u64().is_some());
        assert!(result["level"].as_str().is_some());
        assert!(
            result["message"]["text"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
        let location = &result["locations"][0]["physicalLocation"];
        let uri = location["artifactLocation"]["uri"].as_str().expect("uri");
        assert!(!uri.contains('\\'));
        let region = &location["region"];
        let start_line = region["startLine"].as_u64().expect("startLine");
        let start_column = region["startColumn"].as_u64().expect("startColumn");
        let end_line = region["endLine"].as_u64().expect("endLine");
        let end_column = region["endColumn"].as_u64().expect("endColumn");
        assert!(start_line >= 1 && start_column >= 1);
        assert!(end_line >= start_line);
        assert!(end_column >= 1);
        let fingerprint = result["partialFingerprints"]["chronotary/v1"]
            .as_str()
            .expect("fingerprint");
        assert_eq!(fingerprint.len(), 64);
        assert!(result["properties"]["evidence"].as_str().is_some());
        assert!(result["properties"]["confidence"].as_str().is_some());
    }
}

/// The generated SARIF validates against the official 2.1.0 schema.
#[test]
fn t_15_031_sarif_validates_against_sarif_schema() {
    let report = scan(
        &repo_path("examples/clean-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("clean repo");
    validate_sarif(&report);
}

/// Two scans of the same tree produce byte-identical reports.
#[test]
fn t_15_032_two_scans_are_byte_identical() {
    let tree = TempTree::new("determinism");
    tree.write(".github/workflows/a.yml", workflow("5 4 * * *"));
    tree.write("deploy/k8s/job.yaml", "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: job\nspec:\n  schedule: \"25 3 * * *\"\n  timeZone: Etc/UTC\n");
    tree.write("ops/cron/etc/cron.d/maint", "45 4 * * * root /bin/maint\n");
    let first = scan_temp(&tree);
    let second = scan_temp(&tree);
    assert_eq!(render_text(&first), render_text(&second));
    assert_eq!(render_json(&first), render_json(&second));
    assert_eq!(
        render_sarif(&first, "0.1.0"),
        render_sarif(&second, "0.1.0")
    );
}

/// A finding's JSON fingerprint and SARIF partial fingerprint are the same SHA-256.
#[test]
fn json_and_sarif_fingerprints_match_for_the_same_finding() {
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("trap repo");
    let json: serde_json::Value = serde_json::from_str(&render_json(&report)).expect("JSON");
    let sarif = sarif_value(&report);
    let json_findings = json["findings"].as_array().expect("findings");
    let sarif_results = sarif["runs"][0]["results"].as_array().expect("results");
    assert_eq!(json_findings.len(), sarif_results.len());
    for (json_finding, sarif_result) in json_findings.iter().zip(sarif_results) {
        assert_eq!(
            json_finding["fingerprint"],
            sarif_result["partialFingerprints"]["chronotary/v1"]
        );
    }
}

/// Scanning the same relative tree in two different directories gives the same reports.
#[test]
fn t_15_039_same_tree_in_two_directories_is_identical() {
    let first = TempTree::new("same-a");
    let second = TempTree::new("same-b");
    for tree in [&first, &second] {
        tree.write(".github/workflows/a.yml", workflow("5 4 * * *"));
    }
    let first_report = scan_temp(&first);
    let second_report = scan_temp(&second);
    assert_eq!(render_text(&first_report), render_text(&second_report));
    assert_eq!(
        render_sarif(&first_report, "0.1.0"),
        render_sarif(&second_report, "0.1.0")
    );
    let first_json: serde_json::Value =
        serde_json::from_str(&render_json(&first_report)).expect("JSON");
    let second_json: serde_json::Value =
        serde_json::from_str(&render_json(&second_report)).expect("JSON");
    assert_eq!(first_json["findings"], second_json["findings"]);
    assert_eq!(first_json["schedules"], second_json["schedules"]);
}

/// Only the trap repo's CRLF file keeps CRLF; the clean crontab stays LF.
#[test]
fn t_15_040_trap_repo_crlf_file_is_preserved() {
    let trap = fs::read(repo_path("examples/trap-repo/ops/cron/user.crontab")).expect("trap file");
    assert!(trap.windows(2).any(|pair| pair == b"\r\n"));
    assert!(trap.ends_with(b"\r\n"));
    let clean =
        fs::read(repo_path("examples/clean-repo/ops/cron/user.crontab")).expect("clean file");
    assert!(!clean.contains(&b'\r'));
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("trap repo");
    assert_eq!(report.stats.schedules_found, 19);
}

/// Markdown files with fenced crontab lines are never sniffed or classified.
#[test]
fn t_15_041_markdown_documents_are_not_classified() {
    let tree = TempTree::new("markdown");
    tree.write("README.md", "# Readme\n\n```\n0 7 * * * /bin/job\n```\n");
    tree.write("TRAPS.md", "| doc | `0 7 * * * /bin/job` |\n");
    let report = scan_temp(&tree);
    assert_eq!(report.stats.schedules_found, 0);
    assert_eq!(report.stats.files_scanned, 2);
}

/// A BOM crontab is stripped, reported as SC007 and its first line is still linted.
#[test]
fn t_15_046_bom_crontab_is_stripped_and_reported() {
    let tree = TempTree::new("bom");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"0 7 * * * /bin/job\n");
    tree.write("ops/cron/user.crontab", bytes);
    let report = scan_temp(&tree);
    assert_eq!(report.stats.schedules_found, 1);
    let finding = report.findings().next().expect("BOM finding");
    assert_eq!(finding.rule, "SC007");
    assert!(
        finding
            .message
            .contains("cronie ignores the first line of this file")
    );
}

/// The trap repo's SARIF validates against the official 2.1.0 schema.
#[test]
fn t_15_049_trap_repo_sarif_validates_against_the_official_schema() {
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("trap repo");
    validate_sarif(&report);
}

/// Scanning `.github`, `.github/workflows` or the workflow file finds the same one schedule.
#[test]
fn t_15_051_root_path_variants_find_the_same_schedule() {
    let tree = TempTree::new("roots");
    tree.write(".github/workflows/nightly.yml", workflow("5 4 * * *"));
    let root = tree.root.join(".github");
    let workflows = root.join("workflows");
    let file = workflows.join("nightly.yml");
    for target in [tree.root.clone(), root, workflows, file] {
        let report = scan(&target, &ScanOptions::default(), None).expect("scan");
        assert_eq!(report.stats.schedules_found, 1, "{target:?}");
        let entry = &report.files[0].schedules[0];
        assert_eq!(entry.expr, "5 4 * * *");
    }
}

/// A tree with files but no schedules says so in the text summary.
#[test]
fn t_15_052_tree_without_schedules_prints_zero_schedules_summary() {
    let tree = TempTree::new("nosched");
    tree.write("README.md", "# nothing here\n");
    let report = scan_temp(&tree);
    assert_eq!(report.stats.schedules_found, 0);
    assert_eq!(render_text(&report), "0 schedules found in 1 files\n");
}

/// A repository below `etc/shop` is scanned normally, but a nested copy is not.
#[test]
fn t_15_053_repository_below_etc_is_found_and_nested_workflow_is_not() {
    let tree = TempTree::new("etc-shop");
    let repo = tree.root.join("etc/shop");
    let workflow = "on:\n  schedule:\n    - cron: '5 4 * * *'\n";
    fs::create_dir_all(repo.join(".github/workflows")).expect("root workflow dir");
    fs::create_dir_all(repo.join("vendor/x/.github/workflows")).expect("vendor dir");
    fs::create_dir_all(repo.join("other/x/.github/workflows")).expect("nested dir");
    fs::write(repo.join(".github/workflows/a.yml"), workflow).expect("root workflow");
    fs::write(repo.join("vendor/x/.github/workflows/a.yml"), workflow).expect("vendor workflow");
    fs::write(repo.join("other/x/.github/workflows/a.yml"), workflow).expect("nested workflow");
    let report = scan(&repo, &ScanOptions::default(), None).expect("scan");
    assert_eq!(report.stats.schedules_found, 1);
    assert_eq!(report.files[0].path, ".github/workflows/a.yml");
}

/// The JSON report carries the MOD-00 scan inventory, the additive schedules[] list and
/// the same fingerprints as SARIF; the trap repo is the worked dataset.
#[test]
fn trap_repo_json_lists_schedules_and_fingerprints() {
    let report = scan(
        &repo_path("examples/trap-repo"),
        &ScanOptions::default(),
        None,
    )
    .expect("trap repo");
    let json: serde_json::Value = serde_json::from_str(&render_json(&report)).expect("JSON");
    assert_eq!(json["schema"], "chronotary/scan/v1");
    assert_eq!(json["chronotary"], env!("CARGO_PKG_VERSION"));
    assert_eq!(json["tzdata"], chronotary_core::tzdata_version());
    assert_eq!(json["files_scanned"], 20);
    assert_eq!(json["schedules_found"], 19);
    let findings = json["findings"].as_array().expect("findings");
    assert_eq!(findings.len(), 22);
    for finding in findings {
        let fingerprint = finding["fingerprint"].as_str().expect("fingerprint");
        assert_eq!(fingerprint.len(), 64);
        assert!(fingerprint.chars().all(|ch| ch.is_ascii_hexdigit()));
    }
    let schedules = json["schedules"].as_array().expect("schedules");
    assert_eq!(schedules.len(), 19);
    let nightly = schedules
        .iter()
        .find(|row| row["file"] == ".github/workflows/nightly.yml")
        .expect("nightly row");
    assert_eq!(nightly["line"], 5);
    assert_eq!(nightly["col"], 15);
    assert_eq!(nightly["kind"], "gha-workflow");
    assert_eq!(nightly["name"], "Nightly");
    assert_eq!(nightly["expr"], "30 2 * * *");
    assert_eq!(nightly["dialect"], "gha");
    assert_eq!(nightly["runtime"], "gha");
    assert_eq!(nightly["zone"], "America/New_York");
    assert_eq!(nightly["zone_source"], "timezone");
    let backup = schedules
        .iter()
        .find(|row| row["file"] == "ops/cron/etc/cron.d/backup")
        .expect("cron.d row");
    assert_eq!(backup["kind"], "cron-d");
    assert_eq!(backup["zone"], "America/New_York");
    assert_eq!(backup["zone_source"], "CRON_TZ");
    let cleanup = schedules
        .iter()
        .find(|row| row["file"] == "deploy/k8s/cleanup-cronjob.yaml")
        .expect("cleanup row");
    assert!(cleanup["zone"].is_null());
    assert_eq!(cleanup["zone_source"], "assumed");
    let prefixed = schedules
        .iter()
        .find(|row| row["file"] == "deploy/k8s/tz-in-schedule.yaml")
        .expect("prefix row");
    assert_eq!(prefixed["zone"], "UTC");
    assert_eq!(prefixed["zone_source"], "CRON_TZ");
}

/// A path component with a space is percent-encoded identically in SARIF and JSON on
/// every OS, while the text report keeps the readable name.
#[test]
fn sarif_and_json_percent_encode_workflow_paths() {
    let tree = TempTree::new("space-path");
    tree.write(".github/workflows/night shift.yml", workflow("x"));
    let report = scan_temp(&tree);
    let finding = report.findings().next().expect("SC008");
    assert_eq!(finding.file, ".github/workflows/night%20shift.yml");
    let sarif = sarif_value(&report);
    let uri = sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]
        ["artifactLocation"]["uri"]
        .as_str()
        .expect("uri");
    assert_eq!(uri, ".github/workflows/night%20shift.yml");
    let json: serde_json::Value = serde_json::from_str(&render_json(&report)).expect("JSON");
    assert_eq!(
        json["findings"][0]["file"],
        ".github/workflows/night%20shift.yml"
    );
    assert!(render_text(&report).contains(".github/workflows/night shift.yml:"));
}

/// A cross-parse mismatch aborts the scan with exit 7 even after earlier findings.
#[test]
fn mismatch_has_precedence_over_collected_findings() {
    let tree = TempTree::new("mismatch-precedence");
    tree.write(".github/workflows/bad.yml", workflow("x"));
    tree.write(".github/workflows/good.yml", workflow("5 4 * * *"));
    let recheck = TestRecheck {
        fail: true,
        calls: AtomicUsize::new(0),
    };
    let error = scan(&tree.root, &ScanOptions::default(), Some(&recheck))
        .expect_err("mismatch must win over the SC008 finding");
    assert!(matches!(error, ScanError::Mismatch(_)));
    assert_eq!(error.exit_code(), 7);
}

fn make_symlink_file(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

fn validate_sarif(report: &ScanReport) {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../../fixtures/schema/sarif-2.1.0.json"))
            .expect("SARIF schema JSON");
    let instance: serde_json::Value =
        serde_json::from_str(&render_sarif(report, "0.1.0")).expect("SARIF JSON");
    let validator = jsonschema::validator_for(&schema).expect("validator");
    let errors = validator
        .iter_errors(&instance)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    assert!(errors.is_empty(), "SARIF schema errors: {errors:#?}");
}

/// T-18-116: the scanner never panics on arbitrary YAML-like text.
#[test]
fn t_18_116_scanner_never_panics_on_random_yaml_like_text() {
    let tree = TempTree::new("random-yaml");
    let alphabet = b"[]{}:,-&*!|>'\"#? abcxyz0123456789\n\t";
    let mut state = 0x1234_5678_9abc_def0u64;
    for index in 0..40usize {
        let length = 20 + (index * 37) % 400;
        let mut text = String::with_capacity(length);
        for _ in 0..length {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let byte = alphabet[usize::try_from(state >> 33).expect("fits") % alphabet.len()];
            text.push(char::from(byte));
        }
        tree.write(".github/workflows/random.yml", text);
        let _ = scan(&tree.root, &ScanOptions::default(), None);
    }
}

/// `.timer` files are extracted, an invalid `OnCalendar` line is SC009, and jitter is CP019.
#[test]
fn timer_files_extract_oncalendar_report_sc009_and_cp019() {
    let tree = TempTree::new("timer");
    tree.write(
        "deploy/demo.timer",
        "[Timer]\nOnCalendar=Mon..Fri 09:00\nRandomizedDelaySec=1h\nOnCalendar=not a spec\n",
    );
    let report = scan_temp(&tree);
    assert_eq!(report.stats.schedules_found, 1);
    assert_eq!(rules(&report), vec!["CP019", "SC009"]);
    let file = report
        .files
        .iter()
        .find(|file| file.path == "deploy/demo.timer")
        .expect("timer file report");
    assert_eq!(file.kind, Some(chronotary_scan::SourceKind::Timer));
    let schedule = file.schedules.first().expect("extracted schedule");
    assert_eq!(schedule.dialect, Dialect::Systemd);
    assert_eq!(schedule.runtime, Runtime::Systemd);
    assert_eq!(schedule.line, 2);
    assert_eq!(schedule.col, 12);
    let invalid = file
        .findings
        .iter()
        .find(|finding| finding.rule == "SC009")
        .expect("invalid OnCalendar finding");
    assert_eq!(invalid.line, 4);
}
