//! `cargo xtask release-notes <tag>`: deterministic Markdown from conventional commits.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str =
    "usage: cargo xtask release-notes <tag> [--sums FILE] [--output FILE] [--require-tag]";
const CONVENTIONAL_TYPES: [&str; 9] = [
    "feat", "fix", "docs", "test", "ci", "build", "refactor", "perf", "chore",
];
const HEADINGS: [&str; 10] = [
    "Features",
    "Fixes",
    "Tests",
    "Docs",
    "Performance",
    "Refactoring",
    "Build",
    "CI",
    "Chores",
    "Other",
];

/// Parsed command-line options.
#[derive(Debug)]
struct Options {
    tag: String,
    sums: Option<PathBuf>,
    output: Option<PathBuf>,
    require_tag: bool,
}

/// One commit subject in the release range.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Commit {
    hash: String,
    subject: String,
}

/// One release asset and its SHA-256 from `SHA256SUMS`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asset {
    name: String,
    sha256: String,
}

/// Everything the Markdown renderer needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReleaseNotes {
    tag: String,
    tzdata: String,
    commit: String,
    run_url: Option<String>,
    repo: Option<String>,
    attested: bool,
    commits: Vec<Commit>,
    assets: Vec<Asset>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut tag = None;
    let mut sums = None;
    let mut output = None;
    let mut require_tag = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--sums" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --sums\n{USAGE}"));
                };
                sums = Some(PathBuf::from(value));
                index += 2;
            }
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --output\n{USAGE}"));
                };
                output = Some(PathBuf::from(value));
                index += 2;
            }
            "--require-tag" => {
                require_tag = true;
                index += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown argument `{other}`\n{USAGE}"));
            }
            other => {
                if tag.is_some() {
                    return Err(format!("unexpected extra argument `{other}`\n{USAGE}"));
                }
                tag = Some(other.to_string());
                index += 1;
            }
        }
    }
    let Some(tag) = tag else {
        return Err(USAGE.to_string());
    };
    if tag.trim().is_empty() {
        return Err(USAGE.to_string());
    }
    Ok(Options {
        tag,
        sums,
        output,
        require_tag,
    })
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn git_text(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn git_required(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("run git {}: {error}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| format!("git {} output is not UTF-8: {error}", args.join(" ")))
}

fn resolve_endpoint(root: &Path, tag: &str, require_tag: bool) -> Result<String, String> {
    let spec = format!("refs/tags/{tag}^{{commit}}");
    if let Some(commit) = git_text(root, &["rev-parse", "--verify", "--quiet", &spec]) {
        let commit = commit.trim().to_string();
        if !commit.is_empty() {
            return Ok(commit);
        }
    }
    if require_tag {
        return Err(format!(
            "tag `{tag}` does not exist (create it or omit --require-tag)"
        ));
    }
    let head = git_text(root, &["rev-parse", "--verify", "HEAD^{commit}"])
        .ok_or_else(|| "HEAD has no commit; cannot build release notes".to_string())?;
    let head = head.trim().to_string();
    if head.is_empty() {
        return Err("HEAD has no commit; cannot build release notes".to_string());
    }
    Ok(head)
}

fn previous_tag(root: &Path, tag: &str, endpoint: &str) -> Option<String> {
    let output = Command::new("git")
        .args([
            "describe",
            "--tags",
            "--abbrev=0",
            "--exclude",
            tag,
            endpoint,
        ])
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn collect_commits(
    root: &Path,
    endpoint: &str,
    previous: Option<&str>,
) -> Result<Vec<Commit>, String> {
    let range = previous.map_or_else(
        || endpoint.to_string(),
        |previous| format!("{previous}..{endpoint}"),
    );
    let text = git_required(
        root,
        &["log", "--reverse", "--format=%H%x09%s", range.as_str()],
    )?;
    let mut commits = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((hash, subject)) = line.split_once('\t') else {
            return Err(format!("malformed git log line: {line}"));
        };
        commits.push(Commit {
            hash: hash.to_string(),
            subject: subject.to_string(),
        });
    }
    Ok(commits)
}

fn resolve_sums(root: &Path, explicit: Option<&Path>) -> Result<Option<PathBuf>, String> {
    if let Some(path) = explicit {
        let candidate = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        if !candidate.is_file() {
            return Err(format!(
                "SHA256SUMS file `{}` does not exist",
                path.display()
            ));
        }
        return Ok(Some(candidate));
    }
    for relative in ["dist/SHA256SUMS", "SHA256SUMS", "out/SHA256SUMS"] {
        let candidate = root.join(relative);
        if candidate.is_file() {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

fn parse_sums(text: &str) -> Result<Vec<Asset>, String> {
    let mut assets: BTreeMap<String, String> = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash, rest)) = line.split_once(|ch: char| ch.is_whitespace()) else {
            return Err(format!(
                "SHA256SUMS line {} is malformed: {line}",
                index + 1
            ));
        };
        let rest = rest.trim_start();
        let name = rest.strip_prefix('*').unwrap_or(rest).trim();
        if name.is_empty() || hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(format!(
                "SHA256SUMS line {} is malformed: {line}",
                index + 1
            ));
        }
        if assets
            .insert(name.to_string(), hash.to_ascii_lowercase())
            .is_some()
        {
            return Err(format!("SHA256SUMS lists `{name}` twice"));
        }
    }
    Ok(assets
        .into_iter()
        .map(|(name, sha256)| Asset { name, sha256 })
        .collect())
}

fn load_assets(path: &Path) -> Result<Vec<Asset>, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_sums(&text)
}

