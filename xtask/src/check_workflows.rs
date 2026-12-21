//! `cargo xtask check-workflows`: action pins, permissions, deploy gates and checksum order.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const FULL_SHA: usize = 40;
const WORKFLOW_DIR: &str = ".github/workflows";
const REQUIRED_NEEDS: [&str; 6] = ["test", "lint", "xtask", "selftest", "coverage", "site"];
const WRITE_PERMISSIONS: [&str; 3] = ["contents", "id-token", "attestations"];
const RELEASE_LEGS: [&str; 4] = [
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn indentation(line: &str) -> usize {
    line.chars()
        .take_while(|character| *character == ' ')
        .count()
}

fn is_pinned_sha(value: &str) -> bool {
    value.len() == FULL_SHA && value.chars().all(|character| character.is_ascii_hexdigit())
}

#[derive(Debug, Default, Clone)]
enum Perms {
    #[default]
    Absent,
    Scalar,
    Map(BTreeMap<String, String>),
}

#[derive(Debug, Default, Clone)]
struct Step {
    uses: Vec<String>,
    run: String,
}

#[derive(Debug, Default, Clone)]
struct Job {
    name: String,
    raw: String,
    if_expr: String,
    needs: Vec<String>,
    permissions: Perms,
    uses: Option<String>,
    steps: Vec<Step>,
}

#[derive(Debug, Default, Clone)]
struct Workflow {
    permissions: Perms,
    jobs: Vec<Job>,
}

fn flow_map(inner: &str) -> BTreeMap<String, String> {
    inner
        .split(',')
        .filter_map(|pair| {
            let (key, value) = pair.split_once(':')?;
            Some((
                key.trim().to_string(),
                value
                    .trim()
                    .trim_matches(|character| character == '\'' || character == '"')
                    .to_string(),
            ))
        })
        .collect()
}

fn read_perms(lines: &[&str], index: usize) -> Perms {
    let Some((_, rest)) = lines[index].split_once(':') else {
        return Perms::Absent;
    };
    let inline = rest.trim();
    if inline.starts_with('{') {
        let inner = inline.trim_start_matches('{').trim_end_matches('}');
        return Perms::Map(flow_map(inner));
    }
    if !inline.is_empty() && !inline.starts_with('#') {
        return Perms::Scalar;
    }
    let base = indentation(lines[index]);
    let mut map = BTreeMap::new();
    for line in &lines[index + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if indentation(line) <= base {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    Perms::Map(map)
}

fn read_property(lines: &[&str], base: usize, key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    let start = lines
        .iter()
        .position(|line| indentation(line) == base && line.trim_start().starts_with(&prefix))?;
    let first = lines[start]
        .split_once(':')
        .map_or("", |(_, value)| value.trim())
        .to_string();
    let mut parts = vec![first];
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if indentation(line) <= base {
            break;
        }
        parts.push(trimmed.to_string());
    }
    let joined = parts.join(" ");
    let cleaned = joined
        .trim()
        .trim_start_matches(['>', '|', '-'])
        .trim()
        .to_string();
    Some(cleaned)
}

fn read_needs(lines: &[&str]) -> Vec<String> {
    let Some(start) = lines
        .iter()
        .position(|line| indentation(line) == 4 && line.trim_start().starts_with("needs:"))
    else {
        return Vec::new();
    };
    let inline = lines[start]
        .split_once(':')
        .map_or("", |(_, value)| value.trim());
    if let Some(inner) = inline.strip_prefix('[') {
        return inner
            .trim_end_matches(']')
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
    }
    let mut needs = Vec::new();
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if indentation(line) <= 4 {
            break;
        }
        if let Some(item) = trimmed.strip_prefix('-') {
            needs.push(item.trim().to_string());
        }
    }
    needs
}

fn dedent(lines: &[String]) -> String {
    let minimum = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| indentation(line))
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                line.chars()
                    .skip(minimum)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_step(lines: &[&str]) -> Step {
    let mut step = Step::default();
    let mut run_lines: Vec<String> = Vec::new();
    let mut in_run = false;
    let mut key_indent = 8;
    for (index, line) in lines.iter().enumerate() {
        let (content, indent) = if index == 0 {
            let offset = line.find("- ").map_or(0, |position| position + 2);
            (line[offset..].to_string(), indentation(line) + 2)
        } else {
            (line.trim_start().to_string(), indentation(line))
        };
        if index == 0 {
            key_indent = indent;
        }
        if in_run {
            if line.trim().is_empty() || indent > key_indent {
                run_lines.push(line.to_string());
                continue;
            }
            in_run = false;
        }
        if indent != key_indent {
            continue;
        }
        if let Some(rest) = content.strip_prefix("uses:") {
            step.uses.push(rest.trim().to_string());
        } else if let Some(rest) = content.strip_prefix("run:") {
            let value = rest.trim();
            if value.is_empty() || value.starts_with('|') || value.starts_with('>') {
                in_run = true;
            } else {
                step.run = value.to_string();
            }
        }
    }
    if !run_lines.is_empty() {
        step.run = dedent(&run_lines);
    }
    step
}

fn read_steps(job_lines: &[&str]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for line in job_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if let Some(block) = current.as_mut() {
                block.push(line);
            }
            continue;
        }
        if indentation(line) == 6 && trimmed.starts_with("- ") {
            if let Some(block) = current.take() {
                steps.push(parse_step(&block));
            }
            current = Some(vec![line]);
        } else if let Some(block) = current.as_mut() {
            block.push(line);
        }
    }
    if let Some(block) = current {
        steps.push(parse_step(&block));
    }
    steps
}

fn read_job(name: String, block: &[&str]) -> Job {
    let if_expr = read_property(block, 4, "if").unwrap_or_default();
    let needs = read_needs(block);
    let permissions = block
        .iter()
        .position(|line| indentation(line) == 4 && line.trim_start().starts_with("permissions:"))
        .map_or(Perms::Absent, |index| read_perms(block, index));
    let uses = read_property(block, 4, "uses");
    let steps = read_steps(block);
    Job {
        name,
        raw: block.join("\n"),
        if_expr,
        needs,
        permissions,
        uses,
        steps,
    }
}

fn read_jobs(lines: &[&str]) -> Vec<Job> {
    let Some(start) = lines
        .iter()
        .position(|line| indentation(line) == 0 && line.trim() == "jobs:")
    else {
        return Vec::new();
    };
    let mut jobs = Vec::new();
    let mut index = start + 1;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if indentation(line) == 0 && !trimmed.is_empty() && !trimmed.starts_with('#') {
            break;
        }
        if indentation(line) == 2 && trimmed.ends_with(':') && !trimmed.starts_with('#') {
            let name = trimmed.trim_end_matches(':').trim().to_string();
            let start_of_block = index + 1;
            let mut end = start_of_block;
            while end < lines.len() {
                let candidate = lines[end];
                let candidate_trimmed = candidate.trim();
                if !candidate_trimmed.is_empty()
                    && !candidate_trimmed.starts_with('#')
                    && indentation(candidate) <= 2
                {
                    break;
                }
                end += 1;
            }
            jobs.push(read_job(name, &lines[start_of_block..end]));
            index = end;
            continue;
        }
        index += 1;
    }
    jobs
}

fn parse_workflow(text: &str) -> Workflow {
    let lines: Vec<&str> = text.lines().collect();
    let permissions = lines
        .iter()
        .position(|line| indentation(line) == 0 && line.trim_start().starts_with("permissions:"))
        .map_or(Perms::Absent, |index| read_perms(&lines, index));
    Workflow {
        permissions,
        jobs: read_jobs(&lines),
    }
}

fn workflow_permission_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    match &workflow.permissions {
        Perms::Map(map)
            if map.len() == 1 && map.get("contents").is_some_and(|value| value == "read") =>
        {
            Vec::new()
        }
        _ => vec![format!(
            "{file}: workflow-level permissions must be exactly {{ contents: read }}"
        )],
    }
}

fn validate_uses(file: &str, owner: &str, raw: &str) -> Vec<String> {
    let (value, comment) = raw
        .split_once('#')
        .map_or((raw, ""), |(value, comment)| (value, comment));
    let value = value.trim();
    if value.starts_with("./") {
        return Vec::new();
    }
    match value.split_once('@') {
        Some((_, reference)) if is_pinned_sha(reference) => {
            if comment.trim().is_empty() {
                vec![format!(
                    "{file} {owner}: `uses: {raw}` lacks the tag comment after the SHA"
                )]
            } else {
                Vec::new()
            }
        }
        _ => vec![format!(
            "{file} {owner}: `uses: {raw}` is not pinned to a full 40-hex commit SHA"
        )],
    }
}

fn pin_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    let mut problems = Vec::new();
    for job in &workflow.jobs {
        if let Some(uses) = &job.uses {
            problems.extend(validate_uses(file, &format!("job {}", job.name), uses));
        }
        for (index, step) in job.steps.iter().enumerate() {
            for uses in &step.uses {
                problems.extend(validate_uses(
                    file,
                    &format!("job {} step {}", job.name, index + 1),
                    uses,
                ));
            }
        }
    }
    problems
}

fn is_extraction(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.starts_with('#') {
        return false;
    }
    if trimmed == "unzip" || trimmed.starts_with("unzip ") {
        return true;
    }
    let Some(rest) = trimmed.strip_prefix("tar ") else {
        return false;
    };
    let old_style = rest
        .split_whitespace()
        .next()
        .is_some_and(|word| !word.starts_with('-') && word.contains('x'));
    old_style
        || rest.split_whitespace().any(|word| {
            word == "--extract"
                || (!word.starts_with("--") && word.starts_with('-') && word.contains('x'))
        })
}

fn run_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    let mut problems = Vec::new();
    for job in &workflow.jobs {
        let mut verified = false;
        for (index, step) in job.steps.iter().enumerate() {
            if step.run.contains("${{ inputs.") {
                problems.push(format!(
                    "{file} job {} step {}: inputs.* is expanded inside run:; pass it through env:",
                    job.name,
                    index + 1
                ));
            }
            for line in step.run.lines() {
                if line.contains("sha256sum -c") || line.contains("shasum -a 256 -c") {
                    verified = true;
                    continue;
                }
                if is_extraction(line) && !verified {
                    problems.push(format!(
                        "{file} job {} step {}: archive extracted before sha256sum -c",
                        job.name,
                        index + 1
                    ));
                }
            }
        }
    }
    problems
}

