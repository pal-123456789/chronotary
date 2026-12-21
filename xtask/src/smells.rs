//! `cargo xtask smells`: warn-only duplicate, dead-code and file-tree sweep.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use walkdir::WalkDir;

const OVER_400_LIMIT: usize = 400;

const RESTATING: [&str; 14] = [
    "Get",
    "Set",
    "Create",
    "Check",
    "Loop",
    "Iterate",
    "Return",
    "Parse",
    "Convert",
    "Initialize",
    "Handle",
    "Now",
    "First",
    "Then",
];

const VAGUE_NAMES: [&str; 9] = [
    "data", "info", "item", "temp", "helper", "utils", "manager", "process", "do_it",
];

const DUP_FN_PREFIXES: [&str; 6] = ["pad", "fmt", "format", "parse_u", "to_iso", "days_in"];

const PLANNED_TREE: &str = r"
crates/chronotary-core/src/lib.rs crates/chronotary-core/src/error.rs crates/chronotary-core/src/span.rs
crates/chronotary-core/src/escape.rs crates/chronotary-core/src/hint.rs crates/chronotary-core/src/limits.rs
crates/chronotary-core/src/precheck.rs crates/chronotary-core/src/cursor.rs crates/chronotary-core/src/field.rs
crates/chronotary-core/src/dialect.rs crates/chronotary-core/src/ir/mod.rs crates/chronotary-core/src/ir/bits.rs
crates/chronotary-core/src/ir/day.rs crates/chronotary-core/src/ir/year.rs crates/chronotary-core/src/ir/origin.rs
crates/chronotary-core/src/ir/canon.rs crates/chronotary-core/src/ir/to_text.rs crates/chronotary-core/src/dialect_vixie.rs
crates/chronotary-core/src/dialect_gha.rs crates/chronotary-core/src/dialect_k8s.rs crates/chronotary-core/src/dialect_quartz.rs
crates/chronotary-core/src/dialect_aws.rs crates/chronotary-core/src/dialect_spring.rs crates/chronotary-core/src/dialect_systemd.rs
crates/chronotary-core/src/cal/mod.rs crates/chronotary-core/src/cal/civil.rs crates/chronotary-core/src/cal/cycle.rs
crates/chronotary-core/src/cal/dayrule.rs crates/chronotary-core/src/cal/dayset.rs crates/chronotary-core/src/tz/mod.rs
crates/chronotary-core/src/tz/zone.rs crates/chronotary-core/src/tz/transitions.rs crates/chronotary-core/src/tz/classify.rs
crates/chronotary-core/src/tz/policy.rs crates/chronotary-core/src/tz/resolve.rs crates/chronotary-core/src/tz/engine_bugs.rs
crates/chronotary-core/src/occur/mod.rs crates/chronotary-core/src/occur/timeset.rs crates/chronotary-core/src/occur/utc.rs
crates/chronotary-core/src/occur/zoned.rs crates/chronotary-core/src/occur/anchored.rs crates/chronotary-core/src/occur/count.rs
crates/chronotary-core/src/decide/mod.rs crates/chronotary-core/src/decide/evidence.rs crates/chronotary-core/src/decide/source.rs
crates/chronotary-core/src/decide/utc.rs crates/chronotary-core/src/decide/fixed.rs crates/chronotary-core/src/decide/zoned.rs
crates/chronotary-core/src/decide/span.rs crates/chronotary-core/src/decide/witness.rs crates/chronotary-core/src/certify.rs
crates/chronotary-core/src/translate.rs crates/chronotary-core/src/diff.rs crates/chronotary-core/src/synth.rs
crates/chronotary-core/src/english.rs crates/chronotary-core/src/explain.rs crates/chronotary-core/src/why.rs
crates/chronotary-core/src/json.rs crates/chronotary-core/src/replay.rs crates/chronotary-core/src/lint/mod.rs
crates/chronotary-core/src/lint/registry.rs crates/chronotary-core/src/lint/transition_days.rs crates/chronotary-core/tests/it/small_scope.rs
crates/chronotary-oracle/src/lib.rs crates/chronotary-oracle/src/model.rs crates/chronotary-oracle/src/civil.rs
crates/chronotary-oracle/src/matcher.rs crates/chronotary-oracle/src/zone.rs crates/chronotary-oracle/src/step.rs
crates/chronotary-oracle/src/adapter.rs crates/chronotary-oracle/src/rows.rs crates/chronotary-oracle/src/explain.rs
crates/chronotary-oracle/src/text.rs crates/chronotary-oracle/src/audit.rs crates/chronotary-engine/src/lib.rs
crates/chronotary-engine/src/bridge.rs crates/chronotary-engine/src/textcheck.rs crates/chronotary-engine/src/ask.rs
crates/chronotary-scan/src/lib.rs crates/chronotary-scan/src/walk.rs crates/chronotary-scan/src/classify.rs
crates/chronotary-scan/src/meta.rs crates/chronotary-scan/src/finding.rs crates/chronotary-scan/src/suppress.rs
crates/chronotary-scan/src/extract/mod.rs crates/chronotary-scan/src/extract/gha.rs crates/chronotary-scan/src/extract/k8s.rs
crates/chronotary-scan/src/extract/crontab.rs crates/chronotary-scan/src/extract/aws.rs crates/chronotary-scan/src/extract/systemd.rs
crates/chronotary-scan/src/report/mod.rs crates/chronotary-scan/src/report/text.rs crates/chronotary-scan/src/report/json.rs
crates/chronotary-scan/src/report/sarif.rs crates/chronotary-cli/src/main.rs crates/chronotary-cli/src/args.rs
crates/chronotary-cli/src/render.rs crates/chronotary-cli/src/instant.rs crates/chronotary-cli/src/config.rs
crates/chronotary-cli/src/selftest.rs crates/chronotary-cli/src/demo.rs crates/chronotary-cli/src/exit.rs
crates/chronotary-cli/src/audit_render.rs crates/chronotary-cli/tests/it/main.rs crates/chronotary-cli/tests/it/cli_exit_codes.rs
crates/chronotary-cli/tests/it/hostile.rs crates/chronotary-cli/tests/it/readme_claims.rs crates/chronotary-cli/tests/it/demo.rs
crates/chronotary-cli/tests/it/determinism.rs crates/chronotary-cli/tests/it/audit.rs crates/chronotary-cli/tests/it/readme_commands.rs
crates/chronotary-wasm/src/lib.rs crates/chronotary-wasm/src/req.rs xtask/src/main.rs
xtask/src/test_all.rs xtask/src/check_deps.rs xtask/src/check_history.rs
xtask/src/check_fixture_flips.rs xtask/src/smells.rs xtask/src/docs_check.rs
xtask/src/wasm.rs xtask/src/gen_queries.rs xtask/src/oracles.rs
xtask/src/dst_table.rs xtask/src/release_notes.rs xtask/src/mutants_summary.rs xtask/src/mutants.rs
xtask/src/facts.rs xtask/src/web_check.rs xtask/src/agreement.rs
xtask/src/check_workflows.rs xtask/src/check_secrets.rs xtask/src/cov_gate.rs
xtask/src/cov_site.rs xtask/src/readme_check.rs
crates/chronotary-lsp/src/main.rs crates/chronotary-lsp/src/server.rs crates/chronotary-lsp/src/docs.rs
crates/chronotary-lsp/tests/it/main.rs crates/chronotary-lsp/tests/it/protocol.rs
";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn collect_rs_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "target" | "out" | "node_modules")
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    files.sort();
    files
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
fn is_planned(path: &str) -> bool {
    PLANNED_TREE
        .split_whitespace()
        .any(|planned| planned == path)
        || (path.starts_with("crates/chronotary-core/src/lint/rules/") && is_rs(path))
        || (path.starts_with("crates/chronotary-cli/src/commands/") && is_rs(path))
}
fn is_rs(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
}
fn count_substring(line: &str, needle: &str) -> usize {
    line.match_indices(needle).count()
}
fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}
fn is_banner(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(rest) = trimmed.strip_prefix("//") else {
        return false;
    };
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    rest.chars()
        .take_while(|c| matches!(c, '-' | '=' | '*' | '#'))
        .count()
        >= 4
}
fn is_restating_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    let Some(rest) = trimmed.strip_prefix("//") else {
        return false;
    };
    if rest.starts_with('/') || rest.starts_with('!') {
        return false;
    }
    let rest = rest.trim_start();
    let word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    RESTATING.contains(&word.as_str())
}
fn is_dup_fn_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("pub(crate) ")
        .or_else(|| trimmed.strip_prefix("pub "))
        .unwrap_or(trimmed);
    let Some(rest) = rest.strip_prefix("fn ") else {
        return false;
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    DUP_FN_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn is_weak_test_line(line: &str) -> bool {
    let Some(position) = line.find("fn ") else {
        return false;
    };
    let rest = &line[position + 3..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if matches!(name.as_str(), "it_works" | "basic" | "simple") {
        return true;
    }
    let Some(suffix) = name.strip_prefix("test") else {
        return false;
    };
    if suffix.is_empty() || suffix.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    suffix
        .strip_prefix('_')
        .is_some_and(|digits| digits.chars().all(|c| c.is_ascii_digit()))
}

fn trait_name(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("pub(crate) ")
        .or_else(|| trimmed.strip_prefix("pub "))
        .unwrap_or(trimmed);
    let rest = rest.strip_prefix("trait ")?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}

fn count_one_implementor_traits(files: &[(String, String)], traits: &[String]) -> Vec<String> {
    let mut one = Vec::new();
    for trait_name in traits {
        let needle = format!("{trait_name} for ");
        let mut count = 0usize;
        for (_, content) in files {
            for line in content.lines() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("impl") && line.contains(&needle) {
                    count += 1;
                }
            }
        }
        if count == 1 {
            one.push(trait_name.clone());
        }
    }
    one
}

#[derive(Default)]
struct Report {
    over_limit: Vec<(String, usize)>,
    unlisted: Vec<String>,
    wildcard: usize,
    allow_attr: usize,
    allow_dead: usize,
    banners: usize,
    comments: usize,
    vague: usize,
    duplicate_fns: usize,
    weak_tests: usize,
    core_options: usize,
    traits: Vec<String>,
    contents: Vec<(String, String)>,
}

/// Runs the warn-only smell sweep and always returns exit code 0.
pub fn run() -> ExitCode {
    let root = repo_root();
    let mut report = Report::default();
    for path in &collect_rs_files(&root) {
        report.scan(&root, path);
    }
    report.print();
    ExitCode::SUCCESS
}

impl Report {
    fn scan(&mut self, root: &Path, path: &Path) {
        let rel = rel_path(root, path);
        if !is_planned(&rel) {
            self.unlisted.push(rel.clone());
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            return;
        };
        let lines = content.lines().count();
        if lines > OVER_400_LIMIT {
            self.over_limit.push((rel.clone(), lines));
        }
        if !rel.starts_with("crates/") {
            return;
        }
        for line in content.lines() {
            self.wildcard += count_substring(line, "_ =>");
            self.allow_attr +=
                count_substring(line, "#[allow(") + count_substring(line, "#![allow(");
            self.allow_dead +=
                count_substring(line, "allow(dead_code") + count_substring(line, "allow(unused");
            if is_banner(line) {
                self.banners += 1;
            }
            if is_restating_comment(line) {
                self.comments += 1;
            }
            self.vague += words(line)
                .filter(|word| VAGUE_NAMES.contains(word))
                .count();
            if is_dup_fn_line(line) {
                self.duplicate_fns += 1;
            }
            if is_weak_test_line(line) {
                self.weak_tests += 1;
            }
            if rel.starts_with("crates/chronotary-core/src/") {
                self.core_options +=
                    count_substring(line, "Option<") + count_substring(line, "bool");
            }
            if let Some(name) = trait_name(line) {
                self.traits.push(name);
            }
        }
        self.contents.push((rel, content));
    }

    fn print(&self) {
        let one_impl = count_one_implementor_traits(&self.contents, &self.traits);
        println!("  files over 400 lines: {}", self.over_limit.len());
        for (path, lines) in &self.over_limit {
            println!("    {path}: {lines} lines");
        }
        println!("  wildcard match arms (_ =>): {}", self.wildcard);
        println!("  allow attributes (#[allow): {}", self.allow_attr);
        println!("  allow(dead_code|unused): {}", self.allow_dead);
        println!("  section banners: {}", self.banners);
        println!("  comments restating code: {}", self.comments);
        println!("  vague names: {}", self.vague);
        println!("  duplicate-prone function names: {}", self.duplicate_fns);
        println!("  weak test names: {}", self.weak_tests);
        println!("  one-implementor traits: {}", one_impl.len());
        for name in &one_impl {
            println!("    {name}");
        }
        println!("  Option/bool occurrences in core: {}", self.core_options);
        println!(
            "  unlisted .rs files (not in MOD-00 §4): {}",
            self.unlisted.len()
        );
        for path in &self.unlisted {
            println!("    {path}");
        }
        println!("  functions over 60 lines: enforced by clippy (too-many-lines-threshold = 60)");
        println!("xtask smells: OK");
    }
}

#[cfg(test)]
mod tests {
    use super::{is_banner, is_planned, is_restating_comment, is_weak_test_line};

    /// The file-tree list must know the files this prompt adds and reject loose tests.
    #[test]
    fn planned_tree_names_the_oracle_and_xtask_files() {
        assert!(is_planned("crates/chronotary-oracle/src/step.rs"));
        assert!(is_planned("crates/chronotary-cli/src/commands/parse.rs"));
        assert!(is_planned(
            "crates/chronotary-core/src/lint/rules/cp001_x.rs"
        ));
        assert!(!is_planned("crates/chronotary-oracle/tests/it/loose.rs"));
    }

    /// The smell detectors must recognize their target lines and ignore normal code.
    #[test]
    fn smell_detectors_match_the_rubric_lines() {
        assert!(is_banner("// -----"));
        assert!(!is_banner("// a note"));
        assert!(is_restating_comment("// Return the value"));
        assert!(!is_restating_comment("// Returns the value"));
        let keyword = "fn";
        assert!(is_weak_test_line(&format!("    {keyword} test_1() {{}}")));
        assert!(is_weak_test_line(&format!("    {keyword} it_works() {{}}")));
        assert!(!is_weak_test_line(&format!(
            "    {keyword} t_01_001_parse_ranges() {{}}"
        )));
    }
}