fn run_url() -> Option<String> {
    if let Ok(url) = std::env::var("CHRONOTARY_RUN_URL")
        && !url.trim().is_empty()
    {
        return Some(url.trim().to_string());
    }
    let server = std::env::var("GITHUB_SERVER_URL").ok()?;
    let repo = std::env::var("GITHUB_REPOSITORY").ok()?;
    let run = std::env::var("GITHUB_RUN_ID").ok()?;
    if server.trim().is_empty() || repo.trim().is_empty() || run.trim().is_empty() {
        return None;
    }
    Some(format!("{server}/{repo}/actions/runs/{run}"))
}

fn repository(root: &Path) -> Option<String> {
    if let Some(repo) = repository_from_cargo(root) {
        return Some(repo);
    }
    std::env::var("GITHUB_REPOSITORY")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn repository_from_cargo(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    let url = value
        .get("workspace")?
        .get("package")?
        .get("repository")?
        .as_str()?;
    let repo = url
        .strip_prefix("https://github.com/")?
        .trim_end_matches(".git");
    if repo.is_empty() {
        None
    } else {
        Some(repo.to_string())
    }
}

fn attestation_shipped(root: &Path) -> bool {
    let Ok(text) = fs::read_to_string(root.join("tests/claims.toml")) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    value
        .get("claim")
        .and_then(toml::Value::as_array)
        .is_some_and(|claims| {
            claims.iter().any(|claim| {
                claim.get("id").and_then(toml::Value::as_str) == Some("C-35")
                    && claim.get("shipped").and_then(toml::Value::as_bool) == Some(true)
            })
        })
}

fn conventional_kind(subject: &str) -> Option<&str> {
    for kind in CONVENTIONAL_TYPES {
        let Some(rest) = subject.strip_prefix(kind) else {
            continue;
        };
        if rest.starts_with(": ") {
            return Some(kind);
        }
        if let Some(scoped) = rest.strip_prefix('(')
            && let Some((scope, _)) = scoped.split_once("): ")
            && !scope.is_empty()
        {
            return Some(kind);
        }
    }
    None
}

fn heading_for(subject: &str) -> &'static str {
    match conventional_kind(subject) {
        Some("feat") => "Features",
        Some("fix") => "Fixes",
        Some("test") => "Tests",
        Some("docs") => "Docs",
        Some("perf") => "Performance",
        Some("refactor") => "Refactoring",
        Some("build") => "Build",
        Some("ci") => "CI",
        Some("chore") => "Chores",
        Some(_) | None => "Other",
    }
}