fn quoted_refs(expression: &str) -> Vec<String> {
    expression
        .split("github.ref ==")
        .skip(1)
        .filter_map(|part| {
            let rest = part.trim_start().strip_prefix('\'')?;
            let end = rest.find('\'')?;
            Some(rest[..end].to_string())
        })
        .collect()
}

fn pages_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let has_release = workflow.jobs.iter().any(|job| job.name == "release");
    for job in workflow.jobs.iter().filter(|job| job.name == "pages") {
        let mut required: Vec<String> = REQUIRED_NEEDS
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        if has_release {
            required.push("release".to_string());
        }
        for need in &required {
            if !job.needs.iter().any(|candidate| candidate == need) {
                problems.push(format!("{file} pages: needs gate lacks `{need}`"));
            }
            let success = format!("needs.{need}.result == 'success'");
            if need == "release" {
                let skipped = "needs.release.result == 'skipped'";
                if !job.if_expr.contains(&success) || !job.if_expr.contains(skipped) {
                    problems.push(format!(
                        "{file} pages: if must accept release success or skipped"
                    ));
                }
            } else if !job.if_expr.contains(&success) {
                problems.push(format!("{file} pages: if lacks `{success}`"));
            }
        }
        if !job.if_expr.contains("github.event_name == 'push'") {
            problems.push(format!("{file} pages: if lacks the push event gate"));
        }
        if !job
            .if_expr
            .contains("startsWith(github.ref, 'refs/tags/v')")
        {
            problems.push(format!("{file} pages: if lacks the version-tag condition"));
        }
        for reference in quoted_refs(&job.if_expr) {
            if reference != "refs/heads/main" && !reference.starts_with("refs/tags/") {
                problems.push(format!(
                    "{file} pages: deploys from unsupported ref `{reference}`"
                ));
            }
        }
        for forbidden in ["supply-chain", "repro-a", "repro-b", "repro-compare"] {
            if job.needs.iter().any(|need| need == forbidden) {
                problems.push(format!(
                    "{file} pages: needs must not include `{forbidden}`"
                ));
            }
        }
    }
    problems
}

fn has_write_permissions(perms: &Perms) -> bool {
    let Perms::Map(map) = perms else {
        return false;
    };
    map.len() == WRITE_PERMISSIONS.len()
        && WRITE_PERMISSIONS
            .iter()
            .all(|key| map.get(*key).is_some_and(|value| value == "write"))
}

fn release_caller_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    let mut problems = Vec::new();
    for job in &workflow.jobs {
        if job.uses.as_deref() != Some("./.github/workflows/release.yml") {
            continue;
        }
        if !job.if_expr.contains("github.event_name == 'push'")
            || !job
                .if_expr
                .contains("startsWith(github.ref, 'refs/tags/v')")
        {
            problems.push(format!("{file} release: must run on version tags only"));
        }
        for need in REQUIRED_NEEDS {
            if !job.needs.iter().any(|candidate| candidate == need) {
                problems.push(format!("{file} release: needs gate lacks `{need}`"));
            }
        }
        if !has_write_permissions(&job.permissions) {
            problems.push(format!(
                "{file} release: permissions must be contents, id-token and attestations write"
            ));
        }
    }
    problems
}

fn publish_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    let mut problems = Vec::new();
    for job in workflow.jobs.iter().filter(|job| job.name == "build") {
        if let Perms::Map(map) = &job.permissions
            && map.values().any(|value| value != "read")
        {
            problems.push(format!("{file} build: must not widen permissions"));
        }
    }
    for job in workflow.jobs.iter().filter(|job| job.name == "publish") {
        let attests = job.steps.iter().any(|step| {
            step.uses.iter().any(|uses| {
                uses.split_once('#')
                    .map_or(uses.as_str(), |(value, _)| value)
                    .trim()
                    .starts_with("actions/attest-build-provenance@")
            })
        });
        if !attests {
            problems.push(format!(
                "{file} publish: missing the build-provenance attestation step"
            ));
        }
        if !has_write_permissions(&job.permissions) {
            problems.push(format!(
                "{file} publish: permissions must be exactly contents, id-token and attestations write"
            ));
        }
    }
    problems
}

fn release_leg_problems(file: &str, text: &str) -> Vec<String> {
    if !file.ends_with("release.yml") {
        return Vec::new();
    }
    RELEASE_LEGS
        .iter()
        .filter(|target| !text.contains(**target))
        .map(|target| format!("{file}: release build matrix lacks `{target}`"))
        .collect()
}

fn has_pages_permissions(perms: &Perms) -> bool {
    let Perms::Map(map) = perms else {
        return false;
    };
    map.len() == 3
        && map.get("contents").is_some_and(|value| value == "read")
        && map.get("pages").is_some_and(|value| value == "write")
        && map.get("id-token").is_some_and(|value| value == "write")
}

fn liveness_problems(file: &str, workflow: &Workflow, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !text.contains("cron: '41 */6 * * *'") && !text.contains("cron: \"41 */6 * * *\"") {
        problems.push(format!(
            "{file}: schedule must be `41 */6 * * *` for the six-hour watch"
        ));
    }
    if !text.contains("workflow_dispatch:") || !text.contains("tag:") {
        problems.push(format!("{file}: needs the workflow_dispatch tag input"));
    }
    for name in ["pages", "release", "binary"] {
        if !workflow.jobs.iter().any(|job| job.name == name) {
            problems.push(format!("{file}: liveness lacks the `{name}` job"));
        }
    }
    for banned in ["rust-toolchain", "cargo build", "git push", "git tag"] {
        if text.contains(banned) {
            problems.push(format!(
                "{file}: scheduled liveness must not use `{banned}`"
            ));
        }
    }
    if !text.contains("ATTESTED") {
        problems.push(format!("{file}: liveness lacks the ATTESTED toggle"));
    }
    for job in &workflow.jobs {
        if job.steps.iter().any(|step| step.run.contains("--hostile"))
            && !job
                .steps
                .iter()
                .any(|step| step.run.contains("selftest --checks 2000"))
        {
            problems.push(format!(
                "{file} {}: hostile selftest must follow the plain selftest",
                job.name
            ));
        }
    }
    problems
}

fn redeploy_problems(file: &str, workflow: &Workflow, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !text.contains("workflow_dispatch:") {
        problems.push(format!("{file}: redeploy must be workflow_dispatch only"));
    }
    if !text.contains("tag:") {
        problems.push(format!("{file}: redeploy needs a tag input"));
    }
    if !text.contains("sha256sum -c") {
        problems.push(format!("{file}: redeploy must verify SHA256SUMS"));
    }
    if !text.contains("ATTESTED") {
        problems.push(format!("{file}: redeploy lacks the ATTESTED toggle"));
    }
    for job in workflow.jobs.iter().filter(|job| job.name == "redeploy") {
        if !has_pages_permissions(&job.permissions) {
            problems.push(format!(
                "{file} redeploy: permissions must be contents read, pages write and id-token write"
            ));
        }
    }
    problems
}

#[allow(clippy::too_many_lines)]
fn coverage_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" || !workflow.jobs.iter().any(|job| job.name == "site") {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(job) = workflow.jobs.iter().find(|job| job.name == "coverage") else {
        problems.push(format!("{file}: missing the coverage job (OD-06)"));
        return problems;
    };
    if !job.if_expr.trim().is_empty() {
        problems.push(format!(
            "{file} coverage: must run on every push and pull_request (no if gate)"
        ));
    }
    if !job.raw.contains("ubuntu-24.04") {
        problems.push(format!("{file} coverage: must run on ubuntu-24.04"));
    }
    for needle in [
        "llvm-tools-preview",
        "cargo-llvm-cov@0.9.3",
        "cargo llvm-cov clean --workspace",
        "cargo llvm-cov --workspace --locked --no-report",
        "cargo llvm-cov report --json --summary-only",
        "cargo llvm-cov report --lcov",
        "cargo xtask cov-gate --summary",
        "--lcov target/llvm-cov/lcov.info",
        "cargo xtask cov-site",
    ] {
        if !job.raw.contains(needle) {
            problems.push(format!("{file} coverage: must contain `{needle}`"));
        }
    }
    if !job.raw.contains("name: coverage-site") || !job.raw.contains("path: out/coverage") {
        problems.push(format!(
            "{file} coverage: must upload the report as artifact coverage-site from out/coverage"
        ));
    }
    if let Some(site) = workflow.jobs.iter().find(|job| job.name == "site") {
        if !site.needs.iter().any(|need| need == "coverage") {
            problems.push(format!("{file} site: needs must include coverage"));
        }
        let download = site.steps.iter().position(|step| {
            step.uses
                .iter()
                .any(|uses| uses.contains("download-artifact"))
        });
        let facts = site
            .steps
            .iter()
            .position(|step| step.run.contains("xtask facts"));
        let downloads_coverage = site.raw.contains("name: coverage-site")
            && site.raw.contains("path: out/site/coverage");
        if !downloads_coverage {
            problems.push(format!(
                "{file} site: must download coverage-site into out/site/coverage"
            ));
        }
        if let (Some(download), Some(facts)) = (download, facts)
            && download > facts
        {
            problems.push(format!(
                "{file} site: coverage-site must be downloaded before facts"
            ));
        }
    }
    problems
}

fn deploy_smoke_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" || !workflow.jobs.iter().any(|job| job.name == "pages") {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(smoke) = workflow.jobs.iter().find(|job| job.name == "deploy-smoke") else {
        problems.push(format!("{file}: missing the deploy-smoke job after pages"));
        return problems;
    };
    if !smoke.needs.iter().any(|need| need == "pages") {
        problems.push(format!("{file} deploy-smoke: needs must include pages"));
    }
    if !smoke.if_expr.contains("needs.pages.result == 'success'") {
        problems.push(format!(
            "{file} deploy-smoke: if must accept a successful pages job"
        ));
    }
    if !smoke
        .steps
        .iter()
        .any(|step| step.run.contains("deploy-smoke.sh"))
    {
        problems.push(format!(
            "{file} deploy-smoke: must run .github/scripts/deploy-smoke.sh"
        ));
    }
    problems.extend(deploy_smoke_parity_problems(file, smoke));
    if let Some(site) = workflow.jobs.iter().find(|job| job.name == "site") {
        let runs = site
            .steps
            .iter()
            .map(|step| step.run.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [
            "xtask book --out out/site/book --check",
            "xtask facts",
            "xtask web-check",
        ] {
            if !runs.contains(needle) {
                problems.push(format!("{file} site: must run `{needle}`"));
            }
        }
        if !site.raw.contains("mdbook@0.5.4") {
            problems.push(format!("{file} site: must install mdbook@0.5.4"));
        }
    }
    problems
}

