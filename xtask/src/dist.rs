//! `cargo xtask dist`: generate shell completions, man pages and release manifests.

use anyhow::{Context, Result, anyhow, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask dist [--check] [--release TAG --sums FILE --out DIR]";
const COMPLETIONS: [(&str, &str); 4] = [
    ("bash", "chronotary.bash"),
    ("zsh", "_chronotary"),
    ("fish", "chronotary.fish"),
    ("powershell", "_chronotary.ps1"),
];
const MAC_ARM: &str = "chronotary-aarch64-apple-darwin.tar.gz";
const MAC_INTEL: &str = "chronotary-x86_64-apple-darwin.tar.gz";
const WINDOWS: &str = "chronotary-x86_64-pc-windows-msvc.zip";
const LINUX: &str = "chronotary-x86_64-unknown-linux-musl.tar.gz";

/// The committed release description read from `dist/release.toml`.
#[derive(Debug, Clone)]
struct ReleaseConfig {
    tag: String,
    archive_layout: u32,
    sums: String,
}

/// The package fields the two manifests need.
#[derive(Debug, Clone)]
pub(crate) struct PackageMeta {
    pub(crate) description: String,
    pub(crate) homepage: String,
    pub(crate) license: String,
}

/// The parsed command line of `xtask dist`.
#[derive(Debug, Default)]
struct Options {
    check: bool,
    release: Option<String>,
    sums: Option<PathBuf>,
    out: Option<PathBuf>,
}

fn parse_options(args: &[String]) -> std::result::Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        let value = |offset: usize| -> std::result::Result<String, String> {
            args.get(index + offset)
                .cloned()
                .ok_or_else(|| format!("missing value for `{}`\n{USAGE}", args[index]))
        };
        match args[index].as_str() {
            "--check" => {
                options.check = true;
                index += 1;
            }
            "--release" => {
                options.release = Some(value(1)?);
                index += 2;
            }
            "--sums" => {
                options.sums = Some(PathBuf::from(value(1)?));
                index += 2;
            }
            "--out" => {
                options.out = Some(PathBuf::from(value(1)?));
                index += 2;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    let release = options.release.is_some();
    if release && (options.sums.is_none() || options.out.is_none()) {
        return Err(format!(
            "--release needs both --sums FILE and --out DIR\n{USAGE}"
        ));
    }
    if !release && (options.sums.is_some() || options.out.is_some()) {
        return Err(format!(
            "--sums and --out are used only with --release\n{USAGE}"
        ));
    }
    if release && options.check {
        return Err(format!(
            "--check cannot be combined with --release\n{USAGE}"
        ));
    }
    Ok(options)
}

fn target_dir() -> Result<PathBuf> {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                Ok(path)
            } else {
                Ok(std::env::current_dir()
                    .context("read the current directory")?
                    .join(path))
            }
        }
        None => Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .context("find the workspace root")?
            .join("target")),
    }
}

fn binary_path() -> Result<PathBuf> {
    Ok(target_dir()?
        .join("debug")
        .join(format!("chronotary{}", std::env::consts::EXE_SUFFIX)))
}

fn build_cli(root: &Path) -> Result<()> {
    let status = Command::new("cargo")
        .args(["build", "--locked", "-p", "chronotary-cli"])
        .current_dir(root)
        .status()
        .context("run cargo build -p chronotary-cli")?;
    if !status.success() {
        bail!("cargo build -p chronotary-cli failed with {status}");
    }
    Ok(())
}

