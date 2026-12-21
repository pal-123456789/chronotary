//! Repository automation tasks for Chronotary.

#![forbid(unsafe_code)]

mod agreement;
mod book;
mod check_deps;
mod check_fixture_flips;
mod check_history;
mod check_secrets;
mod check_workflows;
mod corpus;
mod cov_gate;
mod cov_site;
mod dist;
mod docs_check;
mod dogfood;
mod facts;
mod gen_queries;
mod mutants;
mod mutants_summary;
mod readme_check;
mod release_notes;
mod repro;
mod rng;
mod sbom_check;
mod smells;
mod supply_chain;
mod test_all;
mod wasm;
mod web_check;
mod zones;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <command>\ncommands: agreement, book, check-deps, check-fixture-flips, check-history, check-secrets, check-workflows, corpus, cov-gate, cov-site, dist, docs-check, dogfood, facts, gen-queries, mutants-gate, mutants-merge, mutants-rekey, mutants-report, mutants-summary, readme-check, release-notes, repro-compare, sbom-check, smells, supply-chain, test-all, wasm, web-check";

fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("agreement") => Ok(agreement::run(&args[1..])),
        Some("book") => Ok(book::run(&args[1..])),
        Some("check-deps") => check_deps::run(),
        Some("check-fixture-flips") => check_fixture_flips::run(&args[1..]),
        Some("check-history") => check_history::run(&args[1..]),
        Some("check-secrets") => check_secrets::run(&args[1..]),
        Some("check-workflows") => check_workflows::run(),
        Some("corpus") => corpus::run(&args[1..]),
        Some("cov-gate") => cov_gate::run(&args[1..]),
        Some("cov-site") => cov_site::run(&args[1..]),
        Some("dist") => dist::run(&args[1..]),
        Some("docs-check") => docs_check::run(&args[1..]),
        Some("dogfood") => Ok(dogfood::run(&args[1..])),
        Some("facts") => Ok(facts::run(&args[1..])),
        Some("gen-queries") => gen_queries::run(&args[1..]),
        Some("mutants-gate") => mutants::run_gate(&args[1..]),
        Some("mutants-merge") => mutants::run_merge(&args[1..]),
        Some("mutants-rekey") => mutants::run_rekey(&args[1..]),
        Some("mutants-report") => mutants::run_report(&args[1..]),
        Some("mutants-summary") => mutants_summary::run(&args[1..]),
        Some("readme-check") => readme_check::run(&args[1..]),
        Some("release-notes") => release_notes::run(&args[1..]),
        Some("repro-compare") => repro::run(&args[1..]),
        Some("sbom-check") => sbom_check::run(&args[1..]),
        Some("smells") => Ok(smells::run()),
        Some("supply-chain") => supply_chain::run(&args[1..]),
        Some("test-all") => test_all::run(&args[1..]),
        Some("wasm") => Ok(wasm::run(&args[1..])),
        Some("web-check") => Ok(web_check::run(&args[1..])),
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::from(64))
        }
    }
}