fn deploy_smoke_script_problems() -> Vec<String> {
    let script = repo_root().join(".github/scripts/deploy-smoke.sh");
    let Ok(text) = std::fs::read_to_string(&script) else {
        return vec!["deploy-smoke.sh cannot be read".to_string()];
    };
    let mut problems = Vec::new();
    for needle in [
        "coverage/index.html",
        "coverage/coverage.json",
        "served_coverage_commit",
        "EXPECTED_COMMIT",
        "book/book.json",
        "book/index.html",
        "SOUNDNESS.html",
        "dialects/vixie.html",
        "deploy-smoke-book.mjs",
        "snapshot-book.json",
    ] {
        if !text.contains(needle) {
            problems.push(format!(
                ".github/scripts/deploy-smoke.sh: must check the book (`{needle}`)"
            ));
        }
    }
    problems
}

fn deploy_smoke_parity_problems(file: &str, smoke: &Job) -> Vec<String> {
    let mut problems = Vec::new();
    let runs = smoke
        .steps
        .iter()
        .map(|step| step.run.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if !runs.contains("deploy-smoke-parity.mjs") {
        problems.push(format!(
            "{file} deploy-smoke: must run .github/scripts/deploy-smoke-parity.mjs"
        ));
    }
    if !runs.contains("chronotary-cli") || !runs.contains("cargo build") {
        problems.push(format!(
            "{file} deploy-smoke: must build the CLI from the same commit for the parity check"
        ));
    }
    if !smoke.raw.contains("CHRONOTARY_VERSION") {
        problems.push(format!(
            "{file} deploy-smoke: must set CHRONOTARY_VERSION to the site's value"
        ));
    }
    if !smoke.steps.iter().any(|step| {
        step.uses
            .iter()
            .any(|uses| uses.trim_start().starts_with("actions/setup-node@"))
    }) {
        problems.push(format!(
            "{file} deploy-smoke: must set up Node with actions/setup-node"
        ));
    }
    if !smoke.raw.contains("node-version: '24'")
        && !smoke.raw.contains("node-version: \"24\"")
        && !smoke.raw.contains("node-version: 24")
    {
        problems.push(format!(
            "{file} deploy-smoke: the parity check needs Node 24"
        ));
    }
    problems
}

fn action_e2e_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let Some(job) = workflow.jobs.iter().find(|job| job.name == "action-e2e") else {
        return vec![format!(
            "{file}: missing the action-e2e job on the three operating systems"
        )];
    };
    let mut problems = Vec::new();
    if !job.if_expr.is_empty() {
        problems.push(format!(
            "{file} action-e2e: must run on every push and pull request"
        ));
    }
    for os in ["ubuntu-latest", "windows-latest", "macos-latest"] {
        if !job.raw.contains(os) {
            problems.push(format!("{file} action-e2e: matrix lacks `{os}`"));
        }
    }
    let uses_local = job.steps.iter().any(|step| {
        step.uses.iter().any(|uses| {
            let value = uses
                .split_once('#')
                .map_or(uses.as_str(), |(value, _)| value);
            value.trim() == "./"
        })
    });
    if !uses_local {
        problems.push(format!(
            "{file} action-e2e: must run the local composite Action with `uses: ./`"
        ));
    }
    if !job.raw.contains("upload-sarif: \"false\"")
        && !job.raw.contains("upload-sarif: 'false'")
        && !job.raw.contains("upload-sarif: false")
    {
        problems.push(format!("{file} action-e2e: must set upload-sarif: false"));
    }
    if !job.raw.contains("version:") {
        problems.push(format!(
            "{file} action-e2e: must pass the Action version explicitly"
        ));
    }
    let runs = job
        .steps
        .iter()
        .map(|step| step.run.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if !runs.contains("chronotary.sarif") {
        problems.push(format!(
            "{file} action-e2e: must check the SARIF report written by the Action"
        ));
    }
    if !runs.contains("GITHUB_STEP_SUMMARY") && !runs.contains("chronotary-summary.txt") {
        problems.push(format!(
            "{file} action-e2e: must check the job summary written by the Action"
        ));
    }
    problems
}

fn readme_first_screen_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let Some(job) = workflow
        .jobs
        .iter()
        .find(|job| job.name == "readme-first-screen")
    else {
        return vec![format!(
            "{file}: missing the readme-first-screen job (T-21-011)"
        )];
    };
    let mut problems = Vec::new();
    if !job.if_expr.contains("github.event_name == 'push'")
        || !job.if_expr.contains("github.ref == 'refs/heads/main'")
    {
        problems.push(format!(
            "{file} readme-first-screen: must run on pushes to main"
        ));
    }
    if job
        .steps
        .iter()
        .any(|step| step.uses.iter().any(|uses| uses.contains("rust-cache")))
    {
        problems.push(format!(
            "{file} readme-first-screen: must not use a build cache"
        ));
    }
    let runs = job
        .steps
        .iter()
        .map(|step| step.run.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if !runs.contains("git clone") || !runs.contains("$GITHUB_SHA") {
        problems.push(format!(
            "{file} readme-first-screen: must clone the pushed commit"
        ));
    }
    if !runs.contains("readme-check --first-screen") {
        problems.push(format!(
            "{file} readme-first-screen: must run `readme-check --first-screen`"
        ));
    }
    if !runs.contains("CARGO_TARGET_DIR") || !runs.contains("rm -rf") || !runs.contains("mkdir -p")
    {
        problems.push(format!(
            "{file} readme-first-screen: must run with an empty CARGO_TARGET_DIR"
        ));
    }
    problems
}

fn job_runs(job: &Job) -> String {
    job.steps
        .iter()
        .map(|step| step.run.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn ci_dist_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(shells) = workflow.jobs.iter().find(|job| job.name == "dist-shells") else {
        return vec![format!("{file}: missing the dist-shells job")];
    };
    if !shells.raw.contains("ubuntu-24.04") {
        problems.push(format!("{file} dist-shells: must run on ubuntu-24.04"));
    }
    if !shells.if_expr.is_empty() {
        problems.push(format!(
            "{file} dist-shells: must run on every push and pull request"
        ));
    }
    let runs = job_runs(shells);
    for needle in [
        "dist/completions/chronotary.bash",
        "dist/completions/chronotary.fish",
        "zsh -n",
        "groff -man",
        "mandoc -Tlint",
        "touch eq otherfile",
        "! grep -qx otherfile b.txt",
        "COMPREPLY",
        "complete -C",
        "chronotary-eq.1",
    ] {
        if !runs.contains(needle) {
            problems.push(format!("{file} dist-shells: must run `{needle}`"));
        }
    }
    let Some(pwsh) = workflow.jobs.iter().find(|job| job.name == "dist-pwsh") else {
        return {
            problems.push(format!("{file}: missing the dist-pwsh job"));
            problems
        };
    };
    if !pwsh.raw.contains("windows-latest") {
        problems.push(format!("{file} dist-pwsh: must run on windows-latest"));
    }
    let pwsh_runs = job_runs(pwsh);
    for needle in ["TabExpansion2", "_chronotary.ps1", "chronotary e"] {
        if !pwsh_runs.contains(needle) {
            problems.push(format!("{file} dist-pwsh: must run `{needle}`"));
        }
    }
    match workflow.jobs.iter().find(|job| job.name == "xtask") {
        Some(xtask) if job_runs(xtask).contains("cargo xtask dist --check") => {}
        _ => problems.push(format!("{file} xtask: must run `cargo xtask dist --check`")),
    }
    problems
}

fn release_dist_problems(file: &str, workflow: &Workflow, text: &str) -> Vec<String> {
    if file != "release.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(build) = workflow.jobs.iter().find(|job| job.name == "build") else {
        return vec![format!("{file}: missing the build job")];
    };
    let build_runs = job_runs(build);
    for needle in [
        "dist/completions",
        "dist/man",
        "tar --sort=name",
        "gtar --sort=name",
        "Compress-Archive",
    ] {
        if !build_runs.contains(needle) {
            problems.push(format!("{file} build: archives must use `{needle}`"));
        }
    }
    let Some(publish) = workflow.jobs.iter().find(|job| job.name == "publish") else {
        return vec![format!("{file}: missing the publish job")];
    };
    let publish_runs = job_runs(publish);
    for needle in [
        "cargo xtask dist --release",
        "--sums dist/SHA256SUMS",
        "--out dist-out",
    ] {
        if !publish_runs.contains(needle) {
            problems.push(format!("{file} publish: must run `{needle}`"));
        }
    }
    for needle in ["dist-out/chronotary.json", "dist-out/chronotary.rb"] {
        if !publish.raw.contains(needle) {
            problems.push(format!("{file} publish: must attach `{needle}`"));
        }
    }
    if !publish.raw.contains("subject-path: 'dist-out/*'") {
        problems.push(format!(
            "{file} publish: must attest the dist-out manifests"
        ));
    }
    let checksums = text.find("sha256sum chronotary").unwrap_or(usize::MAX);
    let manifests = text.find("cargo xtask dist --release").unwrap_or(0);
    if checksums == usize::MAX || checksums > manifests {
        problems.push(format!(
            "{file} publish: dist manifests must be generated after SHA256SUMS"
        ));
    }
    problems
}

fn dist_install_problems(file: &str, workflow: &Workflow, text: &str) -> Vec<String> {
    if file != "dist-install.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for needle in [
        "release:",
        "types: [published]",
        "workflow_dispatch:",
        "tag:",
    ] {
        if !text.contains(needle) {
            problems.push(format!("{file}: trigger lacks `{needle}`"));
        }
    }
    let Some(job) = workflow.jobs.iter().find(|job| job.name == "dist-install") else {
        return vec![format!("{file}: missing the dist-install job")];
    };
    let runs = job_runs(job);
    for needle in [
        "sha256sum -c --ignore-missing",
        "shasum -a 256 -c",
        "sums copy differs from release",
        "brew install",
        "brew test",
        "brew style",
        "scoop install",
        "cargo binstall",
        "selftest --checks 2000",
        "--version",
    ] {
        if !runs.contains(needle) {
            problems.push(format!("{file} dist-install: must run `{needle}`"));
        }
    }
    problems
}

fn read_only_job(job: &Job) -> bool {
    matches!(
        &job.permissions,
        Perms::Map(map)
            if map.len() == 1 && map.get("contents").is_some_and(|value| value == "read")
    )
}