fn build_notes(
    root: &Path,
    options: &Options,
    run_url: Option<String>,
) -> Result<ReleaseNotes, String> {
    let commit = resolve_endpoint(root, &options.tag, options.require_tag)?;
    let previous = previous_tag(root, &options.tag, &commit);
    let commits = collect_commits(root, &commit, previous.as_deref())?;
    let assets = match resolve_sums(root, options.sums.as_deref())? {
        Some(path) => load_assets(&path)?,
        None => Vec::new(),
    };
    Ok(ReleaseNotes {
        tag: options.tag.clone(),
        tzdata: chronotary_core::tzdata_version().to_string(),
        commit,
        run_url,
        repo: repository(root),
        attested: attestation_shipped(root),
        commits,
        assets,
    })
}

fn render(notes: &ReleaseNotes) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "## Chronotary {}", notes.tag);
    let _ = write!(out, "tzdata {} · built from {}", notes.tzdata, notes.commit);
    if let Some(url) = &notes.run_url {
        let _ = write!(out, " · CI run {url}");
    }
    out.push('\n');
    for heading in HEADINGS {
        let entries: Vec<&Commit> = notes
            .commits
            .iter()
            .filter(|commit| heading_for(&commit.subject) == heading)
            .collect();
        if entries.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n### {heading}");
        for commit in entries {
            let _ = writeln!(out, "- {}", commit.subject);
        }
    }
    if !notes.assets.is_empty() {
        out.push_str("\n### Assets\n");
        for asset in &notes.assets {
            let _ = writeln!(out, "- `{}` — `{}`", asset.name, asset.sha256);
        }
    }
    out.push_str("\n### Verify\nsha256sum -c SHA256SUMS\n");
    if notes.attested
        && let Some(repo) = &notes.repo
    {
        let _ = writeln!(
            out,
            "gh attestation verify chronotary-x86_64-unknown-linux-musl.tar.gz -R {repo}"
        );
    }
    out
}

