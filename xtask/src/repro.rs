//! `cargo xtask repro-compare DIR DIR [DIR]`: compare recorded musl build hashes,
//! toolchains and runner images.

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask repro-compare DIR DIR [DIR]";
const HASH_HINT: &str = "hint: check the commit env and rustc -Vv";

struct Artifact {
    label: String,
    hash: String,
    rustc: String,
    image: Option<String>,
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end().to_string()
}

fn read_hash(path: &Path) -> std::result::Result<String, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let hash = text
        .split_whitespace()
        .next()
        .ok_or_else(|| format!("{}: empty sha256 record", path.display()))?;
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "{}: `{hash}` is not a 64-hex SHA-256 value",
            path.display()
        ));
    }
    Ok(hash.to_ascii_lowercase())
}

fn read_required(path: &Path) -> std::result::Result<String, String> {
    std::fs::read_to_string(path)
        .map(|text| normalize(&text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn read_artifact(directory: &Path) -> std::result::Result<Artifact, String> {
    if !directory.is_dir() {
        return Err(format!("{}: not a directory", directory.display()));
    }
    let label = directory.display().to_string();
    let hash_path = directory.join("chronotary.sha256");
    let rustc_path = directory.join("rustc.txt");
    let image_path = directory.join("image.txt");
    Ok(Artifact {
        label,
        hash: read_hash(&hash_path)?,
        rustc: read_required(&rustc_path)?,
        image: if image_path.is_file() {
            Some(read_required(&image_path)?)
        } else {
            None
        },
    })
}

fn compare_images(problems: &mut Vec<String>, reference: &Artifact, other: &Artifact) {
    match (&reference.image, &other.image) {
        (Some(left), Some(right)) if left != right => problems.push(format!(
            "runner images differ: {} {left} != {} {right}",
            reference.label, other.label
        )),
        (Some(_), None) | (None, Some(_)) => problems.push(format!(
            "runner image missing: {} or {}",
            reference.label, other.label
        )),
        _ => {}
    }
}

/// Compare two or three directories holding `chronotary.sha256` and `rustc.txt`.
///
/// `image.txt` is compared too when present, because the claim is only made
/// from a run where both the image label and the image version match.
pub(crate) fn compare(directories: &[PathBuf]) -> std::result::Result<(), Vec<String>> {
    if directories.len() < 2 {
        return Err(vec!["at least two directories are required".to_string()]);
    }
    let mut artifacts = Vec::new();
    for directory in directories {
        match read_artifact(Path::new(directory)) {
            Ok(artifact) => artifacts.push(artifact),
            Err(message) => return Err(vec![message]),
        }
    }
    let mut problems = Vec::new();
    let Some(reference) = artifacts.first() else {
        return Err(vec!["no directories".to_string()]);
    };
    for other in artifacts.iter().skip(1) {
        if reference.hash != other.hash {
            problems.push(format!(
                "hash mismatch: {} {} != {} {}",
                reference.label, reference.hash, other.label, other.hash
            ));
        }
        if reference.rustc != other.rustc {
            problems.push(format!(
                "toolchains differ: {} != {}",
                reference.label, other.label
            ));
        }
        compare_images(&mut problems, reference, other);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        if problems
            .iter()
            .any(|problem| problem.starts_with("hash mismatch"))
        {
            problems.push(HASH_HINT.to_string());
        }
        Err(problems)
    }
}

fn parse_dirs(args: &[String]) -> std::result::Result<Vec<PathBuf>, String> {
    if !(2..=3).contains(&args.len()) {
        return Err(USAGE.to_string());
    }
    Ok(args.iter().map(PathBuf::from).collect())
}

/// Run the reproducibility comparison and return exit code 0, 1 or 64.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: same anyhow::Result<ExitCode> signature as the other supply-chain xtask commands"
)]
pub fn run(args: &[String]) -> Result<ExitCode> {
    let directories = match parse_dirs(args) {
        Ok(directories) => directories,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    match compare(&directories) {
        Ok(()) => {
            let count = directories.len();
            println!("repro-compare: {count}/{count} equal");
            println!("xtask repro-compare: OK");
            Ok(ExitCode::SUCCESS)
        }
        Err(problems) => {
            for problem in &problems {
                println!("problem: {problem}");
            }
            println!("xtask repro-compare: FAILED ({} problems)", problems.len());
            Ok(ExitCode::from(1))
        }
    }
}