fn job_env(job: &Job) -> BTreeMap<String, String> {
    let lines: Vec<&str> = job.raw.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| indentation(line) == 4 && line.trim_start().starts_with("env:"))
    else {
        return BTreeMap::new();
    };
    let mut env = BTreeMap::new();
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if indentation(line) <= 4 {
            break;
        }
        if indentation(line) == 6
            && let Some((key, value)) = trimmed.split_once(':')
        {
            env.insert(
                key.trim().to_string(),
                value
                    .trim()
                    .trim_matches(|character| character == '\'' || character == '"')
                    .to_string(),
            );
        }
    }
    env
}

fn check_runs(file: &str, job_name: &str, job: &Job, needles: &[&str], problems: &mut Vec<String>) {
    let runs = job_runs(job);
    for needle in needles {
        if !runs.contains(needle) {
            problems.push(format!("{file} {job_name}: must run `{needle}`"));
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns the supply-chain job's pins, permissions, commands and artifact"
)]
fn ci_supply_chain_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(job) = workflow.jobs.iter().find(|job| job.name == "supply-chain") else {
        return vec![format!("{file}: missing the supply-chain job")];
    };
    if !job.if_expr.is_empty() {
        problems.push(format!(
            "{file} supply-chain: must run on every push and pull request"
        ));
    }
    if !job.raw.contains("runs-on: ubuntu-24.04") {
        problems.push(format!("{file} supply-chain: must run on ubuntu-24.04"));
    }
    if !read_only_job(job) {
        problems.push(format!(
            "{file} supply-chain: permissions must be exactly {{ contents: read }}"
        ));
    }
    check_runs(
        file,
        "supply-chain",
        job,
        &[
            "cargo fetch --locked",
            "cargo deny --locked --format json check advisories",
            "cargo audit --deny warnings",
            "cargo xtask supply-chain --print-audit-ignores",
            "cargo deny --locked check",
            "cargo xtask supply-chain",
            "--deny-json deny-advisories.jsonl",
            "--audit-json audit.json",
            "--out supply-chain.json",
            "--verify",
        ],
        &mut problems,
    );
    if !job.raw.contains("cargo-deny@0.22.3") || !job.raw.contains("cargo-audit@0.23.0") {
        problems.push(format!(
            "{file} supply-chain: must install cargo-deny 0.22.3 and cargo-audit 0.23.0"
        ));
    }
    if !job.steps.iter().any(|step| {
        step.uses
            .iter()
            .any(|uses| uses.contains("taiki-e/install-action@"))
    }) {
        problems.push(format!(
            "{file} supply-chain: must install the tools with taiki-e/install-action"
        ));
    }
    if !job.raw.contains("cargo geiger") || !job.raw.contains("continue-on-error: true") {
        problems.push(format!(
            "{file} supply-chain: cargo-geiger must be optional so the census is the fallback"
        ));
    }
    if !job.raw.contains("name: supply-chain-json") || !job.raw.contains("path: supply-chain.json")
    {
        problems.push(format!(
            "{file} supply-chain: must upload supply-chain.json as supply-chain-json"
        ));
    }
    match workflow.jobs.iter().find(|job| job.name == "xtask") {
        Some(xtask) if job_runs(xtask).contains("cargo xtask supply-chain --verify") => {}
        _ => problems.push(format!(
            "{file} xtask: must run `cargo xtask supply-chain --verify`"
        )),
    }
    problems
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the shared repro recipe is checked as one unit for both repro-a and repro-b"
)]
fn repro_job_problems(file: &str, name: &str, job: &Job) -> Vec<String> {
    let mut problems = Vec::new();
    if !job.if_expr.contains("github.event_name == 'push'")
        || !job.if_expr.contains("github.ref == 'refs/heads/main'")
    {
        problems.push(format!("{file} {name}: must run on pushes to main"));
    }
    if !job.raw.contains("runs-on: ubuntu-24.04") {
        problems.push(format!("{file} {name}: must run on ubuntu-24.04"));
    }
    if !read_only_job(job) {
        problems.push(format!(
            "{file} {name}: permissions must be exactly {{ contents: read }}"
        ));
    }
    let env = job_env(job);
    if env
        .get("CHRONOTARY_COMMIT")
        .is_none_or(|value| !value.contains("github.sha"))
    {
        problems.push(format!(
            "{file} {name}: env CHRONOTARY_COMMIT must be github.sha"
        ));
    }
    if env.get("CARGO_INCREMENTAL").map(String::as_str) != Some("0") {
        problems.push(format!("{file} {name}: env CARGO_INCREMENTAL must be '0'"));
    }
    if !job.raw.contains("toolchain: '1.98.0'")
        || !job.raw.contains("targets: x86_64-unknown-linux-musl")
    {
        problems.push(format!(
            "{file} {name}: must install toolchain 1.98.0 with the musl target"
        ));
    }
    check_runs(
        file,
        name,
        job,
        &[
            "sudo apt-get install -y musl-tools",
            "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)",
            ">> \"$GITHUB_ENV\"",
            "cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli",
            "rustc -Vv",
            "image.txt",
            "sha256sum",
            "--version | grep -F \"${GITHUB_SHA:0:12}\"",
        ],
        &mut problems,
    );
    if !job.raw.contains(&format!("name: {name}")) || !job.raw.contains(&format!("path: {name}")) {
        problems.push(format!("{file} {name}: must upload the {name} artifact"));
    }
    if !job.steps.iter().any(|step| {
        step.uses
            .iter()
            .any(|uses| uses.contains("actions/upload-artifact@"))
    }) {
        problems.push(format!(
            "{file} {name}: must upload its hash record with actions/upload-artifact"
        ));
    }
    problems
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: repro-a, repro-b, their env equality and repro-compare are one CI guard"
)]
fn ci_repro_problems(file: &str, workflow: &Workflow) -> Vec<String> {
    if file != "ci.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let repro_a = workflow.jobs.iter().find(|job| job.name == "repro-a");
    let repro_b = workflow.jobs.iter().find(|job| job.name == "repro-b");
    for (name, job) in [("repro-a", repro_a), ("repro-b", repro_b)] {
        match job {
            Some(job) => problems.extend(repro_job_problems(file, name, job)),
            None => problems.push(format!("{file}: missing the {name} job")),
        }
    }
    if let Some(job) = repro_b {
        if !job.raw.contains("path: elsewhere/x") {
            problems.push(format!("{file} repro-b: must check out into elsewhere/x"));
        }
        if !job_env(job)
            .get("CARGO_TARGET_DIR")
            .is_some_and(|value| value.contains("runner.temp"))
            && !job.raw.contains("runner.temp")
        {
            problems.push(format!(
                "{file} repro-b: must set CARGO_TARGET_DIR to a runner-temp path"
            ));
        }
        if job
            .steps
            .iter()
            .any(|step| step.uses.iter().any(|uses| uses.contains("rust-cache")))
        {
            problems.push(format!(
                "{file} repro-b: must be a cold build without rust-cache"
            ));
        }
    }
    if let Some(job) = repro_a
        && !job
            .steps
            .iter()
            .any(|step| step.uses.iter().any(|uses| uses.contains("rust-cache")))
    {
        problems.push(format!("{file} repro-a: must use rust-cache"));
    }
    if let (Some(a), Some(b)) = (repro_a, repro_b) {
        let env_a = job_env(a);
        let env_b = job_env(b);
        for key in ["CHRONOTARY_COMMIT", "CARGO_INCREMENTAL"] {
            if env_a.get(key) != env_b.get(key) {
                problems.push(format!("{file} repro-a/repro-b: env `{key}` differs"));
            }
        }
    }
    let Some(compare) = workflow.jobs.iter().find(|job| job.name == "repro-compare") else {
        problems.push(format!("{file}: missing the repro-compare job"));
        return problems;
    };
    if !compare.if_expr.contains("github.event_name == 'push'")
        || !compare.if_expr.contains("github.ref == 'refs/heads/main'")
    {
        problems.push(format!("{file} repro-compare: must run on pushes to main"));
    }
    if !compare.needs.iter().any(|need| need == "repro-a")
        || !compare.needs.iter().any(|need| need == "repro-b")
    {
        problems.push(format!(
            "{file} repro-compare: needs must include repro-a and repro-b"
        ));
    }
    if !compare.raw.contains("runs-on: ubuntu-24.04") {
        problems.push(format!("{file} repro-compare: must run on ubuntu-24.04"));
    }
    if !read_only_job(compare) {
        problems.push(format!(
            "{file} repro-compare: permissions must be exactly {{ contents: read }}"
        ));
    }
    if !job_runs(compare).contains("cargo xtask repro-compare repro-a repro-b") {
        problems.push(format!(
            "{file} repro-compare: must run `cargo xtask repro-compare repro-a repro-b`"
        ));
    }
    if !compare.raw.contains("name: repro-a") || !compare.raw.contains("name: repro-b") {
        problems.push(format!(
            "{file} repro-compare: must download the repro-a and repro-b artifacts"
        ));
    }
    problems
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the release Linux leg, repro-check and the SBOM publish order are one release-path guard"
)]
fn release_repro_problems(file: &str, workflow: &Workflow, text: &str) -> Vec<String> {
    if file != "release.yml" {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let Some(build) = workflow.jobs.iter().find(|job| job.name == "build") else {
        return vec![format!("{file}: missing the build job")];
    };
    let linux = text
        .lines()
        .find(|line| line.contains("target: x86_64-unknown-linux-musl"))
        .unwrap_or("");
    if !linux.contains("os: ubuntu-24.04") {
        problems.push(format!(
            "{file} build: the Linux leg must run on ubuntu-24.04"
        ));
    }
    if !linux.contains("toolchain: '1.98.0'") {
        problems.push(format!(
            "{file} build: the Linux leg must use toolchain 1.98.0"
        ));
    }
    let build_env = job_env(build);
    if build_env
        .get("CHRONOTARY_COMMIT")
        .is_none_or(|value| !value.contains("github.sha"))
    {
        problems.push(format!(
            "{file} build: env CHRONOTARY_COMMIT must be github.sha"
        ));
    }
    if build_env.get("CARGO_INCREMENTAL").map(String::as_str) != Some("0") {
        problems.push(format!("{file} build: env CARGO_INCREMENTAL must be '0'"));
    }
    check_runs(
        file,
        "build",
        build,
        &[
            "sudo apt-get install -y musl-tools",
            "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)",
            "cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli",
        ],
        &mut problems,
    );
    let Some(repro) = workflow.jobs.iter().find(|job| job.name == "repro-check") else {
        problems.push(format!("{file}: missing the repro-check job"));
        return problems;
    };
    if !repro.needs.iter().any(|need| need == "build") {
        problems.push(format!("{file} repro-check: needs must include build"));
    }
    if !repro.raw.contains("runs-on: ubuntu-24.04") {
        problems.push(format!("{file} repro-check: must run on ubuntu-24.04"));
    }
    if !read_only_job(repro) {
        problems.push(format!(
            "{file} repro-check: permissions must be exactly {{ contents: read }}"
        ));
    }
    let repro_env = job_env(repro);
    for key in ["CHRONOTARY_COMMIT", "CARGO_INCREMENTAL"] {
        if build_env.get(key) != repro_env.get(key) {
            problems.push(format!("{file} build/repro-check: env `{key}` differs"));
        }
    }
    if !repro.raw.contains("path: elsewhere/x") {
        problems.push(format!(
            "{file} repro-check: must check out into elsewhere/x"
        ));
    }
    if !repro.raw.contains("bin-x86_64-unknown-linux-musl") {
        problems.push(format!(
            "{file} repro-check: must download bin-x86_64-unknown-linux-musl"
        ));
    }
    check_runs(
        file,
        "repro-check",
        repro,
        &[
            "rustc -Vv",
            "image.txt",
            "cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli",
            "cargo xtask repro-compare",
        ],
        &mut problems,
    );
    let Some(publish) = workflow.jobs.iter().find(|job| job.name == "publish") else {
        problems.push(format!("{file}: missing the publish job"));
        return problems;
    };
    if publish.needs.iter().any(|need| need == "repro-check") {
        problems.push(format!(
            "{file} publish: repro-check must not be in publish's needs"
        ));
    }
    if !publish.steps.iter().any(|step| {
        step.uses
            .iter()
            .any(|uses| uses.contains("taiki-e/install-action@"))
    }) {
        problems.push(format!(
            "{file} publish: must install cargo-cyclonedx with taiki-e/install-action"
        ));
    }
    check_runs(
        file,
        "publish",
        publish,
        &[
            "cargo cyclonedx --manifest-path crates/chronotary-cli/Cargo.toml",
            "--format json",
            "--spec-version 1.5",
            "--target x86_64-unknown-linux-musl",
            "--override-filename chronotary-sbom",
            "chronotary-$TAG.cdx.json",
            "cargo xtask sbom-check",
        ],
        &mut problems,
    );
    let cyclonedx = text.find("cargo cyclonedx").unwrap_or(usize::MAX);
    let checksums = text.find("sha256sum chronotary").unwrap_or(0);
    if cyclonedx == usize::MAX || cyclonedx > checksums {
        problems.push(format!(
            "{file} publish: the SBOM must be generated before SHA256SUMS"
        ));
    }
    problems
}

fn problems_for(file: &str, text: &str) -> Vec<String> {
    let workflow = parse_workflow(text);
    let mut problems = workflow_permission_problems(file, &workflow);
    problems.extend(pin_problems(file, &workflow));
    problems.extend(run_problems(file, &workflow));
    problems.extend(pages_problems(file, &workflow));
    problems.extend(coverage_problems(file, &workflow));
    problems.extend(release_caller_problems(file, &workflow));
    problems.extend(publish_problems(file, &workflow));
    problems.extend(release_leg_problems(file, text));
    problems.extend(ci_supply_chain_problems(file, &workflow));
    problems.extend(ci_repro_problems(file, &workflow));
    problems.extend(release_repro_problems(file, &workflow, text));
    problems.extend(deploy_smoke_problems(file, &workflow));
    if file == "ci.yml" {
        problems.extend(deploy_smoke_script_problems());
    }
    problems.extend(action_e2e_problems(file, &workflow));
    problems.extend(readme_first_screen_problems(file, &workflow));
    problems.extend(ci_dist_problems(file, &workflow));
    problems.extend(ci_corpus_problems(file, text));
    problems.extend(release_dist_problems(file, &workflow, text));
    problems.extend(dist_install_problems(file, &workflow, text));
    if file.ends_with("liveness.yml") {
        problems.extend(liveness_problems(file, &workflow, text));
    }
    if file.ends_with("redeploy.yml") {
        problems.extend(redeploy_problems(file, &workflow, text));
    }
    problems
}

/// OD-02: CI recomputes the corpus study from committed rows and never
/// collects. The stats step must precede `docs-check --verify`.
fn ci_corpus_problems(file: &str, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if text.contains("cargo xtask corpus collect") {
        problems.push(format!(
            "{file}: CI must never run `cargo xtask corpus collect`; collection needs a human `gh` login"
        ));
    }
    if let Some(docs) = text.find("cargo xtask docs-check") {
        match text.find("cargo xtask corpus stats") {
            Some(stats) if stats < docs => {}
            Some(_) => problems.push(format!(
                "{file}: `cargo xtask corpus stats` must run before `cargo xtask docs-check`"
            )),
            None => problems.push(format!(
                "{file}: `cargo xtask docs-check` needs `cargo xtask corpus stats --now 2026-12-18T18:00:00Z` first"
            )),
        }
    }
    problems
}

/// A plain `run:` scalar may not contain `: `; quote it or use a block scalar.
fn action_manifest_problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(value) = trimmed.strip_prefix("run:") else {
            continue;
        };
        let value = value.trim_start();
        if value.starts_with('|')
            || value.starts_with('>')
            || value.starts_with('"')
            || value.starts_with('\'')
        {
            continue;
        }
        if value.contains(": ") {
            problems.push(format!(
                "action.yml:{}: unquoted `: ` in a run scalar; use a block scalar",
                index + 1
            ));
        }
    }
    problems
}