/// Render the release notes for `<tag>` to stdout (or `--output FILE`).
pub fn run(args: &[String]) -> Result<ExitCode> {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    match build_notes(&root, &options, run_url()) {
        Ok(notes) => {
            let text = render(&notes);
            if let Some(output) = &options.output {
                let path = if output.is_absolute() {
                    output.clone()
                } else {
                    root.join(output)
                };
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)
                        .with_context(|| format!("create {}", parent.display()))?;
                }
                fs::write(&path, &text).with_context(|| format!("write {}", path.display()))?;
                println!("xtask release-notes: OK ({})", path.display());
            } else {
                print!("{text}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(message) => {
            eprintln!("xtask release-notes: FAILED: {message}");
            Ok(ExitCode::from(1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Asset, Options, USAGE, build_notes, parse_args, parse_sums, render, resolve_sums};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct TempRepo {
        path: PathBuf,
    }

    impl TempRepo {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "chronotary-release-notes-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            git(&path, &["init", "-q"]);
            git(&path, &["config", "user.name", "Chronotary Test"]);
            git(&path, &["config", "user.email", "test@example.invalid"]);
            git(&path, &["config", "commit.gpgsign", "false"]);
            git(&path, &["config", "tag.gpgsign", "false"]);
            Self { path }
        }

        fn commit(&self, subject: &str) -> String {
            git(
                &self.path,
                &["commit", "--allow-empty", "-q", "-m", subject],
            );
            git(&self.path, &["rev-parse", "HEAD"]).trim().to_string()
        }

        fn tag(&self, name: &str, rev: &str) {
            git(&self.path, &["tag", name, rev]);
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("git output is UTF-8")
    }

    fn options(tag: &str) -> Options {
        Options {
            tag: tag.to_string(),
            sums: None,
            output: None,
            require_tag: false,
        }
    }

    /// Before the target tag exists, notes use HEAD and commits since the previous tag.
    #[test]
    fn release_notes_before_the_tag_exists_use_head_and_previous_tag() {
        let repo = TempRepo::new("before-tag");
        let first = repo.commit("feat: first feature");
        repo.tag("v0.1.0", &first);
        repo.commit("fix: second fix");
        let head = repo.commit("docs: third docs");
        let notes = build_notes(
            &repo.path,
            &options("v0.2.0"),
            Some("https://ci.example/run/1".to_string()),
        )
        .expect("notes build");
        assert_eq!(notes.commit, head);
        let text = render(&notes);
        assert!(text.starts_with("## Chronotary v0.2.0\n"));
        assert!(text.contains("tzdata "));
        assert!(text.contains("built from "));
        assert!(text.contains("CI run https://ci.example/run/1"));
        assert!(text.contains("### Fixes\n- fix: second fix"));
        assert!(text.contains("### Docs\n- docs: third docs"));
        assert!(!text.contains("first feature"));
    }

    /// An existing target tag stops the range at that tag's commit, not at HEAD.
    #[test]
    fn release_notes_for_existing_tag_stop_at_the_tag_commit() {
        let repo = TempRepo::new("existing-tag");
        let first = repo.commit("feat: first feature");
        repo.tag("v0.1.0", &first);
        let second = repo.commit("fix: second fix");
        repo.tag("v0.2.0", &second);
        repo.commit("docs: later docs");
        let notes = build_notes(&repo.path, &options("v0.2.0"), None).expect("notes build");
        assert_eq!(notes.commit, second);
        let text = render(&notes);
        assert!(text.contains("fix: second fix"));
        assert!(!text.contains("first feature"));
        assert!(!text.contains("later docs"));
    }

    /// A missing tag is an error only when the caller asks for it explicitly.
    #[test]
    fn require_tag_rejects_a_missing_tag_clearly() {
        let repo = TempRepo::new("require-tag");
        repo.commit("feat: one");
        let mut strict = options("v9.9.9");
        strict.require_tag = true;
        let error = build_notes(&repo.path, &strict, None).expect_err("missing tag must fail");
        assert!(error.contains("does not exist"), "{error}");
        assert!(error.contains("v9.9.9"), "{error}");
    }

    /// A missing positional tag is a usage error, not a release note.
    #[test]
    fn missing_tag_argument_is_usage() {
        assert_eq!(parse_args(&[]).unwrap_err(), USAGE);
        let parsed = parse_args(&[
            "v1.0.0".to_string(),
            "--require-tag".to_string(),
            "--sums".to_string(),
            "dist/SHA256SUMS".to_string(),
        ])
        .expect("arguments parse");
        assert_eq!(parsed.tag, "v1.0.0");
        assert!(parsed.require_tag);
        assert!(parsed.sums.is_some());
        assert!(parse_args(&["--nope".to_string()]).is_err());
        assert!(parse_args(&["a".to_string(), "b".to_string()]).is_err());
    }

    /// Checksums from SHA256SUMS become an Assets section, sorted by asset name.
    #[test]
    fn release_notes_render_assets_and_checksums_when_present() {
        let repo = TempRepo::new("assets");
        repo.commit("feat: one");
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        repo.write(
            "dist/SHA256SUMS",
            &format!(
                "{second}  chronotary-x86_64-unknown-linux-musl.tar.gz\n{first}  chronotary-x86_64-pc-windows-msvc.zip\n"
            ),
        );
        repo.write(
            "Cargo.toml",
            "[workspace.package]\nrepository = \"https://github.com/example/chronotary\"\n",
        );
        repo.write(
            "tests/claims.toml",
            "[[claim]]\nid = \"C-35\"\nshipped = true\n",
        );
        let notes = build_notes(&repo.path, &options("v1.0.0"), None).expect("notes build");
        assert_eq!(notes.assets.len(), 2);
        assert_eq!(
            notes.assets[0].name,
            "chronotary-x86_64-pc-windows-msvc.zip"
        );
        let text = render(&notes);
        assert!(text.contains("### Assets"));
        assert!(text.contains(&format!(
            "- `chronotary-x86_64-pc-windows-msvc.zip` — `{first}`"
        )));
        assert!(text.contains("sha256sum -c SHA256SUMS"));
        assert!(text.contains(
            "gh attestation verify chronotary-x86_64-unknown-linux-musl.tar.gz -R example/chronotary"
        ));
    }

    /// Without checksums and without an attestation the optional sections are omitted.
    #[test]
    fn release_notes_omit_assets_when_unavailable() {
        let repo = TempRepo::new("no-assets");
        repo.commit("feat: one");
        let notes = build_notes(&repo.path, &options("v1.0.0"), None).expect("notes build");
        let text = render(&notes);
        assert!(!text.contains("### Assets"));
        assert!(!text.contains("gh attestation verify"));
        assert!(text.contains("### Verify\nsha256sum -c SHA256SUMS"));
    }

    /// Every conventional type is grouped and non-conventional subjects go to Other.
    #[test]
    fn release_notes_group_conventional_and_other_subjects() {
        let repo = TempRepo::new("groups");
        for subject in [
            "feat(core): scoped feature",
            "fix: a fix",
            "test: a test",
            "docs: a doc",
            "perf: faster",
            "refactor: cleaner",
            "build: build change",
            "ci: ci change",
            "chore: chore change",
            "merge: P-999 synthetic merge",
        ] {
            repo.commit(subject);
        }
        let notes = build_notes(&repo.path, &options("v1.0.0"), None).expect("notes build");
        let text = render(&notes);
        assert!(text.contains("### Features\n- feat(core): scoped feature"));
        assert!(text.contains("### Fixes\n- fix: a fix"));
        assert!(text.contains("### Tests\n- test: a test"));
        assert!(text.contains("### Docs\n- docs: a doc"));
        assert!(text.contains("### Performance\n- perf: faster"));
        assert!(text.contains("### Refactoring\n- refactor: cleaner"));
        assert!(text.contains("### Build\n- build: build change"));
        assert!(text.contains("### CI\n- ci: ci change"));
        assert!(text.contains("### Chores\n- chore: chore change"));
        assert!(text.contains("### Other\n- merge: P-999 synthetic merge"));
    }

    /// Rendering the same repository state twice gives byte-identical Markdown.
    #[test]
    fn release_notes_are_deterministic() {
        let repo = TempRepo::new("deterministic");
        repo.commit("feat: one");
        repo.commit("fix: two");
        let first = build_notes(&repo.path, &options("v1.0.0"), None).expect("notes build");
        let second = build_notes(&repo.path, &options("v1.0.0"), None).expect("notes build");
        assert_eq!(render(&first), render(&second));
    }

    /// Without any previous tag every commit reachable from HEAD is included.
    #[test]
    fn release_notes_without_previous_tag_include_all_commits() {
        let repo = TempRepo::new("no-tag");
        repo.commit("feat: one");
        repo.commit("fix: two");
        let notes = build_notes(&repo.path, &options("v0.1.0"), None).expect("notes build");
        assert_eq!(notes.commits.len(), 2);
        assert!(notes.commits[0].hash.len() >= 40);
    }

    /// SHA256SUMS parsing accepts both separators and rejects malformed lines.
    #[test]
    fn sha256sums_parsing_validates_lines() {
        let hash = "0123456789abcdef".repeat(4);
        let assets = parse_sums(&format!("{hash}  a.zip\n{hash} *b.tar.gz\n# comment\n\n"))
            .expect("sums parse");
        assert_eq!(
            assets,
            vec![
                Asset {
                    name: "a.zip".to_string(),
                    sha256: hash.clone(),
                },
                Asset {
                    name: "b.tar.gz".to_string(),
                    sha256: hash.clone(),
                },
            ]
        );
        assert!(parse_sums("not-a-hash  a.zip\n").is_err());
        assert!(parse_sums(&format!("{hash}  a.zip\n{hash}  a.zip\n")).is_err());
        let root = Path::new(".");
        assert!(resolve_sums(root, Some(Path::new("missing/SHA256SUMS"))).is_err());
    }
}
