//! Integration tests for the `chronotary` binary.

mod anti_laws;
mod audit;
mod book_commands;
mod cert;
mod cli_exit_codes;
mod decide_cli;
mod demo;
mod determinism;
mod diff_cli;
mod dist;
mod dist_manifest;
mod edge_driver;
mod engine_bugs;
mod explain_why;
mod hostile;
mod json_shape;
mod lint_cli;
mod lint_fix;
mod occurrences;
mod pin_cli;
mod readme_claims;
mod readme_commands;
mod replay;
mod scan_cli;
mod scan_multi;
mod selftest_cli;
mod textcheck;
mod translate_cli;
mod wasm_parity;

/// The xtask `dist` rendering tests run in-crate through `dist_manifest`.
mod check_deps {
    pub(crate) fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("repo root")
    }
}

/// Minimal unified-diff shim for the included `dist` freshness test.
mod docs_check {
    use std::fmt::Write as _;

    pub(crate) fn unified_diff(path: &str, old: &str, new: &str) -> String {
        let mut out = format!("--- a/{path}\n+++ b/{path}\n");
        for line in old.lines() {
            if !new.lines().any(|candidate| candidate == line) {
                let _ = writeln!(out, "-{line}");
            }
        }
        for line in new.lines() {
            if !old.lines().any(|candidate| candidate == line) {
                let _ = writeln!(out, "+{line}");
            }
        }
        out
    }
}