/// Runs the workflow checks and returns exit code 0 or 1.
pub fn run() -> Result<ExitCode> {
    let root = repo_root();
    let directory = root.join(WORKFLOW_DIR);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .with_context(|| format!("read {}", directory.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yml" || extension == "yaml")
        })
        .collect();
    files.sort();
    if files.is_empty() {
        println!("problem: no workflow files under {WORKFLOW_DIR}");
        println!("xtask check-workflows: FAILED (1 problems)");
        return Ok(ExitCode::from(1));
    }
    let mut problems = Vec::new();
    for path in &files {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        problems.extend(problems_for(&name, &text));
    }
    if let Ok(text) = std::fs::read_to_string(root.join("action.yml")) {
        problems.extend(action_manifest_problems(&text));
    }
    problems.extend(deploy_smoke_script_problems());
    for problem in &problems {
        println!("problem: {problem}");
    }
    if problems.is_empty() {
        println!("xtask check-workflows: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        println!(
            "xtask check-workflows: FAILED ({} problems)",
            problems.len()
        );
        Ok(ExitCode::from(1))
    }
}

#[cfg(test)]
mod tests {
    use super::problems_for;

    const PINNED: &str = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1";
    const README_FIRST_SCREEN_JOB: &str = "  readme-first-screen:\n    if: github.event_name == 'push' && github.ref == 'refs/heads/main'\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          git clone --no-hardlinks \"$GITHUB_WORKSPACE\" \"$RUNNER_TEMP/readme-clone\"\n          git -C \"$RUNNER_TEMP/readme-clone\" checkout --detach \"$GITHUB_SHA\"\n          target=\"$RUNNER_TEMP/readme-first-screen-target\"\n          rm -rf \"$target\"\n          mkdir -p \"$target\"\n          CARGO_TARGET_DIR=\"$target\" \"$RUNNER_TEMP/readme-xtask-target/debug/xtask\" readme-check --first-screen\n";
    const ACTION_E2E_JOB: &str = "  action-e2e:\n    strategy:\n      fail-fast: false\n      matrix:\n        os: [ubuntu-latest, windows-latest, macos-latest]\n    runs-on: ${{ matrix.os }}\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n      - uses: ./\n        with:\n          path: examples/clean-repo\n          version: v1.0.1\n          upload-sarif: \"false\"\n      - shell: bash\n        run: |\n          test -s chronotary.sarif\n          grep -q 'files,' \"$GITHUB_STEP_SUMMARY\"\n";
    const DIST_CI_JOBS: &str = "  dist-shells:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: |\n          touch eq otherfile\n          echo 'dist/completions/chronotary.bash COMPREPLY'\n          echo 'dist/completions/chronotary.fish complete -C'\n          echo '! grep -qx otherfile b.txt'\n          zsh -n dist/completions/_chronotary\n          groff -man -Tutf8 -ww -z dist/man/chronotary.1\n          mandoc -Tlint -Wwarning dist/man/chronotary.1\n          MANWIDTH=80 man -l dist/man/chronotary-eq.1\n  dist-pwsh:\n    runs-on: windows-latest\n    steps:\n      - run: |\n          . dist/completions/_chronotary.ps1\n          TabExpansion2 -inputScript 'chronotary e' -cursorColumn 12\n  xtask:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo xtask dist --check\n      - run: cargo xtask supply-chain --verify\n";
    const SUPPLY_CHAIN_CI_JOBS: &str = r"  supply-chain:
    runs-on: ubuntu-24.04
    permissions: { contents: read }
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - uses: taiki-e/install-action@b5eb9569a29786d1a546d194cfecdb4cb75a3814 # v2.90.14
        with:
          tool: 'cargo-deny@0.22.3,cargo-audit@0.23.0'
      - run: |
          cargo fetch --locked
          cargo deny --locked --format json check advisories 2> deny-advisories.jsonl || true
          cargo audit --deny warnings $(cargo xtask supply-chain --print-audit-ignores) --json > audit.json || true
          cargo xtask supply-chain --geiger geiger.json --deny-json deny-advisories.jsonl --audit-json audit.json --out supply-chain.json --verify
          cargo deny --locked check
      - name: geiger
        if: github.event_name == 'push' && github.ref == 'refs/heads/main'
        continue-on-error: true
        run: echo cargo geiger
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: supply-chain-json
          path: supply-chain.json
";
    const REPRO_A_CI_JOB: &str = r#"  repro-a:
    if: github.event_name == 'push' && github.ref == 'refs/heads/main'
    runs-on: ubuntu-24.04
    permissions: { contents: read }
    env:
      CHRONOTARY_COMMIT: '${{ github.sha }}'
      CARGO_INCREMENTAL: '0'
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - uses: dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master
        with:
          toolchain: '1.98.0'
          targets: x86_64-unknown-linux-musl
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
      - run: |
          sudo apt-get install -y musl-tools
          echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> "$GITHUB_ENV"
          mkdir -p repro-a
          rustc -Vv > repro-a/rustc.txt
          echo "$ImageVersion" > repro-a/image.txt
          cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli
          b="target/x86_64-unknown-linux-musl/release/chronotary"
          "$b" --version | grep -F "${GITHUB_SHA:0:12}"
          sha256sum "$b" | awk '{print $1"  chronotary"}' > repro-a/chronotary.sha256
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: repro-a
          path: repro-a
"#;
    const REPRO_B_CI_JOB: &str = r#"  repro-b:
    if: github.event_name == 'push' && github.ref == 'refs/heads/main'
    runs-on: ubuntu-24.04
    permissions: { contents: read }
    env:
      CHRONOTARY_COMMIT: '${{ github.sha }}'
      CARGO_INCREMENTAL: '0'
      CARGO_TARGET_DIR: '${{ runner.temp }}/t2'
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          path: elsewhere/x
      - uses: dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master
        with:
          toolchain: '1.98.0'
          targets: x86_64-unknown-linux-musl
      - run: |
          sudo apt-get install -y musl-tools
          echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> "$GITHUB_ENV"
          mkdir -p "$GITHUB_WORKSPACE/repro-b"
          rustc -Vv > "$GITHUB_WORKSPACE/repro-b/rustc.txt"
          echo "$ImageVersion" > "$GITHUB_WORKSPACE/repro-b/image.txt"
          cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli
          b="${CARGO_TARGET_DIR}/x86_64-unknown-linux-musl/release/chronotary"
          "$b" --version | grep -F "${GITHUB_SHA:0:12}"
          sha256sum "$b" | awk '{print $1"  chronotary"}' > "$GITHUB_WORKSPACE/repro-b/chronotary.sha256"
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: repro-b
          path: repro-b
"#;
    const REPRO_COMPARE_CI_JOB: &str = r"  repro-compare:
    if: github.event_name == 'push' && github.ref == 'refs/heads/main'
    needs: [repro-a, repro-b]
    runs-on: ubuntu-24.04
    permissions: { contents: read }
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: repro-a
          path: repro-a
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: repro-b
          path: repro-b
      - run: cargo xtask repro-compare repro-a repro-b
";