fn run_binary(root: &Path, binary: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new(binary)
        .args(args)
        .current_dir(root)
        .output()
        .with_context(|| format!("run {}", binary.display()))?;
    if !output.status.success() {
        bail!(
            "`chronotary {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(output.stdout)
}

fn subcommands_from_help(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_section = false;
    for line in help.lines() {
        let trimmed = line.trim();
        if trimmed == "Commands:" || trimmed == "Setup:" {
            in_section = true;
            continue;
        }
        if !in_section {
            continue;
        }
        if trimmed.is_empty() || !line.starts_with("  ") {
            in_section = false;
            continue;
        }
        let Some(name) = trimmed.split_whitespace().next() else {
            continue;
        };
        if name != "help"
            && name
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
            && !names.iter().any(|seen| seen == name)
        {
            names.push(name.to_string());
        }
    }
    names
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("write {}", path.display()))
}

/// Generate completions and man pages from the built binary into `out`.
fn generate_shell_outputs(root: &Path, binary: &Path, out: &Path) -> Result<()> {
    for (shell, file) in COMPLETIONS {
        let bytes = run_binary(root, binary, &["completions", shell])?;
        write_file(&out.join("completions").join(file), &bytes)?;
    }
    let top = run_binary(root, binary, &["man"])?;
    write_file(&out.join("man").join("chronotary.1"), &sanitize_man(&top))?;
    let help = run_binary(root, binary, &["--help"])?;
    let help = String::from_utf8(help).context("the help output must be UTF-8")?;
    for sub in subcommands_from_help(&help) {
        let page = run_binary(root, binary, &["man", &sub])?;
        write_file(
            &out.join("man").join(format!("chronotary-{sub}.1")),
            &sanitize_man(&page),
        )?;
    }
    Ok(())
}

fn sanitize_man(bytes: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(bytes)
        .replace(".br\n\n.br\n", "\n")
        .into_bytes()
}

fn load_release(root: &Path) -> Result<ReleaseConfig> {
    let path = root.join("dist/release.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let value: toml::Value = toml::from_str(&text).context("parse dist/release.toml")?;
    let table = value
        .as_table()
        .context("dist/release.toml must be a table")?;
    let tag = table
        .get("tag")
        .and_then(toml::Value::as_str)
        .context("dist/release.toml needs `tag`")?
        .to_string();
    let layout = table
        .get("archive_layout")
        .and_then(toml::Value::as_integer)
        .context("dist/release.toml needs `archive_layout`")?;
    if layout != 1 && layout != 2 {
        bail!("dist/release.toml archive_layout must be 1 or 2, got {layout}");
    }
    let sums = table
        .get("sums")
        .and_then(toml::Value::as_str)
        .context("dist/release.toml needs `sums`")?
        .to_string();
    Ok(ReleaseConfig {
        tag,
        archive_layout: u32::try_from(layout).unwrap_or(2),
        sums,
    })
}

fn load_package_meta(root: &Path) -> Result<PackageMeta> {
    let path = root.join("crates/chronotary-cli/Cargo.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let value: toml::Value = toml::from_str(&text).context("parse chronotary-cli Cargo.toml")?;
    let package = value
        .get("package")
        .and_then(toml::Value::as_table)
        .context("chronotary-cli Cargo.toml needs [package]")?;
    let workspace_text = std::fs::read_to_string(root.join("Cargo.toml"))
        .context("read the workspace Cargo.toml")?;
    let workspace: toml::Value =
        toml::from_str(&workspace_text).context("parse the workspace Cargo.toml")?;
    let workspace_package = workspace
        .get("workspace")
        .and_then(|workspace| workspace.get("package"))
        .and_then(toml::Value::as_table)
        .context("the workspace Cargo.toml needs [workspace.package]")?;
    let field = |name: &str| -> Result<String> {
        if let Some(value) = package.get(name).and_then(toml::Value::as_str) {
            return Ok(value.to_string());
        }
        workspace_package
            .get(name)
            .and_then(toml::Value::as_str)
            .map(str::to_string)
            .with_context(|| format!("chronotary-cli or the workspace package needs `{name}`"))
    };
    let description = field("description")?;
    let homepage = field("homepage")?;
    let license = field("license")?;
    let _ = field("repository")?;
    Ok(PackageMeta {
        description,
        homepage,
        license,
    })
}

/// Expand the binstall `pkg-url` for one target; `tgz` is `.tar.gz` and `zip` is `.zip`.
#[cfg(test)]
pub(crate) fn binstall_pkg_url(
    metadata: &toml::Value,
    version: &str,
    target: &str,
    repository: &str,
) -> std::result::Result<String, String> {
    let binstall = metadata
        .get("package")
        .and_then(|package| package.get("metadata"))
        .and_then(|metadata| metadata.get("binstall"))
        .ok_or_else(|| "Cargo.toml lacks [package.metadata.binstall]".to_string())?;
    let format = binstall
        .get("overrides")
        .and_then(|overrides| overrides.get(target))
        .and_then(|override_table| override_table.get("pkg-fmt"))
        .and_then(toml::Value::as_str)
        .or_else(|| binstall.get("pkg-fmt").and_then(toml::Value::as_str))
        .ok_or_else(|| "binstall metadata lacks pkg-fmt".to_string())?;
    let suffix = match format {
        "tgz" => ".tar.gz",
        "zip" => ".zip",
        other => return Err(format!("unsupported binstall pkg-fmt {other}")),
    };
    let url = binstall
        .get("pkg-url")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| "binstall metadata lacks pkg-url".to_string())?;
    Ok(url
        .replace("{ repo }", repository)
        .replace("{ version }", version)
        .replace("{ target }", target)
        .replace("{ archive-suffix }", suffix))
}

/// Parse `<64 hex>  <file>` lines from a SHA256SUMS document.
pub(crate) fn parse_sums(text: &str) -> std::result::Result<BTreeMap<String, String>, String> {
    let mut entries = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((hash, name)) = line.split_once("  ") else {
            return Err(format!(
                "SHA256SUMS line {}: expected `<64 hex>  <file>`",
                index + 1
            ));
        };
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!(
                "SHA256SUMS line {}: hash is not 64 hex digits",
                index + 1
            ));
        }
        if name.is_empty() {
            return Err(format!("SHA256SUMS line {}: empty file name", index + 1));
        }
        entries.insert(name.to_string(), hash.to_ascii_lowercase());
    }
    Ok(entries)
}

