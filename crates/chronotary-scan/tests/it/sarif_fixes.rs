//! OD-01.T7 SARIF half: a proved `would-fix` result carries a schema-valid
//! `fixes` replacement region; a refused fix only carries `fix_refusal`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use chronotary_scan::{SarifFix, SarifFixRefusal, SarifWitness, ScanOptions, render_sarif, scan};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "chronotary-sarif-fixes-{name}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self { root }
    }

    fn write(&self, rel: &str, content: &str) {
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

const TICK: &str = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: tick\nspec:\n  schedule: \"*-5 * * * *\"\n  timeZone: \"Etc/UTC\"\n  concurrencyPolicy: Forbid\n";

fn options() -> ScanOptions {
    ScanOptions {
        now: 1_797_616_800,
        ..ScanOptions::default()
    }
}

fn validate(report: &chronotary_scan::ScanReport) -> serde_json::Value {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../../fixtures/schema/sarif-2.1.0.json"))
            .expect("SARIF schema JSON");
    let text = render_sarif(report, "0.1.0");
    let instance: serde_json::Value = serde_json::from_str(&text).expect("SARIF JSON");
    let validator = jsonschema::validator_for(&schema).expect("validator");
    let errors = validator
        .iter_errors(&instance)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    assert!(errors.is_empty(), "SARIF schema errors: {errors:#?}");
    instance
}

/// OD-01.T7: the E1 would-fix region is the content inside the quotes, at
/// UTF-16 columns 14 and 25, and the whole document validates.
#[test]
fn t_01_007_sarif_would_fix_has_the_expected_region_and_validates() {
    let tree = TempTree::new("would-fix");
    tree.write("tick.yaml", TICK);
    let mut report = scan(&tree.root, &options(), None).expect("scan");
    let finding = report
        .findings()
        .find(|finding| finding.rule == "CP016")
        .expect("CP016 finding");
    assert_eq!((finding.line, finding.col), (6, 14));
    report.fixes.push(SarifFix {
        file: finding.file.clone(),
        rule: finding.rule.clone(),
        line: finding.line,
        col: finding.col,
        description:
            "Proved equal under k8s: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
                .to_string(),
        start_line: 6,
        start_column: 14,
        end_line: 6,
        end_column: 25,
        inserted_text: "* * * * *".to_string(),
    });
    let instance = validate(&report);
    let results = instance["runs"][0]["results"].as_array().expect("results");
    let result = results
        .iter()
        .find(|result| result["ruleId"] == "CP016")
        .expect("CP016 result");
    let fixes = result["fixes"].as_array().expect("fixes array");
    assert_eq!(fixes.len(), 1);
    let region = &fixes[0]["artifactChanges"][0]["replacements"][0]["deletedRegion"];
    assert_eq!(region["startLine"], 6);
    assert_eq!(region["startColumn"], 14);
    assert_eq!(region["endLine"], 6);
    assert_eq!(region["endColumn"], 25);
    assert_eq!(
        fixes[0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"],
        "* * * * *"
    );
}

/// OD-01.T7: a refused fix never gets a `fixes` entry; its witness goes into
/// `properties.fix_refusal`.
#[test]
fn t_01_007_sarif_refused_fix_has_no_fixes_and_a_refusal_property() {
    let tree = TempTree::new("refused");
    tree.write("tick.yaml", TICK);
    let mut report = scan(&tree.root, &options(), None).expect("scan");
    let finding = report
        .findings()
        .find(|finding| finding.rule == "CP016")
        .expect("CP016 finding");
    report.fix_refusals.push(SarifFixRefusal {
        file: finding.file.clone(),
        rule: finding.rule.clone(),
        line: finding.line,
        col: finding.col,
        outcome: "not-equal".to_string(),
        reason: Some("NOT EQUAL under k8s".to_string()),
        witness: Some(SarifWitness {
            utc: "2026-12-19T00:00:00Z".to_string(),
            left_fires: true,
            right_fires: false,
            certified_by: Some("chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)".to_string()),
        }),
    });
    let instance = validate(&report);
    let results = instance["runs"][0]["results"].as_array().expect("results");
    let result = results
        .iter()
        .find(|result| result["ruleId"] == "CP016")
        .expect("CP016 result");
    assert!(
        result.get("fixes").is_none(),
        "refused fix must have no fixes"
    );
    let refusal = &result["properties"]["fix_refusal"];
    assert_eq!(refusal["outcome"], "not-equal");
    assert_eq!(refusal["witness"]["utc"], "2026-12-19T00:00:00Z");
}
