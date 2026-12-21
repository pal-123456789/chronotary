//! Manifest rendering shared with `xtask dist`, exercised from the CLI test crate.

#[path = "../../../../xtask/src/dist.rs"]
mod xtask_dist;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use xtask_dist::{PackageMeta, binstall_pkg_url, homebrew_formula, scoop_manifest};

const MAC_ARM: &str = "chronotary-aarch64-apple-darwin.tar.gz";
const MAC_INTEL: &str = "chronotary-x86_64-apple-darwin.tar.gz";
const WINDOWS: &str = "chronotary-x86_64-pc-windows-msvc.zip";
const LINUX: &str = "chronotary-x86_64-unknown-linux-musl.tar.gz";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn meta() -> PackageMeta {
    PackageMeta {
        description: "A notary for cron".to_string(),
        homepage: "https://example.test/chronotary".to_string(),
        license: "MIT OR Apache-2.0".to_string(),
    }
}

fn sums() -> BTreeMap<String, String> {
    BTreeMap::from([
        (MAC_ARM.to_string(), "1".repeat(64)),
        (MAC_INTEL.to_string(), "2".repeat(64)),
        (WINDOWS.to_string(), "3".repeat(64)),
        (LINUX.to_string(), "4".repeat(64)),
    ])
}

fn release_targets(text: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.split("target:").nth(1) else {
            continue;
        };
        let target = rest
            .trim_start()
            .split(|ch: char| ch == '}' || ch == ',' || ch.is_whitespace())
            .next()
            .unwrap_or("");
        if !target.is_empty() && !targets.iter().any(|seen| seen == target) {
            targets.push(target.to_string());
        }
    }
    targets
}

/// E6: without macOS assets the formula is Linux-only and prints the note.
/// EC-REL-029
#[test]
fn t_16_220_formula_without_macos_assets_is_linux_only() {
    let sums = BTreeMap::from([(LINUX.to_string(), "4".repeat(64))]);
    let (formula, notes) = homebrew_formula("v0.9.0", 1, &meta(), &sums).expect("homebrew formula");
    assert!(!formula.contains("on_macos"), "{formula}");
    assert!(formula.contains("on_linux"), "{formula}");
    assert!(
        notes.iter().any(|note| note == "note: macOS assets absent"),
        "{notes:?}"
    );
    assert!(scoop_manifest("v0.9.0", &meta(), &sums).is_err());
}

/// E7: no Windows zip means no Scoop manifest and the exact error text.
/// EC-REL-030
#[test]
fn t_16_221_scoop_manifest_without_the_windows_zip_is_an_error() {
    let mut sums = sums();
    sums.remove(WINDOWS);
    let error = scoop_manifest("v0.9.0", &meta(), &sums).expect_err("must fail");
    assert_eq!(
        error,
        "no Windows asset in SHA256SUMS: cannot write the Scoop manifest"
    );
}

/// E8: the old archive layout omits man and completion install lines.
/// EC-REL-031
#[test]
fn t_16_222_old_archive_layout_omits_man_and_completion_install_lines() {
    let sums = sums();
    let (old, _) = homebrew_formula("v0.9.0", 1, &meta(), &sums).expect("formula");
    let (new, _) = homebrew_formula("v1.0.0", 2, &meta(), &sums).expect("formula");
    for needle in [
        "man1.install",
        "bash_completion.install",
        "zsh_completion.install",
        "fish_completion.install",
    ] {
        assert!(!old.contains(needle), "{old}");
        assert!(new.contains(needle), "{new}");
    }
    assert!(old.contains("bin.install \"chronotary\""), "{old}");
}

/// E9/E10: binstall expands to the release asset and never compiles from source.
/// EC-REL-032
/// EC-REL-033
#[test]
fn t_16_223_binstall_template_expands_to_every_release_asset() {
    let code = xtask_dist::run(&["--bogus".to_string()]).expect("usage errors return Ok");
    assert_eq!(code, std::process::ExitCode::from(64));
    let root = root();
    let manifest =
        std::fs::read_to_string(root.join("crates/chronotary-cli/Cargo.toml")).expect("manifest");
    let metadata: toml::Value = toml::from_str(&manifest).expect("manifest parses");
    let workspace = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace");
    let workspace: toml::Value = toml::from_str(&workspace).expect("workspace parses");
    let repository = workspace["workspace"]["package"]["repository"]
        .as_str()
        .expect("repository");
    let release = std::fs::read_to_string(root.join(".github/workflows/release.yml"))
        .expect("release workflow");
    let targets = release_targets(&release);
    assert_eq!(targets.len(), 4, "{targets:?}");
    for target in &targets {
        let suffix = if target.contains("windows") {
            "zip"
        } else {
            "tar.gz"
        };
        let asset = format!("chronotary-{target}.{suffix}");
        let url = binstall_pkg_url(&metadata, "1.0.0", target, repository).expect("template");
        assert_eq!(
            url,
            format!("https://github.com/pal-123456789/chronotary/releases/download/v1.0.0/{asset}")
        );
    }
    let strategies = metadata["package"]["metadata"]["binstall"]["disabled-strategies"]
        .as_array()
        .expect("disabled-strategies");
    let names: Vec<&str> = strategies.iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(names, ["quick-install", "compile"]);
}

/// E5: a fresh subcommand changes the completion scripts and adds a man page.
/// EC-REL-028
#[test]
fn t_16_225_dist_check_diff_names_changed_completions_and_a_missing_man_page() {
    let root = std::env::temp_dir().join(format!(
        "chronotary-cli-dist-manifest-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("dist/completions")).expect("temp dist");
    std::fs::write(
        root.join("dist/completions/chronotary.bash"),
        "old script\n",
    )
    .expect("old");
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
    let diffs = xtask_dist::dist_diffs(&root, &generated);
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
}

/// E11/E12: the workflows check the committed sums copy and ignore stray files.
/// EC-REL-034
/// EC-REL-035
#[test]
fn t_16_224_workflows_check_the_sums_copy_and_stray_files() {
    let root = root();
    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("ci.yml");
    for needle in [
        "touch eq otherfile",
        "! grep -qx otherfile b.txt",
        "COMPREPLY",
        "complete -C",
        "TabExpansion2",
        "chronotary-eq.1",
    ] {
        assert!(ci.contains(needle), "ci.yml lacks {needle:?}");
    }
    let install = std::fs::read_to_string(root.join(".github/workflows/dist-install.yml"))
        .expect("dist-install.yml");
    for needle in [
        "sums copy differs from release",
        "cmp ",
        "sha256sum -c --ignore-missing",
        "shasum -a 256 -c",
        "brew install",
        "scoop install",
        "cargo binstall",
    ] {
        assert!(
            install.contains(needle),
            "dist-install.yml lacks {needle:?}"
        );
    }
}