    fn one_step(uses: &str) -> String {
        format!(
            "name: ci\npermissions:\n  contents: read\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: {uses}\n{README_FIRST_SCREEN_JOB}{ACTION_E2E_JOB}{DIST_CI_JOBS}{SUPPLY_CHAIN_CI_JOBS}{REPRO_A_CI_JOB}{REPRO_B_CI_JOB}{REPRO_COMPARE_CI_JOB}"
        )
    }

    fn one_run(lines: &[&str]) -> String {
        let mut text = String::from(
            "name: ci\npermissions:\n  contents: read\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - name: smoke\n        run: |\n",
        );
        for line in lines {
            text.push_str("          ");
            text.push_str(line);
            text.push('\n');
        }
        text.push_str(README_FIRST_SCREEN_JOB);
        text.push_str(ACTION_E2E_JOB);
        text.push_str(DIST_CI_JOBS);
        text.push_str(SUPPLY_CHAIN_CI_JOBS);
        text.push_str(REPRO_A_CI_JOB);
        text.push_str(REPRO_B_CI_JOB);
        text.push_str(REPRO_COMPARE_CI_JOB);
        text
    }

    /// An unpinned action must fail the check, because a tag can move under a green build.
    #[test]
    fn t_20_018_unpinned_action_fails_the_workflow_check() {
        assert!(problems_for("ci.yml", &one_step(PINNED)).is_empty());
        let tag = problems_for("ci.yml", &one_step("actions/checkout@v7.0.1 # v7.0.1"));
        assert!(
            tag.iter()
                .any(|problem| problem.contains("40-hex commit SHA"))
        );
        let no_comment = problems_for(
            "ci.yml",
            &one_step("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"),
        );
        assert!(
            no_comment
                .iter()
                .any(|problem| problem.contains("lacks the tag comment"))
        );
    }

    /// The pages job must wait for every green job and deploy only from main or a version tag.
    #[test]
    fn t_20_019_pages_needs_gate_and_version_tags_are_enforced() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let missing_need = valid.replace(
            "needs: [test, lint, xtask, selftest, coverage, site, release]",
            "needs: [test, lint, selftest, coverage, site, release]",
        );
        let problems = problems_for("ci.yml", &missing_need);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("lacks `xtask`"))
        );
        let missing_gate = valid.replace(" && needs.lint.result == 'success'", "");
        let problems = problems_for("ci.yml", &missing_gate);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("if lacks `needs.lint.result == 'success'`"))
        );
        let no_tag = valid.replace("startsWith(github.ref, 'refs/tags/v')", "false");
        let problems = problems_for("ci.yml", &no_tag);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("version-tag condition"))
        );
        let dev = valid.replace(
            "github.ref == 'refs/heads/main'",
            "github.ref == 'refs/heads/dev'",
        );
        let problems = problems_for("ci.yml", &dev);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("unsupported ref"))
        );
    }

    /// OD-06.T10 (structural): the coverage job, the site dependency and the Pages gate are enforced.
    #[test]
    fn t_06_010_coverage_job_and_site_gate_are_enforced() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let no_gate = valid.replace("cargo xtask cov-gate --summary", "echo skipped");
        let problems = problems_for("ci.yml", &no_gate);
        assert!(
            problems.iter().any(|problem| problem
                .contains("coverage: must contain `cargo xtask cov-gate --summary`")),
            "{problems:?}"
        );
        let no_site_need = valid.replace("  site:\n    needs: [coverage]\n", "  site:\n");
        let problems = problems_for("ci.yml", &no_site_need);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("site: needs must include coverage")),
            "{problems:?}"
        );
        let no_pages_need = valid
            .replace(
                "needs: [test, lint, xtask, selftest, coverage, site, release]",
                "needs: [test, lint, xtask, selftest, site, release]",
            )
            .replace(" && needs.coverage.result == 'success'", "");
        let problems = problems_for("ci.yml", &no_pages_need);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("pages: needs gate lacks `coverage`")),
            "{problems:?}"
        );
        let no_upload = valid.replace(
            "name: coverage-site\n          path: out/coverage",
            "name: other\n          path: out/coverage",
        );
        let problems = problems_for("ci.yml", &no_upload);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("artifact coverage-site")),
            "{problems:?}"
        );
    }

    /// T-21-011: the first-screen job clones the pushed commit with an empty target and no cache.
    #[test]
    fn t_21_011_readme_first_screen_job_is_a_fresh_clone() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let no_check = valid.replace(
            "CARGO_TARGET_DIR=\"$target\" \"$RUNNER_TEMP/readme-xtask-target/debug/xtask\" readme-check --first-screen",
            "echo skip",
        );
        let problems = problems_for("ci.yml", &no_check);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("must run `readme-check --first-screen`")),
            "{problems:?}"
        );
        let no_clone = valid.replace(
            "git clone --no-hardlinks \"$GITHUB_WORKSPACE\" \"$RUNNER_TEMP/readme-clone\"",
            "echo skip",
        );
        let problems = problems_for("ci.yml", &no_clone);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("must clone the pushed commit")),
            "{problems:?}"
        );
        let no_target = valid.replace(
            "CARGO_TARGET_DIR=\"$target\" \"$RUNNER_TEMP/readme-xtask-target/debug/xtask\" readme-check --first-screen",
            "echo skip",
        );
        let problems = problems_for("ci.yml", &no_target);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("empty CARGO_TARGET_DIR")),
            "{problems:?}"
        );
    }

    /// A downloaded release archive must be checksum-verified before it is unpacked.
    #[test]
    fn t_20_020_extraction_requires_sha256sum_first() {
        let good = one_run(&[
            "gh release download v1.0.0",
            "sha256sum -c SHA256SUMS",
            "tar -xzf site-v1.0.0.tar.gz",
        ]);
        assert!(problems_for("ci.yml", &good).is_empty());
        let later_step = format!(
            "name: ci\npermissions:\n  contents: read\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          sha256sum -c SHA256SUMS\n      - run: |\n          tar -xzf site-v1.0.0.tar.gz\n{README_FIRST_SCREEN_JOB}{ACTION_E2E_JOB}{DIST_CI_JOBS}{SUPPLY_CHAIN_CI_JOBS}{REPRO_A_CI_JOB}{REPRO_B_CI_JOB}{REPRO_COMPARE_CI_JOB}"
        );
        assert!(problems_for("ci.yml", &later_step).is_empty());
        let bad = one_run(&[
            "gh release download v1.0.0",
            "tar -xzf site-v1.0.0.tar.gz",
            "sha256sum -c SHA256SUMS",
        ]);
        let problems = problems_for("ci.yml", &bad);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("before sha256sum -c"))
        );
    }

    /// The publish job must attest its assets with the three write permissions and nothing more.
    #[test]
    fn t_20_021_publish_job_attests_with_minimal_permissions() {
        let good = release_workflow(
            true,
            "contents: write, id-token: write, attestations: write",
        );
        assert!(
            problems_for("release.yml", &good).is_empty(),
            "{:?}",
            problems_for("release.yml", &good)
        );
        let no_attestation = release_workflow(
            false,
            "contents: write, id-token: write, attestations: write",
        );
        let problems = problems_for("release.yml", &no_attestation);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("attestation step"))
        );
        let wide = release_workflow(
            true,
            "contents: write, id-token: write, attestations: write, packages: write",
        );
        let problems = problems_for("release.yml", &wide);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("permissions must be exactly"))
        );
    }

    const PAGES_WORKFLOW: &str = "name: ci
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: echo test
  lint:
    runs-on: ubuntu-latest
    steps:
      - run: echo lint
  xtask:
    runs-on: ubuntu-latest
    steps:
      - run: cargo xtask dist --check
      - run: cargo xtask supply-chain --verify
  selftest:
    runs-on: ubuntu-latest
    steps:
      - run: echo selftest
  action-e2e:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - uses: ./
        with:
          path: examples/clean-repo
          version: v1.0.1
          upload-sarif: \"false\"
      - shell: bash
        run: |
          test -s chronotary.sarif
          grep -q 'files,' \"$GITHUB_STEP_SUMMARY\"
  readme-first-screen:
    if: github.event_name == 'push' && github.ref == 'refs/heads/main'
    runs-on: ubuntu-latest
    steps:
      - run: |
          git clone --no-hardlinks \"$GITHUB_WORKSPACE\" \"$RUNNER_TEMP/readme-clone\"
          git -C \"$RUNNER_TEMP/readme-clone\" checkout --detach \"$GITHUB_SHA\"
          target=\"$RUNNER_TEMP/readme-first-screen-target\"
          rm -rf \"$target\"
          mkdir -p \"$target\"
          CARGO_TARGET_DIR=\"$target\" \"$RUNNER_TEMP/readme-xtask-target/debug/xtask\" readme-check --first-screen
  dist-shells:
    runs-on: ubuntu-24.04
    steps:
      - run: |
          touch eq otherfile
          echo 'dist/completions/chronotary.bash COMPREPLY'
          echo 'dist/completions/chronotary.fish complete -C'
          echo '! grep -qx otherfile b.txt'
          zsh -n dist/completions/_chronotary
          groff -man -Tutf8 -ww -z dist/man/chronotary.1
          mandoc -Tlint -Wwarning dist/man/chronotary.1
          MANWIDTH=80 man -l dist/man/chronotary-eq.1
  dist-pwsh:
    runs-on: windows-latest
    steps:
      - run: |
          . .\\dist\\completions\\_chronotary.ps1
          TabExpansion2 -inputScript 'chronotary e' -cursorColumn 12
  coverage:
    runs-on: ubuntu-24.04
    steps:
      - uses: dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master
        with:
          toolchain: '1.98.0'
          components: llvm-tools-preview
      - uses: taiki-e/install-action@b5eb9569a29786d1a546d194cfecdb4cb75a3814 # v2.90.14
        with:
          tool: cargo-llvm-cov@0.9.3
      - run: |
          cargo llvm-cov clean --workspace
          cargo llvm-cov --workspace --locked --no-report
          cargo llvm-cov report --json --summary-only --output-path target/llvm-cov/summary.json
          cargo llvm-cov report --lcov --output-path target/llvm-cov/lcov.info
          cargo xtask cov-gate --summary target/llvm-cov/summary.json --lcov target/llvm-cov/lcov.info --out target/llvm-cov/coverage.json
          cargo xtask cov-site --lcov target/llvm-cov/lcov.info --json target/llvm-cov/coverage.json --out out/coverage
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: coverage-site
          path: out/coverage
          if-no-files-found: error
  site:
    needs: [coverage]
    runs-on: ubuntu-latest
    steps:
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: coverage-site
          path: out/site/coverage
      - uses: taiki-e/install-action@b5eb9569a29786d1a546d194cfecdb4cb75a3814 # v2.90.14
        with:
          tool: 'wasm-bindgen@0.2.130,mdbook@0.5.4'
      - run: cargo xtask book --out out/site/book --check && cargo xtask facts --site out/site && cargo xtask web-check out/site
  release:
    if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')
    needs: [test, lint, xtask, selftest, coverage, site]
    permissions: { contents: write, id-token: write, attestations: write }
    uses: ./.github/workflows/release.yml
  pages:
    if: >-
      ${{ !cancelled() && github.event_name == 'push'
          && (github.ref == 'refs/heads/main' || startsWith(github.ref, 'refs/tags/v'))
          && needs.test.result == 'success' && needs.lint.result == 'success'
          && needs.xtask.result == 'success' && needs.selftest.result == 'success'
          && needs.coverage.result == 'success' && needs.site.result == 'success'
          && (needs.release.result == 'success' || needs.release.result == 'skipped') }}
    needs: [test, lint, xtask, selftest, coverage, site, release]
    runs-on: ubuntu-latest
    steps:
      - run: echo deploy
  deploy-smoke:
    needs: [pages]
    if: ${{ !cancelled() && needs.pages.result == 'success' }}
    runs-on: ubuntu-latest
    env:
      CHRONOTARY_VERSION: \"${{ startsWith(github.ref, 'refs/tags/') && github.ref_name || '0.1.0' }}\"
    steps:
      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7.2.0
        with:
          node-version: '24'
      - run: cargo build --locked --release -p chronotary-cli
      - run: bash .github/scripts/deploy-smoke.sh
      - run: node .github/scripts/deploy-smoke-parity.mjs