fn tag_version(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

fn license_json(license: &str) -> String {
    license
        .split(" OR ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("|")
}

pub(crate) fn scoop_manifest(
    tag: &str,
    meta: &PackageMeta,
    sums: &BTreeMap<String, String>,
) -> std::result::Result<String, String> {
    let hash = sums.get(WINDOWS).ok_or_else(|| {
        "no Windows asset in SHA256SUMS: cannot write the Scoop manifest".to_string()
    })?;
    let version = tag_version(tag);
    let base = meta.homepage.trim_end_matches('/');
    let url = format!("{base}/releases/download/{tag}/{WINDOWS}");
    let autoupdate = format!("{base}/releases/download/v$version/{WINDOWS}");
    Ok(format!(
        "{{\n  \"version\": {},\n  \"description\": {},\n  \"homepage\": {},\n  \"license\": {},\n  \"architecture\": {{ \"64bit\": {{\n      \"url\": {},\n      \"hash\": {} }} }},\n  \"bin\": \"chronotary.exe\",\n  \"checkver\": {{ \"github\": {} }},\n  \"autoupdate\": {{ \"architecture\": {{ \"64bit\": {{\n      \"url\": {} }} }},\n      \"hash\": {{ \"url\": \"$baseurl/SHA256SUMS\" }} }}\n}}\n",
        json_string(version),
        json_string(&meta.description),
        json_string(&meta.homepage),
        json_string(&license_json(&meta.license)),
        json_string(&url),
        json_string(hash),
        json_string(base),
        json_string(&autoupdate),
    ))
}

fn mac_block(method: &str, url: &str, hash: &str, indent: &str) -> String {
    format!(
        "{indent}on_{method} do\n{indent}  url \"{url}\"\n{indent}  sha256 \"{hash}\"\n{indent}end\n"
    )
}

fn linux_block(url: &str, hash: &str) -> String {
    format!(
        "  on_linux do\n    on_intel do\n      url \"{url}\"\n      sha256 \"{hash}\"\n    end\n  end\n"
    )
}

fn install_block(layout: u32) -> String {
    let mut lines = String::from("  def install\n    bin.install \"chronotary\"\n");
    if layout == 2 {
        lines.push_str("    man1.install Dir[\"man/*.1\"]\n");
        lines.push_str(
            "    bash_completion.install \"completions/chronotary.bash\" => \"chronotary\"\n",
        );
        lines.push_str("    zsh_completion.install \"completions/_chronotary\"\n");
        lines.push_str("    fish_completion.install \"completions/chronotary.fish\"\n");
    }
    lines.push_str("  end\n");
    lines
}

fn formula_test_block() -> String {
    String::from(
        "\n  test do\n    assert_match \"tzdata 2026f\", shell_output(\"#{bin}/chronotary --version\")\n    # shell_output asserts exit 0 by default: EQUAL exits 0, NOT EQUAL exits 1, so the substring match cannot pass on NOT EQUAL\n    out = shell_output(\"#{bin}/chronotary eq '0 9 * * 1-5' '0 9 * * MON-FRI' --now 2026-12-18T18:00:00Z\")\n    assert_match \"EQUAL\", out\n    refute_match \"NOT EQUAL\", out\n  end\nend\n",
    )
}

/// Render the Homebrew formula and return the notes printed to stderr.
pub(crate) fn homebrew_formula(
    tag: &str,
    layout: u32,
    meta: &PackageMeta,
    sums: &BTreeMap<String, String>,
) -> std::result::Result<(String, Vec<String>), String> {
    let version = tag_version(tag);
    let base = meta.homepage.trim_end_matches('/');
    let url = |asset: &str| format!("{base}/releases/download/{tag}/{asset}");
    let hash = |asset: &str| {
        sums.get(asset)
            .cloned()
            .ok_or_else(|| format!("no asset {asset} in SHA256SUMS"))
    };
    let mut notes = Vec::new();
    let mut out = String::from(
        "# Generated by `cargo xtask dist`; do not edit.\nclass Chronotary < Formula\n  desc \"Notary for cron schedules: proofs or counterexamples\"\n",
    );
    let _ = writeln!(out, "  homepage \"{}\"", meta.homepage);
    let _ = writeln!(out, "  version \"{version}\"");
    let licenses = meta
        .license
        .split(" OR ")
        .map(|part| format!("\"{}\"", part.trim()))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(out, "  license any_of: [{licenses}]\n");
    let mac_arm = sums.contains_key(MAC_ARM);
    let mac_intel = sums.contains_key(MAC_INTEL);
    if mac_arm || mac_intel {
        out.push_str("  on_macos do\n");
        if mac_arm {
            out.push_str(&mac_block("arm", &url(MAC_ARM), &hash(MAC_ARM)?, "    "));
        }
        if mac_intel {
            out.push_str(&mac_block(
                "intel",
                &url(MAC_INTEL),
                &hash(MAC_INTEL)?,
                "    ",
            ));
        }
        out.push_str("  end\n");
    } else {
        notes.push("note: macOS assets absent".to_string());
    }
    let linux_hash = sums.get(LINUX).ok_or_else(|| {
        "no Linux asset in SHA256SUMS: cannot write the Homebrew formula".to_string()
    })?;
    out.push_str(&linux_block(&url(LINUX), linux_hash));
    out.push('\n');
    out.push_str(&install_block(layout));
    out.push_str(&formula_test_block());
    Ok((out, notes))
}

fn write_manifests(
    out_dir: &Path,
    tag: &str,
    layout: u32,
    meta: &PackageMeta,
    sums: &BTreeMap<String, String>,
) -> Result<Vec<String>> {
    let scoop = scoop_manifest(tag, meta, sums).map_err(|message| anyhow!(message))?;
    let (formula, notes) =
        homebrew_formula(tag, layout, meta, sums).map_err(|message| anyhow!(message))?;
    write_file(&out_dir.join("chronotary.json"), scoop.as_bytes())?;
    write_file(&out_dir.join("chronotary.rb"), formula.as_bytes())?;
    Ok(notes)
}

fn read_sums(root: &Path, relative: &str) -> Result<BTreeMap<String, String>> {
    let path = root.join(relative);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    parse_sums(&text).map_err(|message| anyhow!("{}: {message}", path.display()))
}

fn generate_committed(root: &Path, binary: &Path, out: &Path) -> Result<Vec<String>> {
    let config = load_release(root)?;
    let meta = load_package_meta(root)?;
    let sums = read_sums(root, &config.sums)?;
    generate_shell_outputs(root, binary, out)?;
    let notes = write_manifests(out, &config.tag, config.archive_layout, &meta, &sums)?;
    for (file, directory) in [("chronotary.json", "scoop"), ("chronotary.rb", "homebrew")] {
        let target_dir = out.join(directory);
        std::fs::create_dir_all(&target_dir)
            .with_context(|| format!("create {}", target_dir.display()))?;
        std::fs::rename(out.join(file), target_dir.join(file))
            .with_context(|| format!("move generated {file} into {directory}/"))?;
    }
    Ok(notes)
}

fn expected_generated(out: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for directory in ["completions", "man"] {
        let path = out.join(directory);
        let mut names: Vec<PathBuf> = std::fs::read_dir(&path)
            .with_context(|| format!("read {}", path.display()))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        names.sort();
        for file in names {
            let name = file
                .file_name()
                .and_then(|name| name.to_str())
                .context("generated file name must be UTF-8")?;
            let bytes = std::fs::read(&file).with_context(|| format!("read {}", file.display()))?;
            files.insert(format!("dist/{directory}/{name}"), bytes);
        }
    }
    for (directory, name) in [("scoop", "chronotary.json"), ("homebrew", "chronotary.rb")] {
        let path = out.join(directory).join(name);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        files.insert(format!("dist/{directory}/{name}"), bytes);
    }
    Ok(files)
}

fn committed_generated_paths(root: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for directory in [
        "dist/completions",
        "dist/man",
        "dist/scoop",
        "dist/homebrew",
    ] {
        let Ok(entries) = std::fs::read_dir(root.join(directory)) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().is_file()
                && let Some(name) = entry.file_name().to_str()
            {
                files.insert(format!("{directory}/{name}"));
            }
        }
    }
    files
}

pub(crate) fn dist_diffs(root: &Path, generated: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let committed = committed_generated_paths(root);
    let mut names: BTreeSet<String> = generated.keys().cloned().collect();
    names.extend(committed);
    let mut diffs = Vec::new();
    for name in names {
        let new = generated.get(&name).map(Vec::as_slice).unwrap_or_default();
        let old = std::fs::read(root.join(&name)).unwrap_or_default();
        if old == new {
            continue;
        }
        let old_text = String::from_utf8_lossy(&old);
        let new_text = String::from_utf8_lossy(new);
        diffs.push(crate::docs_check::unified_diff(&name, &old_text, &new_text));
    }
    diffs
}

fn check_dist(root: &Path, generated: &BTreeMap<String, Vec<u8>>) -> ExitCode {
    let diffs = dist_diffs(root, generated);
    for diff in &diffs {
        print!("{diff}");
    }
    if diffs.is_empty() {
        println!("xtask dist: OK");
        ExitCode::SUCCESS
    } else {
        println!(
            "xtask dist: FAILED ({} generated files differ; run `cargo xtask dist`)",
            diffs.len()
        );
        ExitCode::from(1)
    }
}

fn copy_generated(source: &Path, destination: &Path) -> Result<()> {
    for directory in ["completions", "man"] {
        let target = destination.join(directory);
        if target.exists() {
            std::fs::remove_dir_all(&target)
                .with_context(|| format!("remove {}", target.display()))?;
        }
        std::fs::create_dir_all(&target).with_context(|| format!("create {}", target.display()))?;
        let entries = std::fs::read_dir(source.join(directory))
            .with_context(|| format!("read {}", source.join(directory).display()))?;
        for entry in entries {
            let entry = entry.context("read a generated completion or man page")?;
            let from = entry.path();
            let name = from.file_name().context("generated file name")?;
            std::fs::copy(&from, target.join(name))
                .with_context(|| format!("copy {}", from.display()))?;
        }
    }
    for directory in ["scoop", "homebrew"] {
        let target = destination.join(directory);
        std::fs::create_dir_all(&target).with_context(|| format!("create {}", target.display()))?;
        let entries = std::fs::read_dir(source.join(directory))
            .with_context(|| format!("read {}", source.join(directory).display()))?;
        for entry in entries {
            let entry = entry.context("read a generated manifest")?;
            let from = entry.path();
            let name = from.file_name().context("generated manifest name")?;
            std::fs::copy(&from, target.join(name))
                .with_context(|| format!("copy {}", from.display()))?;
        }
    }
    Ok(())
}

fn temp_dir() -> PathBuf {
    std::env::temp_dir().join(format!("chronotary-xtask-dist-{}", std::process::id()))
}

/// Run `xtask dist` and return exit code 0 or 1.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = crate::check_deps::repo_root();
    let meta = load_package_meta(&root)?;
    if let Some(tag) = options.release {
        let sums_path = options.sums.context("--sums is required with --release")?;
        let out_dir = options.out.context("--out is required with --release")?;
        let config = load_release(&root)?;
        let layout = if tag == config.tag {
            config.archive_layout
        } else {
            2
        };
        let text = std::fs::read_to_string(&sums_path)
            .with_context(|| format!("read {}", sums_path.display()))?;
        let sums =
            parse_sums(&text).map_err(|message| anyhow!("{}: {message}", sums_path.display()))?;
        let notes = write_manifests(&out_dir, &tag, layout, &meta, &sums)?;
        for note in notes {
            println!("{note}");
        }
        println!(
            "xtask dist: wrote manifests for {tag} to {}",
            out_dir.display()
        );
        return Ok(ExitCode::SUCCESS);
    }
    build_cli(&root)?;
    let binary = binary_path()?;
    let scratch = temp_dir();
    if scratch.exists() {
        std::fs::remove_dir_all(&scratch).context("clear the dist scratch directory")?;
    }
    std::fs::create_dir_all(&scratch).context("create the dist scratch directory")?;
    let notes = generate_committed(&root, &binary, &scratch)?;
    let result = if options.check {
        let generated = expected_generated(&scratch)?;
        check_dist(&root, &generated)
    } else {
        copy_generated(&scratch, &root.join("dist"))?;
        for note in notes {
            println!("{note}");
        }
        println!("xtask dist: OK");
        ExitCode::SUCCESS
    };
    let _ = std::fs::remove_dir_all(&scratch);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> PackageMeta {
        PackageMeta {
            description: "A notary for cron".to_string(),
            homepage: "https://example.test/chronotary".to_string(),
            license: "MIT OR Apache-2.0".to_string(),
        }
    }

    fn sums_fixture() -> BTreeMap<String, String> {
        BTreeMap::from([
            (MAC_ARM.to_string(), "1".repeat(64)),
            (MAC_INTEL.to_string(), "2".repeat(64)),
            (WINDOWS.to_string(), "3".repeat(64)),
            (LINUX.to_string(), "4".repeat(64)),
        ])
    }

    fn sums_without(names: &[&str]) -> BTreeMap<String, String> {
        let mut sums = sums_fixture();
        for name in names {
            sums.remove(*name);
        }
        sums
    }

    /// T7/OD-11.E9: four sums lines produce exact URLs and hashes in both manifests.
    #[test]
    fn t_20_030_manifests_use_exact_urls_and_hashes_from_four_sums_lines() {
        let sums = sums_fixture();
        let scoop = scoop_manifest("v1.0.0", &meta(), &sums).expect("scoop manifest");
        assert!(scoop.contains("\"version\": \"1.0.0\""), "{scoop}");
        assert!(
            scoop.contains(&format!(
                "https://example.test/chronotary/releases/download/v1.0.0/{WINDOWS}"
            )),
            "{scoop}"
        );
        assert!(scoop.contains(&"3".repeat(64)), "{scoop}");
        let (formula, notes) =
            homebrew_formula("v1.0.0", 2, &meta(), &sums).expect("homebrew formula");
        assert!(notes.is_empty(), "{notes:?}");
        for (asset, hash) in [
            (MAC_ARM, "1".repeat(64)),
            (MAC_INTEL, "2".repeat(64)),
            (LINUX, "4".repeat(64)),
        ] {
            assert!(
                formula.contains(&format!(
                    "https://example.test/chronotary/releases/download/v1.0.0/{asset}"
                )),
                "{formula}"
            );
            assert!(formula.contains(&format!("sha256 \"{hash}\"")), "{formula}");
        }
        assert!(formula.contains("man1.install"), "{formula}");
        assert!(formula.contains("bash_completion.install"), "{formula}");
    }

    /// E6: without the macOS assets the formula is Linux-only and says why.
    /// EC-REL-029
    #[test]
    fn t_20_031_formula_without_macos_assets_is_linux_only_with_a_note() {
        let sums = sums_without(&[MAC_ARM, MAC_INTEL]);
        let (formula, notes) =
            homebrew_formula("v0.9.0", 1, &meta(), &sums).expect("homebrew formula");
        assert!(!formula.contains("on_macos"), "{formula}");
        assert!(formula.contains("on_linux"), "{formula}");
        assert!(
            notes.iter().any(|note| note == "note: macOS assets absent"),
            "{notes:?}"
        );
        assert!(scoop_manifest("v0.9.0", &meta(), &sums).is_ok());
    }

    /// E7: no Windows zip means no Scoop manifest and the exact error text.
    /// EC-REL-030
    #[test]
    fn t_20_032_scoop_manifest_without_the_windows_zip_is_an_error() {
        let sums = sums_without(&[WINDOWS]);
        let error = scoop_manifest("v0.9.0", &meta(), &sums).expect_err("must fail");
        assert_eq!(
            error,
            "no Windows asset in SHA256SUMS: cannot write the Scoop manifest"
        );
    }

    /// E8: the old archive layout omits man and completion install lines.
    /// EC-REL-031
    #[test]
    fn t_20_033_old_archive_layout_omits_man_and_completion_install_lines() {
        let sums = sums_fixture();
        let (old, _) = homebrew_formula("v0.9.0", 1, &meta(), &sums).expect("formula");
        let (new, _) = homebrew_formula("v1.0.0", 2, &meta(), &sums).expect("formula");
        for absent in [
            "man1.install",
            "bash_completion.install",
            "zsh_completion.install",
            "fish_completion.install",
        ] {
            assert!(!old.contains(absent), "{old}");
            assert!(new.contains(absent), "{new}");
        }
        assert!(old.contains("bin.install \"chronotary\""), "{old}");
    }

    fn release_targets(text: &str) -> Vec<String> {
        let mut targets = Vec::new();
        let mut in_matrix = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed == "matrix:" {
                in_matrix = true;
                continue;
            }
            if in_matrix && trimmed.starts_with("runs-on:") {
                in_matrix = false;
                continue;
            }
            if !in_matrix {
                continue;
            }
            if let Some(rest) = trimmed.split("target:").nth(1) {
                let target = rest
                    .trim_start()
                    .split(|ch: char| ch == '}' || ch == ',' || ch.is_whitespace())
                    .next()
                    .unwrap_or("");
                if !target.is_empty() && !targets.iter().any(|seen| seen == target) {
                    targets.push(target.to_string());
                }
            }
        }
        targets
    }

    /// T8/E9: the binstall template expands to the asset name release.yml builds.
    /// EC-REL-032
    /// EC-REL-033
    #[test]
    fn t_20_034_binstall_template_expands_to_every_release_asset() {
        let root = crate::check_deps::repo_root();
        let manifest = std::fs::read_to_string(root.join("crates/chronotary-cli/Cargo.toml"))
            .expect("cli manifest");
        let metadata: toml::Value = toml::from_str(&manifest).expect("cli manifest parses");
        let release = std::fs::read_to_string(root.join(".github/workflows/release.yml"))
            .expect("release workflow");
        let targets = release_targets(&release);
        assert_eq!(targets.len(), 4, "{targets:?}");
        let workspace = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace");
        let workspace: toml::Value = toml::from_str(&workspace).expect("workspace parses");
        let repository = workspace["workspace"]["package"]["repository"]
            .as_str()
            .expect("workspace repository");
        for target in &targets {
            let suffix = if target.contains("windows") {
                "zip"
            } else {
                "tar.gz"
            };
            let asset = format!("chronotary-{target}.{suffix}");
            let url =
                binstall_pkg_url(&metadata, "1.0.0", target, repository).expect("url template");
            assert_eq!(
                url,
                format!(
                    "https://github.com/pal-123456789/chronotary/releases/download/v1.0.0/{asset}"
                )
            );
            assert!(url.ends_with(&asset), "{url}");
        }
        let binstall = metadata["package"]["metadata"]["binstall"].clone();
        let strategies = binstall["disabled-strategies"]
            .as_array()
            .expect("disabled-strategies");
        let names: Vec<&str> = strategies.iter().filter_map(toml::Value::as_str).collect();
        assert_eq!(names, ["quick-install", "compile"]);
    }

    /// E5: freshness diffs name changed completions and a missing man page.
    /// EC-REL-028
    #[test]
    fn t_20_036_dist_check_diff_names_changed_completions_and_a_missing_man_page() {
        let root =
            std::env::temp_dir().join(format!("chronotary-xtask-dist-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dist/completions")).expect("temp dist");
        std::fs::write(
            root.join("dist/completions/chronotary.bash"),
            "old script\n",
        )
        .expect("old completion");
        let generated = BTreeMap::from([
            (
                "dist/completions/chronotary.bash".to_string(),
                b"new script\n".to_vec(),
            ),
            (
                "dist/man/chronotary-new.1".to_string(),
                b".TH chronotary-new 1 2026-12-21\n".to_vec(),
            ),
        ]);
        let diffs = dist_diffs(&root, &generated);
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            diffs
                .iter()
                .any(|diff| diff.contains("--- a/dist/completions/chronotary.bash")),
            "{diffs:?}"
        );
        assert!(
            diffs
                .iter()
                .any(|diff| diff.contains("+++ b/dist/man/chronotary-new.1")),
            "{diffs:?}"
        );
        assert!(
            diffs.iter().any(|diff| diff.contains("+new script")),
            "{diffs:?}"
        );
    }

    /// The subcommand parser reads both help sections and ignores the implicit help entry.
    #[test]
    fn t_20_035_help_sections_yield_the_subcommands_once() {
        let help = "Commands:\n  parse  Parse\n  version  Version\n\nSetup:\n  completions  Script\n  man  Page\n\nOptions:\n  -h  Help\n";
        assert_eq!(
            subcommands_from_help(help),
            ["parse", "version", "completions", "man"]
        );
    }
}