";

    fn pages_workflow() -> &'static str {
        static EXTENDED: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            format!(
                "{PAGES_WORKFLOW}{SUPPLY_CHAIN_CI_JOBS}{REPRO_A_CI_JOB}{REPRO_B_CI_JOB}{REPRO_COMPARE_CI_JOB}"
            )
        });
        EXTENDED.as_str()
    }

    /// EC-REL-009: deploy-smoke must be gated on pages and run the real script.
    #[test]
    fn t_20_014_deploy_smoke_job_is_gated_on_pages_and_runs_the_script() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let no_script = valid.replace("bash .github/scripts/deploy-smoke.sh", "echo all good");
        let problems = problems_for("ci.yml", &no_script);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("deploy-smoke.sh"))
        );
        let missing_gate = valid.replace("needs: [pages]", "needs: [site]");
        let problems = problems_for("ci.yml", &missing_gate);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("needs must include pages"))
        );
        let no_facts = valid.replace(
            "cargo xtask facts --site out/site && cargo xtask web-check out/site",
            "echo site",
        );
        let problems = problems_for("ci.yml", &no_facts);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("xtask facts"))
        );
    }

    /// The deploy-smoke job must run the Node 24 parity check against a CLI built from the same commit.
    #[test]
    fn deploy_smoke_job_runs_node_parity_against_the_cli() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let no_parity = valid.replace("node .github/scripts/deploy-smoke-parity.mjs", "echo skip");
        let problems = problems_for("ci.yml", &no_parity);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("deploy-smoke-parity.mjs")),
            "{problems:?}"
        );
        let no_node = valid.replace(
            "      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7.2.0\n",
            "      - run: echo no node\n",
        );
        let problems = problems_for("ci.yml", &no_node);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("actions/setup-node")),
            "{problems:?}"
        );
        let old_node = valid.replace("node-version: '24'", "node-version: '20'");
        let problems = problems_for("ci.yml", &old_node);
        assert!(
            problems.iter().any(|problem| problem.contains("Node 24")),
            "{problems:?}"
        );
        let no_build = valid.replace(
            "cargo build --locked --release -p chronotary-cli",
            "echo no build",
        );
        let problems = problems_for("ci.yml", &no_build);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("build the CLI")),
            "{problems:?}"
        );
        let no_version = valid.replace(
            "      CHRONOTARY_VERSION: \"${{ startsWith(github.ref, 'refs/tags/') && github.ref_name || '0.1.0' }}\"\n",
            "",
        );
        let problems = problems_for("ci.yml", &no_version);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("CHRONOTARY_VERSION")),
            "{problems:?}"
        );
    }

    /// The composite Action must run end to end on Linux, Windows and macOS.
    #[test]
    fn action_e2e_job_covers_three_operating_systems() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        let two_os = valid.replace(
            "os: [ubuntu-latest, windows-latest, macos-latest]",
            "os: [ubuntu-latest, windows-latest]",
        );
        let problems = problems_for("ci.yml", &two_os);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("matrix lacks `macos-latest`")),
            "{problems:?}"
        );
        let not_local = valid.replace("      - uses: ./\n", "      - uses: ./missing\n");
        let problems = problems_for("ci.yml", &not_local);
        assert!(
            problems.iter().any(|problem| problem.contains("uses: ./")),
            "{problems:?}"
        );
        let main_only = valid.replace(
            "  action-e2e:\n    strategy:",
            "  action-e2e:\n    if: github.ref == 'refs/heads/main'\n    strategy:",
        );
        let problems = problems_for("ci.yml", &main_only);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("every push and pull request")),
            "{problems:?}"
        );
        let upload = valid.replace("          upload-sarif: \"false\"\n", "");
        let problems = problems_for("ci.yml", &upload);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("upload-sarif: false")),
            "{problems:?}"
        );
    }

    /// EC-REL-010, EC-REL-014: liveness stays read-only, six-hourly and tag-scoped.
    #[test]
    fn t_20_017_liveness_is_a_read_only_six_hourly_watch() {
        let valid = liveness_workflow();
        assert!(
            problems_for("liveness.yml", valid).is_empty(),
            "{:?}",
            problems_for("liveness.yml", valid)
        );
        let missing_job = valid.replace(
            "  binary:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo binary\n",
            "",
        );
        let problems = problems_for("liveness.yml", &missing_job);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("lacks the `binary` job"))
        );
        let writes = valid.replace("echo pages", "git push origin main");
        let problems = problems_for("liveness.yml", &writes);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("must not use `git push`"))
        );
        let wrong_cron = valid.replace("41 */6 * * *", "0 0 * * *");
        let problems = problems_for("liveness.yml", &wrong_cron);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("41 */6 * * *"))
        );
    }

    /// A rollback deploy must verify the release checksum and keep only pages write power.
    #[test]
    fn t_20_020_redeploy_verifies_the_release_before_deploying() {
        let valid = redeploy_workflow();
        assert!(
            problems_for("redeploy.yml", valid).is_empty(),
            "{:?}",
            problems_for("redeploy.yml", valid)
        );
        let no_checksum = valid.replace("sha256sum -c SHA256SUMS", "echo skip");
        let problems = problems_for("redeploy.yml", &no_checksum);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("SHA256SUMS"))
        );
        let wide = valid.replace(
            "permissions: { contents: read, pages: write, id-token: write }",
            "permissions: { contents: write, pages: write, id-token: write }",
        );
        let problems = problems_for("redeploy.yml", &wide);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("contents read, pages write"))
        );
    }

    fn liveness_workflow() -> &'static str {
        "name: liveness
on:
  schedule:
    - cron: '41 */6 * * *'
  workflow_dispatch:
    inputs:
      tag:
        required: false
        default: ''
permissions: { contents: read }
env:
  ATTESTED: 'true'
jobs:
  pages:
    runs-on: ubuntu-latest
    steps:
      - run: echo pages
  release:
    runs-on: ubuntu-latest
    steps:
      - run: echo release
  binary:
    runs-on: ubuntu-latest
    steps:
      - run: echo binary
"
    }

    fn redeploy_workflow() -> &'static str {
        "name: redeploy
on:
  workflow_dispatch:
    inputs:
      tag:
        required: true
permissions: { contents: read }
env:
  ATTESTED: 'true'
jobs:
  redeploy:
    runs-on: ubuntu-latest
    permissions: { contents: read, pages: write, id-token: write }
    steps:
      - run: |
          gh release download v1.0.0
          sha256sum -c SHA256SUMS
          tar -xzf site-v1.0.0.tar.gz
"
    }

    fn dist_install_workflow() -> &'static str {
        "name: dist-install
on:
  release:
    types: [published]
  workflow_dispatch:
    inputs:
      tag:
        required: true
permissions: { contents: read }
jobs:
  dist-install:
    strategy:
      matrix:
        include:
          - { os: macos-latest, manager: brew }
          - { os: windows-latest, manager: scoop }
          - { os: ubuntu-latest, manager: binstall }
    runs-on: ${{ matrix.os }}
    steps:
      - run: |
          gh release download SHA256SUMS
          sha256sum -c --ignore-missing SHA256SUMS
          shasum -a 256 -c check.SHA256SUMS
          echo 'sums copy differs from release $TAG'
          brew style chronotary.rb
          brew install local/chronotary/chronotary
          brew test local/chronotary/chronotary
          scoop install chronotary.json
          cargo binstall chronotary-cli --no-confirm
          chronotary --version
          chronotary selftest --checks 2000
"
    }

    /// T4/T5/T6 guard: the CI dist jobs run real shell, man and PowerShell checks.
    /// EC-REL-035
    #[test]
    fn t_20_037_ci_dist_jobs_run_shell_man_and_powershell_checks() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        for (from, to, needle) in [
            ("groff -man", "echo groff", "groff -man"),
            ("TabExpansion2", "echo", "TabExpansion2"),
            (
                "cargo xtask dist --check",
                "echo",
                "cargo xtask dist --check",
            ),
            ("touch eq otherfile", "echo", "touch eq otherfile"),
        ] {
            let problems = problems_for("ci.yml", &valid.replace(from, to));
            assert!(
                problems.iter().any(|problem| problem.contains(needle)),
                "removing {from:?} did not fail with {needle:?}: {problems:?}"
            );
        }
    }

    /// The release archives and the tag-time manifests are wired in release.yml.
    #[test]
    fn t_20_038_release_archives_and_manifests_are_wired() {
        let valid = release_workflow(
            true,
            "contents: write, id-token: write, attestations: write",
        );
        assert!(
            problems_for("release.yml", &valid).is_empty(),
            "{:?}",
            problems_for("release.yml", &valid)
        );
        for (from, to, needle) in [
            ("gtar --sort=name", "tar --sort=name", "gtar --sort=name"),
            (
                "dist-out/chronotary.json",
                "dist-out/other.json",
                "dist-out/chronotary.json",
            ),
            (
                "subject-path: 'dist-out/*'",
                "subject-path: 'other/*'",
                "dist-out manifests",
            ),
        ] {
            let problems = problems_for("release.yml", &valid.replace(from, to));
            assert!(
                problems.iter().any(|problem| problem.contains(needle)),
                "removing {from:?} did not fail with {needle:?}: {problems:?}"
            );
        }
    }

    /// E11: dist-install checks the committed sums copy, the assets and the trigger.
    /// EC-REL-034
    #[test]
    fn t_20_039_dist_install_workflow_verifies_before_installing() {
        let valid = dist_install_workflow();
        assert!(
            problems_for("dist-install.yml", valid).is_empty(),
            "{:?}",
            problems_for("dist-install.yml", valid)
        );
        for (from, to, needle) in [
            (
                "sums copy differs from release",
                "echo skip",
                "sums copy differs from release",
            ),
            (
                "sha256sum -c --ignore-missing",
                "echo skip",
                "sha256sum -c --ignore-missing",
            ),
            (
                "types: [published]",
                "types: [edited]",
                "types: [published]",
            ),
        ] {
            let problems = problems_for("dist-install.yml", &valid.replace(from, to));
            assert!(
                problems.iter().any(|problem| problem.contains(needle)),
                "removing {from:?} did not fail with {needle:?}: {problems:?}"
            );
        }
    }

    /// EC-REL-039: the supply-chain and repro jobs keep their pins, permissions and recipe.
    #[test]
    fn t_20_051_ci_supply_chain_and_repro_jobs_are_guarded() {
        let valid = pages_workflow();
        assert!(
            problems_for("ci.yml", valid).is_empty(),
            "{:?}",
            problems_for("ci.yml", valid)
        );
        for (from, to, needle) in [
            (
                "cargo deny --locked check",
                "echo skip",
                "cargo deny --locked check",
            ),
            (
                "cargo xtask repro-compare repro-a repro-b",
                "echo skip",
                "cargo xtask repro-compare",
            ),
            ("path: elsewhere/x", "path: elsewhere/y", "elsewhere/x"),
            (
                "    needs: [test, lint, xtask, selftest, coverage, site, release]",
                "    needs: [test, lint, xtask, selftest, coverage, site, release, supply-chain]",
                "needs must not include `supply-chain`",
            ),
        ] {
            let problems = problems_for("ci.yml", &valid.replace(from, to));
            assert!(
                problems.iter().any(|problem| problem.contains(needle)),
                "removing {from:?} did not fail with {needle:?}: {problems:?}"
            );
        }
        let no_cache = valid.replace(
            "      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n      - run: |\n          sudo apt-get install -y musl-tools",
            "      - run: |\n          sudo apt-get install -y musl-tools",
        );
        let problems = problems_for("ci.yml", &no_cache);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("repro-a: must use rust-cache")),
            "{problems:?}"
        );
    }

    /// EC-REL-051: the release repro-check and the SBOM publish order are guarded.
    #[test]
    fn t_20_052_release_repro_check_and_sbom_are_guarded() {
        let valid = release_workflow(
            true,
            "contents: write, id-token: write, attestations: write",
        );
        assert!(
            problems_for("release.yml", &valid).is_empty(),
            "{:?}",
            problems_for("release.yml", &valid)
        );
        for (from, to, needle) in [
            ("path: elsewhere/x", "path: elsewhere/y", "elsewhere/x"),
            (
                "  publish:\n    needs: [build]",
                "  publish:\n    needs: [build, repro-check]",
                "repro-check must not be in publish's needs",
            ),
            (
                "cargo xtask sbom-check",
                "echo skip",
                "cargo xtask sbom-check",
            ),
            (
                "--spec-version 1.5",
                "--spec-version 1.3",
                "--spec-version 1.5",
            ),
            (
                "sudo apt-get install -y musl-tools",
                "echo skip",
                "musl-tools",
            ),
        ] {
            let problems = problems_for("release.yml", &valid.replace(from, to));
            assert!(
                problems.iter().any(|problem| problem.contains(needle)),
                "removing {from:?} did not fail with {needle:?}: {problems:?}"
            );
        }
    }

    /// OD-02: CI must recompute corpus stats before docs-check and never collect.
    #[test]
    fn t_od02_ci_recomputes_corpus_stats_before_docs_check_and_never_collects() {
        let good = "jobs:\n  xtask:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo xtask corpus stats --now 2026-12-18T18:00:00Z\n      - run: cargo xtask docs-check --verify\n";
        assert!(
            !problems_for("ci.yml", good)
                .iter()
                .any(|problem| problem.contains("corpus")),
            "{:?}",
            problems_for("ci.yml", good)
        );
        let missing = good.replace(
            "      - run: cargo xtask corpus stats --now 2026-12-18T18:00:00Z\n",
            "",
        );
        assert!(
            problems_for("ci.yml", &missing)
                .iter()
                .any(|problem| problem.contains("corpus stats")),
            "{:?}",
            problems_for("ci.yml", &missing)
        );
        let collect = format!("{good}      - run: cargo xtask corpus collect --kind all\n");
        assert!(
            problems_for("ci.yml", &collect)
                .iter()
                .any(|problem| problem.contains("never run `cargo xtask corpus collect`")),
            "{:?}",
            problems_for("ci.yml", &collect)
        );
    }

    fn release_workflow(attest: bool, permissions: &str) -> String {
        let step = if attest {
            "      - uses: actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8 # v4.2.2\n      - uses: actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8 # v4.2.2\n        with:\n          subject-path: 'dist-out/*'\n"
        } else {
            ""
        };
        format!(
            "name: release\npermissions: {{ contents: read }}\njobs:\n  build:\n    strategy:\n      matrix:\n        include:\n          - {{ os: windows-latest, target: x86_64-pc-windows-msvc }}\n          - {{ os: ubuntu-24.04, target: x86_64-unknown-linux-musl, toolchain: '1.98.0' }}\n          - {{ os: macos-latest, target: aarch64-apple-darwin }}\n          - {{ os: macos-latest, target: x86_64-apple-darwin }}\n    runs-on: ubuntu-latest\n    env:\n      CHRONOTARY_COMMIT: 'github.sha'\n      CARGO_INCREMENTAL: '0'\n    steps:\n      - run: |\n          sudo apt-get install -y musl-tools\n          echo \"SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)\" >> \"$GITHUB_ENV\"\n          cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli\n          cp -R dist/completions dist/man stage/\n          tar --sort=name -cf - chronotary\n          gtar --sort=name -cf - chronotary\n          Compress-Archive -Path stage -DestinationPath out.zip\n  repro-check:\n    needs: [build]\n    runs-on: ubuntu-24.04\n    permissions: {{ contents: read }}\n    env:\n      CHRONOTARY_COMMIT: 'github.sha'\n      CARGO_INCREMENTAL: '0'\n      CARGO_TARGET_DIR: 'runner.temp/t3'\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          path: elsewhere/x\n      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2\n        with:\n          name: bin-x86_64-unknown-linux-musl\n          path: tag-bin\n      - run: |\n          sha256sum -c chronotary-x86_64-unknown-linux-musl.tar.gz.sha256\n          tar -xzf chronotary-x86_64-unknown-linux-musl.tar.gz\n          rustc -Vv > rustc.txt\n          echo image > image.txt\n          cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli\n          cargo xtask repro-compare repro-tag repro-cold\n  publish:\n    needs: [build]\n    runs-on: ubuntu-latest\n    permissions: {{ {permissions} }}\n    steps:\n      - uses: taiki-e/install-action@b5eb9569a29786d1a546d194cfecdb4cb75a3814 # v2.90.14\n        with:\n          tool: cargo-cyclonedx@0.5.10\n      - run: |\n          cargo cyclonedx --manifest-path crates/chronotary-cli/Cargo.toml --format json --spec-version 1.5 --target x86_64-unknown-linux-musl --override-filename chronotary-sbom\n          cp crates/chronotary-cli/chronotary-sbom.json \"dist/chronotary-$TAG.cdx.json\"\n          cargo xtask sbom-check \"dist/chronotary-$TAG.cdx.json\"\n          rm -f dist/*.sha256\n          sha256sum chronotary-* > SHA256SUMS\n          cargo xtask dist --release \"$TAG\" --sums dist/SHA256SUMS --out dist-out\n      - run: echo dist-out/chronotary.json dist-out/chronotary.rb\n{step}"
        )
    }
}
